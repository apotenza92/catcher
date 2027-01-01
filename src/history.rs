// One append-only journal per dictation or Quick Capture submission. A truncated last line never hides
// earlier results. Audio and partials are written off the recorder thread.
use chrono::{DateTime, Local};
use std::{
    fs::{self, File},
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};

fn dir() -> io::Result<PathBuf> {
    #[cfg(test)]
    if std::env::var_os("IR_TEST_LIBRARY_ROOT").is_none() {
        return Err(io::Error::other("No isolated history profile"));
    }
    let path = crate::appearance::path()?.with_file_name("History");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&path)?;
    Ok(path)
}
fn private(path: &Path) -> io::Result<File> {
    let mut opts = File::options();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.create_new(true).write(true).open(path)
}

// A prompt and a dictation can start in the same millisecond.
fn journal(dir: &Path) -> io::Result<(i64, PathBuf, File)> {
    let start = Local::now().timestamp_millis();
    for id in start..start + 1000 {
        let path = dir.join(format!("{id}.jsonl"));
        match private(&path) {
            Ok(file) => return Ok((id, path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

// Each editor owns a separate recovery pointer. Checkpoint only changed text
// or destination, never keyboard events, picker searches or field contents.
#[derive(Default)]
pub struct Draft {
    slot: Option<&'static str>,
    id: std::cell::Cell<Option<i64>>,
    last: std::cell::RefCell<(String, usize)>,
}

impl Draft {
    pub fn restore(slot: &'static str) -> (Self, rune::TextEdit, usize) {
        let mut state = Self {
            slot: Some(slot),
            ..Default::default()
        };
        let mut text = String::new();
        let mut target = 0;
        if let Ok(root) = dir()
            && let Ok(token) = fs::read_to_string(root.join(slot))
            && let Ok(id) = token.parse::<i64>()
        {
            let events = read(&root.join(format!("{id}.jsonl")));
            if let Some((_, body)) = events.last().filter(|(kind, _)| kind == "Draft") {
                target = events
                    .iter()
                    .find(|(k, _)| k == "Destination")
                    .and_then(|(_, v)| crate::capture::APPS.iter().position(|app| app == v))
                    .unwrap_or(0);
                text = body.clone();
                state.id.set(Some(id));
                *state.last.get_mut() = (text.clone(), target);
            }
        }
        let mut editor = rune::TextEdit::new("");
        editor.insert(&text);
        (state, editor, target)
    }
    pub fn save(&self, text: &str, target: usize) -> io::Result<()> {
        let Some(slot) = self.slot else { return Ok(()) };
        let mut old = self.last.borrow_mut();
        if old.0 == text && (old.1 == target || text.is_empty()) {
            return Ok(());
        }
        let root = dir()?;
        let pointer = root.join(slot);
        if text.is_empty() {
            if pointer.try_exists()? {
                fs::remove_file(pointer)?;
            }
            self.id.set(None);
        } else {
            let current = self
                .id
                .get()
                .filter(|id| root.join(format!("{id}.jsonl")).is_file());
            let id = match current {
                Some(id) => id,
                None => journal(&root)?.0,
            };
            let path = root.join(format!("{id}.jsonl"));
            let mut entries = vec![
                ("Status", "Draft"),
                ("Destination", crate::capture::APPS[target]),
            ];
            let previous = if current.is_some() {
                read(&path)
            } else {
                vec![]
            };
            for (kind, body) in &previous {
                if kind == "Earlier draft" {
                    entries.push(("Earlier draft", body));
                }
            }
            // Preserve the version before replacing or shortening a draft.
            if current.is_some()
                && !text.contains(&old.0)
                && !old.0.is_empty()
                && !entries
                    .iter()
                    .any(|(k, v)| *k == "Earlier draft" && (v.starts_with(&old.0) || *v == old.0))
            {
                entries.push(("Earlier draft", &old.0));
            }
            entries.push(("Draft", text));
            let mut data = Vec::new();
            for entry in entries {
                serde_json::to_writer(&mut data, &entry)?;
                data.push(b'\n');
            }
            atomic_write(&path, &data)?;
            if current.is_none() {
                atomic_write(&pointer, id.to_string().as_bytes())?;
                self.id.set(Some(id));
            }
        }
        *old = (text.to_owned(), target);
        Ok(())
    }
    pub fn submitted(&self) {
        if let Some(slot) = self.slot
            && let Some(id) = self.id.take()
            && let Ok(root) = dir()
        {
            let _ = fs::remove_file(root.join(slot));
            let path = root.join(format!("{id}.jsonl"));
            if !read(&path).iter().any(|(k, _)| k == "Earlier draft") {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = path.with_extension("saving");
    if temp.try_exists()? {
        fs::remove_file(&temp)?;
    }
    let mut file = private(&temp)?;
    file.write_all(bytes)?;
    drop(file);
    fs::rename(temp, path)
}

pub struct Prompt(File);
impl Prompt {
    pub fn start(destination: &str, draft: &str) -> io::Result<Self> {
        let (_, _, mut file) = journal(&dir()?)?;
        // Persist the actual submission before clipboard or app launch can fail.
        writeln!(file, "{}", serde_json::json!(["Status", "Unconfirmed"]))?;
        writeln!(file, "{}", serde_json::json!(["Destination", destination]))?;
        writeln!(file, "{}", serde_json::json!(["Quick Capture", draft]))?;
        file.sync_data()?;
        Ok(Self(file))
    }
    pub fn finish(mut self, status: &str) -> bool {
        writeln!(self.0, "{}", serde_json::json!(["Status", status])).is_ok()
    }
}

enum Event {
    Audio(Vec<f32>),
    Text(&'static str, String, mpsc::Sender<()>),
    Finish,
}
#[derive(Clone)]
pub struct Log(mpsc::Sender<Event>);
impl Log {
    pub fn text(&self, label: &'static str, value: &str) {
        // Preview and inference workers wait for the write before publishing text.
        // The audio callback only queues samples and never waits on the disk.
        let (ack, written) = mpsc::channel();
        if self.0.send(Event::Text(label, value.into(), ack)).is_ok() {
            let _ = written.recv();
        }
    }
    pub fn audio(&self, frames: &[f32]) {
        if !frames.is_empty() {
            let _ = self.0.send(Event::Audio(frames.to_vec()));
        }
    }
}
pub struct Session {
    pub log: Log,
    pub id: i64,
    writer: thread::JoinHandle<io::Result<()>>,
}
impl Session {
    pub fn start() -> io::Result<Self> {
        Self::in_dir(&dir()?)
    }
    fn in_dir(dir: &Path) -> io::Result<Self> {
        let (id, path, mut journal) = journal(dir)?;
        journal.write_all(b"[\"Status\",\"Interrupted\"]\n")?;
        let (tx, rx) = mpsc::channel();
        let writer = thread::Builder::new()
            .name("dictation history".into())
            .spawn(move || {
                let mut wav = None;
                let mut bytes = 0u32;
                let mut error = None;
                for event in rx {
                    let result = match event {
                        Event::Audio(chunk) => {
                            let file =
                                wav.get_or_insert_with(|| private(&path.with_extension("wav")));
                            match file {
                                Ok(file) => write_audio(file, &mut bytes, &chunk),
                                Err(e) => Err(io::Error::other(e.to_string())),
                            }
                        }
                        Event::Text(label, text, ack) => {
                            let result = writeln!(journal, "{}", serde_json::json!([label, text]));
                            let _ = ack.send(());
                            result
                        }
                        Event::Finish => break,
                    };
                    if let Err(e) = result {
                        error = Some(e);
                    }
                }
                if let Some(e) = error {
                    return Err(e);
                }
                if let Some(Ok(file)) = wav {
                    file.sync_data()?;
                }
                journal.sync_data()
            })?;
        Ok(Self {
            log: Log(tx),
            id,
            writer,
        })
    }
    pub fn finish(self, status: &str) -> thread::JoinHandle<io::Result<()>> {
        self.log.text("Status", status);
        let _ = self.log.0.send(Event::Finish);
        self.writer
    }
}

// Keep a playable 16 kHz mono IEEE float WAV even when the process is interrupted.
fn write_audio(file: &mut File, bytes: &mut u32, frames: &[f32]) -> io::Result<()> {
    // Lay down a valid empty header before writing the first audio block.
    if *bytes == 0 && !frames.is_empty() {
        write_audio(file, bytes, &[])?;
    }
    let mut data = Vec::with_capacity(frames.len() * 4);
    for sample in frames {
        data.extend_from_slice(&sample.to_le_bytes());
    }
    file.seek(SeekFrom::Start(44 + *bytes as u64))?;
    file.write_all(&data)?;
    *bytes += data.len() as u32;
    let mut header = *b"RIFF....WAVEfmt ....\x03\x00\x01\x00........\x04\x00\x20\x00data....";
    for (i, n) in [
        (4, 36 + *bytes),
        (16, 16),
        (24, 16000),
        (28, 64000),
        (40, *bytes),
    ] {
        header[i..i + 4].copy_from_slice(&n.to_le_bytes());
    }
    file.rewind()?;
    file.write_all(&header)
}

type Entries = std::sync::Arc<[(String, String)]>;
type Summary = (i64, String, String);

#[derive(Default)]
pub struct Library {
    pub query: rune::TextEdit,
    requested: std::cell::RefCell<String>,
    generation: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub results: Option<(String, Vec<Summary>)>,
    pub result_offset: usize,
    pub ids: Vec<i64>,
    pub summaries: Vec<Summary>,
    pub offset: usize,
    pub selected: Option<i64>,
    load_ticket: usize,
    pub loading: bool,
    pub has_audio: bool,
    pub versions: Vec<usize>,
    pub version: usize,
    pub active: Option<i64>,
    pub retrying: Option<i64>,
    // Reuse the journals already parsed for the six visible summaries.
    page_cache: Vec<(i64, Entries, bool)>,
    pub entries: Entries,
    pub words: Vec<(String, String)>,
    pub message: String,
    pub deleting: bool,
}
impl Library {
    pub fn search(&self, handle: Option<&rune::AppHandle<crate::State>>) -> String {
        use std::sync::atomic::Ordering::Relaxed;
        let query = self.query.text.trim().to_lowercase();
        if self.loading || *self.requested.borrow() == query {
            return query;
        }
        self.requested.replace(query.clone());
        let generation = self.generation.clone();
        let ticket = generation.fetch_add(1, Relaxed) + 1;
        if query.is_empty() {
            return query;
        }
        let Some(handle) = handle.cloned() else {
            return query;
        };
        let needle = query.clone();
        let ids = self.ids.clone();
        let active = self.active;
        thread::spawn(move || {
            thread::sleep(std::time::Duration::from_millis(120));
            let Ok(root) = dir() else {
                handle.update(move |s, _| {
                    if generation.load(Relaxed) == ticket {
                        s.library.message = "History folder unavailable.".into();
                        s.library.results = Some((needle, vec![]));
                    }
                });
                return;
            };
            let mut matches = Vec::new();
            for id in ids {
                if generation.load(Relaxed) != ticket {
                    return;
                }
                let events = read(&root.join(format!("{id}.jsonl")));
                if let Some(row) = Self::matching(id, &events, active == Some(id), &needle) {
                    matches.push(row);
                }
            }
            handle.update(move |s, _| {
                if generation.load(Relaxed) == ticket {
                    let lib = &mut s.library;
                    if lib.results.as_ref().is_none_or(|(q, _)| q != &needle) {
                        lib.result_offset = 0;
                    }
                    lib.result_offset = lib
                        .result_offset
                        .min(matches.len().saturating_sub(1) / 6 * 6);
                    lib.results = Some((needle, matches));
                }
            });
        });
        query
    }
    pub fn matching(
        id: i64,
        events: &[(String, String)],
        active: bool,
        needle: &str,
    ) -> Option<(i64, String, String)> {
        let (status, mut preview) = Self::describe(events, active);
        if let Some((value, start)) = events
            .iter()
            .rev()
            .filter(|(k, _)| k != "Status" && k != "Destination")
            .find_map(|(_, value)| {
                let lower = value.to_lowercase();
                lower
                    .find(needle)
                    .map(|i| (value, lower[..i].chars().count().saturating_sub(10)))
            })
        {
            preview = value.chars().skip(start).take(43).collect();
            if start > 0 {
                preview.insert(0, '…');
            }
        } else if !status.to_lowercase().contains(needle)
            && !date(id).to_lowercase().contains(needle)
        {
            return None;
        }
        Some((id, status, preview.chars().take(43).collect()))
    }
    pub fn refresh(&mut self, handle: Option<rune::AppHandle<crate::State>>) {
        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.requested.get_mut().clear();
        self.results = None;
        self.load(true, handle);
    }
    pub fn select(&mut self, id: i64, handle: Option<rune::AppHandle<crate::State>>) {
        self.selected = Some(id);
        if let Some((_, entries, audio)) = self.page_cache.iter().find(|r| r.0 == id) {
            self.load_ticket += 1;
            self.loading = false;
            self.deleting = false;
            self.message.clear();
            self.show(entries.clone(), *audio);
        } else {
            self.entries = Entries::default();
            self.load(false, handle);
        }
    }
    pub fn back(&mut self) {
        self.load_ticket += 1;
        self.loading = false;
        self.selected = None;
        self.entries = Entries::default();
        self.versions.clear();
        self.message.clear();
        self.deleting = false;
    }
    fn load(&mut self, refresh: bool, handle: Option<rune::AppHandle<crate::State>>) {
        self.load_ticket += 1;
        self.loading = true;
        self.deleting = false;
        self.message.clear();
        let ticket = self.load_ticket;
        let selected = self.selected;
        let active = self.active;
        let offset = self.offset;
        let fetch = move || -> io::Result<_> {
            let root = dir()?;
            let events = |id| read(&root.join(format!("{id}.jsonl")));
            let audio = |id| root.join(format!("{id}.wav")).is_file();
            let mut cache = Vec::with_capacity(6);
            let page = if refresh {
                let mut ids: Vec<i64> = fs::read_dir(&root)?
                    .flatten()
                    .filter_map(|e| e.file_name().to_str()?.strip_suffix(".jsonl")?.parse().ok())
                    .collect();
                ids.sort_unstable_by(|a, b| b.cmp(a));
                let offset = offset.min(ids.len().saturating_sub(1) / 6 * 6);
                let summaries = ids
                    .iter()
                    .skip(offset)
                    .take(6)
                    .map(|&id| {
                        let entries = Entries::from(events(id));
                        let (status, preview) = Self::describe(&entries, active == Some(id));
                        cache.push((id, entries, audio(id)));
                        (id, status, preview)
                    })
                    .collect::<Vec<_>>();
                Some((ids, offset, summaries))
            } else {
                None
            };
            let detail = selected.map(|id| {
                cache
                    .iter()
                    .find(|r| r.0 == id)
                    .map(|(_, rows, wav)| (rows.clone(), *wav))
                    .unwrap_or_else(|| (Entries::from(events(id)), audio(id)))
            });
            Ok((page, cache, detail))
        };
        let apply = move |lib: &mut Self, result: io::Result<_>| {
            if lib.load_ticket != ticket {
                return;
            }
            lib.loading = false;
            let Ok((page, cache, detail)) = result else {
                lib.back();
                lib.message = "History folder unavailable.".into();
                return;
            };
            if let Some((ids, offset, summaries)) = page {
                lib.page_cache = cache;
                lib.ids = ids;
                lib.offset = offset;
                lib.summaries = summaries;
            }
            if let Some((entries, audio)) = detail {
                lib.show(entries, audio);
            }
        };
        if let Some(handle) = handle {
            thread::spawn(move || {
                let result = fetch();
                handle.update_urgent(move |s, tx| {
                    if s.library.load_ticket == ticket && s.page == crate::Page::History {
                        tx.settle();
                    }
                    apply(&mut s.library, result);
                });
            });
        } else {
            apply(self, fetch());
        }
    }
    fn show(&mut self, entries: Entries, audio: bool) {
        self.has_audio = audio;
        self.entries = entries;
        self.versions = text_versions(&self.entries);
        let needle = self.query.text.trim().to_lowercase();
        self.version = self
            .versions
            .iter()
            .position(|&idx| {
                needle.is_empty() || self.entries[idx].1.to_lowercase().contains(&needle)
            })
            .unwrap_or(0);
    }
    fn describe(events: &[(String, String)], active: bool) -> (String, String) {
        let status = if active {
            "Recording…".into()
        } else {
            events
                .iter()
                .rev()
                .find(|(k, _)| k == "Status")
                .map(|(_, s)| s.clone())
                .unwrap_or_else(|| "Unavailable".into())
        };
        let preview = events
            .iter()
            .rev()
            .find(|(k, v)| is_text(k) && !v.is_empty())
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        if let Some((_, app)) = events.iter().find(|(k, _)| k == "Destination") {
            return (format!("{app} · {status}"), preview);
        }
        (status, preview)
    }
    pub fn remove(&mut self, id: i64, handle: Option<rune::AppHandle<crate::State>>) {
        if self.active == Some(id) || self.retrying == Some(id) {
            return;
        }
        let result = dir().and_then(|p| {
            let audio = p.join(format!("{id}.wav"));
            if audio.try_exists()? {
                fs::remove_file(audio)?;
            }
            fs::remove_file(p.join(format!("{id}.jsonl")))
        });
        if result.is_err() {
            self.message = "Could not delete recording.".into();
            return;
        }
        self.back();
        self.page_cache.retain(|r| r.0 != id);
        self.summaries.retain(|r| r.0 != id);
        self.refresh(handle);
    }
}
fn is_text(kind: &str) -> bool {
    !matches!(
        kind.split(" · ").next(),
        Some("Status" | "Destination" | "Retry" | "Error")
    )
}

// Journals retain every stage. Only index distinct consecutive text changes for browsing.
fn text_versions(entries: &[(String, String)]) -> Vec<usize> {
    let mut versions = Vec::<usize>::new();
    for (i, (kind, value)) in entries.iter().enumerate().rev() {
        if is_text(kind)
            && !value.is_empty()
            && versions.last().is_none_or(|&j| entries[j].1 != *value)
        {
            versions.push(i);
        }
    }
    versions
}
fn read(path: &Path) -> Vec<(String, String)> {
    // A crash can cut a UTF-8 character midway through the last record.
    fs::read(path)
        .unwrap_or_default()
        .split(|b| *b == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}
pub fn date(id: i64) -> String {
    DateTime::from_timestamp_millis(id)
        .map(|d| {
            d.with_timezone(&Local)
                .format("%d %b %Y · %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}
pub fn audio_path(id: i64) -> Option<PathBuf> {
    let p = dir().ok()?.join(format!("{id}.wav"));
    p.is_file().then_some(p)
}
pub fn open_audio(id: i64) -> io::Result<()> {
    let p = audio_path(id).ok_or(io::ErrorKind::NotFound)?;
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(target_os = "linux")]
    let program = "xdg-open";
    #[cfg(windows)]
    let program = "explorer.exe";
    std::process::Command::new(program)
        .arg(p)
        .spawn()
        .map(|_| ())
}

// Saved audio is pre-VAD. On retry keep every frame, including quiet words
// the live speech detector may have discarded.
fn saved_samples(path: &Path) -> Result<Vec<f32>, String> {
    use std::io::Read;
    let mut wav = Vec::new();
    let limit = 16_000 * 4 * 125;
    File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut wav))
        .map_err(|_| "Could not read the recording.")?;
    if wav.len() < 48
        || wav.len() as u64 > limit
        || &wav[..4] != b"RIFF"
        || &wav[8..16] != b"WAVEfmt "
        || &wav[16..40] != b"\x10\0\0\0\x03\0\x01\0\x80\x3e\0\0\0\xfa\0\0\x04\0\x20\0data"
    {
        return Err("Missing or unsupported recording.".into());
    }
    // Header lengths can lag the data after a crash. Ignore any partial float.
    let samples: Vec<_> = wav[44..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| f32::from_le_bytes(*v))
        .collect();
    if samples.iter().any(|x| !x.is_finite()) {
        return Err("Recording contains invalid samples.".into());
    }
    if samples.len() < 2400 || samples.iter().all(|x| *x == 0.) {
        return Err("Too little audio to transcribe.".into());
    }
    Ok(samples)
}

pub fn retry(id: i64, model: Option<&Path>) -> Result<(), String> {
    let path = audio_path(id).ok_or("Recording unavailable.")?;
    retry_file(&path, model)
}
fn retry_file(path: &Path, model: Option<&Path>) -> Result<(), String> {
    let mut file = File::options()
        .append(true)
        .open(path.with_extension("jsonl"))
        .map_err(|_| "Cannot update history.")?;
    let stamp = Local::now().format("%d %b %Y · %H:%M:%S").to_string();
    // Keep each retry stage even if the model or process exits during a later one.
    let mut persist = |kind: &str, text: &str| {
        let entry = serde_json::json!([format!("{kind} · {stamp}"), text]);
        writeln!(file, "\n{entry}").map_err(|_| "Could not save retry.")
    };
    persist("Retry", "Started")?;
    let mut failed = false;
    let result = saved_samples(path).and_then(|samples| {
        crate::speech::retry_audio(model, &samples, |stage, text| {
            failed |= persist(stage, text).is_err();
        })
    });
    let status = match &result {
        Ok(text) => {
            persist("Final", text)?;
            "Re-transcribed"
        }
        Err(error) => {
            persist("Error", error)?;
            "Retry failed"
        }
    };
    if failed {
        return Err("Could not save retry.".into());
    }
    writeln!(file, "{}", serde_json::json!(["Status", status]))
        .map_err(|_| "Could not save retry.")?;
    result.map(|_| ())
}

impl crate::State {
    pub fn retry_history(&mut self, id: i64) {
        if self.library.retrying.is_some() || self.library.active == Some(id) {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.library.retrying = Some(id);
        self.library.deleting = false;
        self.library.message.clear();
        let model = self.speech.model.clone();
        thread::spawn(move || {
            let result = retry(id, model.as_deref());
            handle.update(move |s, _| {
                s.library.retrying = None;
                if s.page == crate::Page::History {
                    s.library.refresh(s.handle.clone());
                    if s.library.selected == Some(id) {
                        s.library.message = result.err().unwrap_or_else(|| {
                            "New transcript saved. Use Older to see previous versions.".into()
                        });
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires a verified local model and IR_TEST_PCM"]
    fn retry_an_interrupted_recording() {
        let root = std::env::temp_dir().join(format!(
            "ir-retry-{}-{}",
            std::process::id(),
            Local::now().timestamp_micros()
        ));
        fs::create_dir(&root).unwrap();
        let session = Session::in_dir(&root).unwrap();
        let audio = root.join(format!("{}.wav", session.id));
        let file = audio.with_extension("jsonl");
        let raw = fs::read(std::env::var("IR_TEST_PCM").unwrap()).unwrap();
        let samples = raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| f32::from_le_bytes(*v))
            .collect::<Vec<_>>();
        session.log.audio(&samples);
        session.log.text("Partial", "original partial");
        session.finish("Interrupted").join().unwrap().unwrap();
        let original = fs::read(&file).unwrap();
        let wave = fs::read(&audio).unwrap();
        assert_eq!(saved_samples(&audio).unwrap(), samples);
        retry_file(&audio, None).unwrap();
        assert_eq!(fs::read(&audio).unwrap(), wave);
        assert!(fs::read(&file).unwrap().starts_with(&original));
        let events = read(&file);
        assert!(
            events
                .iter()
                .any(|(k, v)| k.starts_with("Final ·")
                    && v.to_lowercase().contains("quick brown fox"))
        );
        assert_eq!(events.last().unwrap().1, "Re-transcribed");
        fs::write(&audio, b"invalid").unwrap();
        assert!(retry_file(&audio, None).is_err());
        assert_eq!(read(&file).last().unwrap().1, "Retry failed");
        assert!(read(&file).starts_with(&events));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn abrupt_exit_recovers_draft_audio_and_streamed_text() {
        use std::process::Command;
        use std::time::Duration;
        if let Some(root) = std::env::var_os("CATCHER_CRASH_CHILD") {
            let root = PathBuf::from(root);
            assert!(dir().unwrap().starts_with(&root));
            let (hud, _, _) = Draft::restore("hud.current");
            hud.save("working on a draft", 0).unwrap();
            hud.save("working on a draft 🦋", 1).unwrap();
            let recording = Session::start().unwrap();
            recording.log.audio(&[0.25; 3200]);
            recording.log.text("Partial", "they is going");
            recording.log.text("Partial", "They are going");
            fs::write(root.join("ready"), recording.id.to_string()).unwrap();
            thread::sleep(Duration::from_secs(15));
            panic!("parent did not interrupt the test process");
        }
        let root = std::env::temp_dir().join(format!(
            "catcher-kill-{}-{}",
            std::process::id(),
            Local::now().timestamp_micros()
        ));
        fs::create_dir(&root).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "history::tests::abrupt_exit_recovers_draft_audio_and_streamed_text",
            ])
            .env("CATCHER_CRASH_CHILD", &root)
            .env("IR_TEST_LIBRARY_ROOT", &root)
            .env("HOME", &root)
            .env("APPDATA", &root)
            .env("XDG_CONFIG_HOME", &root)
            .spawn()
            .unwrap();
        for _ in 0..500 {
            if root.join("ready").exists() || child.try_wait().unwrap().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success());
        let id = fs::read_to_string(root.join("ready")).unwrap();
        let base = if cfg!(target_os = "macos") {
            root.join("Library/Application Support")
        } else {
            root.clone()
        };
        let folder = crate::appearance::profile(base).join("History");
        let events = read(&folder.join(format!("{id}.jsonl")));
        assert_eq!(
            Library::describe(&events, false),
            ("Interrupted".into(), "They are going".into())
        );
        assert!(
            events
                .iter()
                .any(|(kind, text)| kind == "Partial" && text == "they is going")
        );
        assert_eq!(
            saved_samples(&folder.join(format!("{id}.wav"))).unwrap(),
            vec![0.25; 3200]
        );
        let token = fs::read_to_string(folder.join("hud.current")).unwrap();
        let draft = read(&folder.join(format!("{token}.jsonl")));
        assert_eq!(draft.last().unwrap().1, "working on a draft 🦋");
        assert_eq!(draft[1].1, "ChatGPT");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelled_audio_and_partial_survive() {
        let root = std::env::temp_dir().join(format!(
            "ir-history-{}-{}",
            std::process::id(),
            Local::now().timestamp_micros()
        ));
        fs::create_dir(&root).unwrap();
        let session = Session::in_dir(&root).unwrap();
        let file = root.join(format!("{}.jsonl", session.id));
        session.log.audio(&[0.5, -0.25]);
        session.log.text("Partial", "test words");
        session.log.audio(&[1.0]);
        session.finish("Cancelled").join().unwrap().unwrap();
        let bytes = fs::read(file.with_extension("wav")).unwrap();
        assert_eq!(bytes.len(), 56);
        assert_eq!(&bytes[40..44], &12u32.to_le_bytes());
        assert_eq!(&bytes[44..48], &0.5f32.to_le_bytes());
        File::options()
            .append(true)
            .open(&file)
            .unwrap()
            .write_all(b"[broken\xf0\x9f")
            .unwrap();
        assert_eq!(read(&file)[1].1, "test words");
        assert_eq!(read(&file).last().unwrap().1, "Cancelled");
        fs::remove_dir_all(root).unwrap();
    }
}
