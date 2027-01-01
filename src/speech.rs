mod cleanup;
mod cue;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod grammar;
pub(crate) mod learning;
mod vad;
use crate::{State, media::Playback, model};
use handy_recorder::{AudioChunk, ErrorKind, Recorder, RecorderConfig, Sink};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};
use transcribe_cpp::{Model, RunOptions};

#[cfg(target_os = "linux")]
#[path = "paste_linux.rs"]
mod linux;
#[cfg(not(target_os = "macos"))]
fn clipboard_matches(text: &str) -> bool {
    rune::clipboard::clipboard_read_format("text/plain;charset=utf-8").as_deref()
        == Some(text.as_bytes())
}

#[derive(Default)]
pub struct Speech {
    pub model: Option<PathBuf>,
    pub status: String,
    pub busy: bool,
    pub stop: Option<mpsc::Sender<bool>>,
    #[cfg(not(windows))]
    escape: Option<rune::ShortcutId>,
    pub pause_media: bool,
    pub resume_media: bool,
    pub composing: bool,
    pub recording: Option<thread::JoinHandle<()>>,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

// Keep the complete utterance for the final pass. Preview inference must never
// block audio delivery. A busy decoder catches up from the last accepted offset.
struct LiveSink {
    history: Option<crate::history::Log>,
    meter: Option<std::sync::Arc<std::sync::atomic::AtomicU32>>,
    audio: vad::Audio,
    sent: usize,
    ready: Option<mpsc::Sender<()>>,
    preview: Option<mpsc::SyncSender<Vec<f32>>>,
}
// Share only the strongest RMS level since the last display tick. Never
// queue UI work or wait on the microphone callback.
fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|v| v * v).sum::<f32>() / samples.len().max(1) as f32)
        .sqrt()
        .clamp(0., 1.)
}
fn meter_level(amplitude: f32) -> f32 {
    // -55 dBFS is quiet, -10 dBFS is full scale on the indicator.
    ((20. * amplitude.max(0.0001).log10() + 55.) / 45.).clamp(0., 1.)
}

impl Sink for LiveSink {
    fn process_chunk(&mut self, chunk: AudioChunk<'_>) {
        if chunk.valid_frames > 0
            && let Some(start) = self.ready.take()
        {
            let _ = start.send(());
        }
        if let Some(meter) = &self.meter {
            meter.fetch_max(
                rms(&chunk.samples[..chunk.valid_frames]).to_bits(),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        if let Some(log) = &self.history {
            log.audio(&chunk.samples[..chunk.valid_frames]);
        }
        let samples = self.audio.push(&chunk.samples[..chunk.valid_frames]);
        if let Some(tx) = &self.preview
            && samples.len() - self.sent >= 2560
        {
            let end = (self.sent + 16000).min(samples.len());
            match tx.try_send(samples[self.sent..end].to_vec()) {
                Ok(()) => self.sent = end,
                Err(mpsc::TrySendError::Disconnected(_)) => self.preview = None,
                Err(_) => {}
            }
        }
    }
}

fn load_session(path: &Path) -> Result<transcribe_cpp::Session, String> {
    Model::load(path)
        .and_then(|model| model.session())
        .map_err(|e| e.to_string())
}

fn preview(
    session: &mut transcribe_cpp::Session,
    chunks: mpsc::Receiver<Vec<f32>>,
    mut show: impl FnMut(String),
) -> Result<(), String> {
    let options = transcribe_cpp::StreamOptions {
        family: Some(transcribe_cpp::StreamExtension::ParakeetBuffered(
            transcribe_cpp::ParakeetBufferedStreamOptions {
                left_ms: None,
                chunk_ms: Some(160),
                right_ms: Some(400),
            },
        )),
        ..Default::default()
    };
    let mut stream = session
        .stream(&RunOptions::default(), &options)
        .map_err(|e| e.to_string())?;
    let mut last = String::new();
    for chunk in chunks {
        stream.feed(&chunk).map_err(|e| e.to_string())?;
        let words = stream.text().display();
        if !words.trim().is_empty() && words != last {
            show(words.clone());
            last = words;
        }
    }
    Ok(())
}

fn transcribe(session: &mut transcribe_cpp::Session, samples: &[f32]) -> Result<String, String> {
    let text = session
        .run(samples, &RunOptions::default())
        .map_err(|e| e.to_string())?
        .text;
    if text.trim().is_empty() {
        return Err("No speech detected.".into());
    }
    Ok(text)
}

pub(crate) fn retry_audio(
    model_path: Option<&Path>,
    samples: &[f32],
    stage: impl FnMut(&'static str, &str),
) -> Result<String, String> {
    let path = match model_path {
        Some(p) if p.is_file() => p.to_owned(),
        _ => model::prepare(|_| {})?.0,
    };
    let mut session = load_session(&path)?;
    finish_text(
        transcribe(&mut session, samples)?,
        &false.into(),
        stage,
        |_| {},
    )
}

pub(super) fn finish_text(
    raw: String,
    _cancel: &std::sync::atomic::AtomicBool,
    mut stage: impl FnMut(&'static str, &str),
    _proofreading: impl FnMut(String),
) -> Result<String, String> {
    stage("Raw", &raw);
    let text = cleanup::clean(&raw, &cleanup::vocabulary(), true)?;
    stage("Cleaned", &text);
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if !_cancel.load(std::sync::atomic::Ordering::Acquire) {
        let mut show = _proofreading;
        show(text.clone());
        if let Some(corrected) = grammar::correct(&text, _cancel, |words| {
            stage("Proofreading", &words);
            show(words);
        }) {
            stage("Proofread", &corrected);
            return Ok(learning::apply(&corrected));
        }
    }
    Ok(learning::apply(&text))
}

// The recording worker owns delivery. This also works with the main window closed.
fn copy_transcript(text: &str) -> bool {
    rune::clipboard::clipboard_write_formats(rune::ClipboardOffer::new().text(text)).is_ok()
}

fn deliver_copy(
    result: &Result<String, String>,
    cancelled: impl Fn() -> bool,
    mut write: impl FnMut(&str) -> bool,
) -> bool {
    let Ok(text) = result else { return false };
    if text.trim().is_empty() {
        return false;
    }
    for delay in [0, 30, 90] {
        if delay > 0 {
            thread::sleep(Duration::from_millis(delay));
        }
        if cancelled() {
            return false;
        }
        if write(text) {
            return true;
        }
    }
    false
}

impl Speech {
    pub fn load_playback(&mut self) {
        let values = crate::appearance::path()
            .ok()
            .and_then(|p| std::fs::read(p.with_file_name("playback.json")).ok())
            .and_then(|bytes| serde_json::from_slice::<[bool; 2]>(&bytes).ok())
            .unwrap_or([true, true]);
        [self.pause_media, self.resume_media] = values;
    }
    pub fn save_playback(&mut self) {
        if crate::appearance::path()
            .and_then(|p| {
                std::fs::create_dir_all(p.parent().unwrap())?;
                std::fs::write(
                    p.with_file_name("playback.json"),
                    format!("[{},{}]", self.pause_media, self.resume_media),
                )
            })
            .is_err()
        {
            self.status = "Could not save playback preferences.".into();
        }
    }
}

impl State {
    pub fn prepare(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if self.speech.busy {
            return;
        }
        self.speech.busy = true;
        self.speech.status = "Checking local speech model…".into();
        thread::spawn(move || {
            let result = model::prepare(|info| handle.update(move |s, _| s.speech.status = info));
            handle.update(move |s, _| {
                s.speech.busy = false;
                match result {
                    Ok((path, name)) => {
                        s.speech.model = Some(path);
                        s.speech.status = format!("{name} · On device");
                    }
                    Err(e) => s.speech.status = e,
                }
            });
        });
    }
    fn set_escape(&mut self, enabled: bool) {
        #[cfg(windows)]
        self.keys.cancel_on_escape(enabled);
        #[cfg(not(windows))]
        if let Some(handle) = &self.handle {
            if enabled && self.speech.escape.is_none() {
                // A Wayland portal may open a permission dialog for each new
                // binding. Don't block the microphone on an interactive request.
                #[cfg(target_os = "linux")]
                if std::env::var_os("WAYLAND_DISPLAY").is_some()
                    && std::env::var("RUNE_BACKEND").as_deref() != Ok("x11")
                {
                    return;
                }
                match handle
                    .register_shortcut("escape".parse().unwrap(), |s, _| s.cancel_dictation())
                {
                    Ok(id) => self.speech.escape = Some(id),
                    Err(err) => {
                        self.keys.notice = format!("Escape unavailable during dictation: {err}")
                    }
                }
            } else if !enabled && let Some(id) = self.speech.escape {
                match handle.unregister_shortcut(id) {
                    Ok(()) => self.speech.escape = None,
                    Err(err) => self.keys.notice = format!("Could not release Escape: {err}"),
                }
            }
        }
    }

    pub fn cancel_dictation(&mut self) {
        self.set_escape(false);
        if let Some(stop) = self.speech.stop.take() {
            self.speech
                .cancel
                .store(true, std::sync::atomic::Ordering::Release);
            let _ = stop.send(false);
            self.speech.status = "Recording cancelled.".into();
            self.listening("");
        }
    }

    pub fn dictate_global(&mut self) {
        if let Some(stop) = self.speech.stop.take() {
            self.set_escape(false);
            let _ = stop.send(true);
            self.speech.status = "Transcribing locally…".into();
            self.listening("Transcribing");
            return;
        }
        if self.speech.busy {
            if self.speech.model.is_none() {
                self.hud_notice("Loading model");
            }
            return;
        }
        let Some(path) = self.speech.model.clone() else {
            self.hud_notice("Loading model");
            self.prepare();
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let (send, recv) = mpsc::channel();
        self.speech.stop = Some(send);
        self.set_escape(true);
        self.speech.busy = true;
        self.speech.status = "Starting microphone…".into();
        self.listening("Starting…");
        let pause = self.speech.pause_media;
        let resume = self.speech.resume_media;
        let composing = self.speech.composing;
        let external = !composing;
        self.speech
            .cancel
            .store(true, std::sync::atomic::Ordering::Release);
        self.speech.cancel = Default::default();
        let cancel = self.speech.cancel.clone();
        self.speech.recording = Some(thread::spawn(move || {
            let history = crate::history::Session::start().ok();
            let log = history.as_ref().map(|h| h.log.clone());
            let active = history.as_ref().map(|h| h.id);
            handle.update(move |s, _| {
                s.library.active = active;
                if s.page == crate::Page::History {
                    s.library.refresh(s.handle.clone());
                }
            });
            #[cfg(target_os = "macos")]
            let target = external
                .then(|| {
                    crate::keyboard::executable().ok().and_then(|path| {
                        std::process::Command::new(path)
                            .args(["--insert", "--observe"])
                            .stdout(std::process::Stdio::piped())
                            .stdin(std::process::Stdio::piped())
                            .spawn()
                            .ok()
                    })
                })
                .flatten();
            let mut live = None;
            let mut mic_error = None;
            let result = (|| -> Result<String, String> {
                let (fail, failed) = mpsc::channel();
                let recorder =
                    Recorder::open_with_failure_handler(RecorderConfig::speech(), move |_| {
                        let _ = fail.send(());
                    })
                    .map_err(|e| {
                        mic_error = Some(e.kind());
                        format!("Microphone unavailable: {e}")
                    })?;
                let (ready, started) = mpsc::channel();
                let mut media = None;
                if recv.try_recv().is_ok() {
                    return Err("Recording cancelled.".into());
                }
                let (audio, chunks) = mpsc::sync_channel(2);
                live = Some({
                    let partial = log.clone();
                    let path = path.clone();
                    let ui = handle.clone();
                    thread::spawn(move || {
                        let mut session = load_session(&path)?;
                        let _ = preview(&mut session, chunks, |words| {
                            if let Some(log) = &partial {
                                log.text("Partial", &words);
                            }
                            ui.update(move |s, _| {
                                if s.speech.stop.is_some() {
                                    s.live_words(words);
                                }
                            });
                        });
                        Ok::<_, String>(session)
                    })
                });
                let meter = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
                recorder
                    .start(LiveSink {
                        meter: Some(meter.clone()),
                        history: log.clone(),
                        audio: vad::Audio::new(true),
                        sent: 0,
                        ready: Some(ready),
                        preview: Some(audio),
                    })
                    .map_err(|e| {
                        mic_error = Some(e.error.kind());
                        format!("Could not start microphone: {}", e.error)
                    })?;
                let cue = cue::RecordingCue::start(&handle);
                handle.update(move |s, _| {
                    if s.speech.stop.is_some() {
                        s.speech.status = "Listening · Press again to stop".into();
                        s.listening("Listening");
                    }
                });
                let start = std::time::Instant::now();
                let mut tick = start;
                let mut level = 0f32;
                let keep = loop {
                    if tick.elapsed() >= Duration::from_millis(50) {
                        tick = std::time::Instant::now();
                        let amplitude =
                            f32::from_bits(meter.swap(0, std::sync::atomic::Ordering::Relaxed));
                        level = meter_level(amplitude).max((level - 0.18).max(0.));
                        handle.update(move |s, _| {
                            if s.speech.stop.is_some() {
                                s.meter_tick(level);
                            }
                        });
                    }
                    if failed.try_recv().is_ok() {
                        return Err("Microphone disconnected.".into());
                    }
                    if pause && media.is_none() && started.try_recv().is_ok() {
                        media = Some(Playback::start(resume));
                    }
                    match recv.recv_timeout(Duration::from_millis(20)) {
                        Ok(keep) => break keep,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break false,
                        Err(_) if start.elapsed() >= Duration::from_secs(120) => break true,
                        _ => {}
                    }
                };
                let stopped = recorder.stop().map_err(|e| e.to_string())?;
                drop(recorder);
                drop(cue);
                handle.update(move |s, _| {
                    if s.speech.stop.take().is_some() {
                        s.set_escape(false);
                        s.listening("Transcribing");
                    }
                });
                drop(media);
                if !keep {
                    return Err("Recording cancelled.".into());
                }
                if !stopped.is_complete() {
                    return Err("Microphone interrupted. Try again.".into());
                }
                let LiveSink { audio, preview, .. } = stopped.sink;
                drop(preview);
                let samples = audio.finish();
                if samples.is_empty() {
                    return Err("No speech detected.".into());
                }
                if samples.len() < 2400 {
                    return Err("Recording too short.".into());
                }
                let mut session = match live.take() {
                    Some(worker) => worker.join().map_err(|_| "Preview worker stopped")??,
                    None => load_session(&path)?,
                };
                finish_text(
                    transcribe(&mut session, &samples)?,
                    &cancel,
                    |stage, text| {
                        if let Some(log) = &log {
                            log.text(stage, text);
                        }
                    },
                    |words| {
                        handle.update(move |s, _| s.proofreading(words));
                    },
                )
            })();
            // Also drain pending preview revisions on cancellation or device errors.
            if let Some(worker) = live {
                let _ = worker.join();
            }
            if let (Some(log), Ok(text)) = (&log, &result) {
                log.text("Final", text);
            }
            let status = if cancel.load(std::sync::atomic::Ordering::Acquire) {
                "Cancelled"
            } else {
                result
                    .as_ref()
                    .map(|_| "Complete")
                    .unwrap_or_else(|e| e.as_str())
            };
            let saved = history.is_some_and(|h| h.finish(status));
            let observer_cancel = cancel.clone();
            let cancelled = move || cancel.load(std::sync::atomic::Ordering::Acquire);
            if let Ok(text) = &result
                && !cancelled()
            {
                let final_text = text.clone();
                handle.update(move |s, _| s.final_words(final_text));
            }
            let copied = deliver_copy(&result, &cancelled, copy_transcript);
            // Match Handy's pre-paste delay. Keep the transcript on the clipboard.
            if external && copied {
                thread::sleep(Duration::from_millis(60));
            }
            // Insert at the cursor in use now, not where the recording started.
            #[cfg(target_os = "linux")]
            let target = external.then(linux::target).flatten();
            #[cfg(target_os = "linux")]
            let internal = target
                .as_ref()
                .is_some_and(|t| t.starts_with(&format!("{} ", std::process::id())));
            #[cfg(target_os = "linux")]
            let inserted = !internal
                && copied
                && !cancelled()
                && target.as_ref().is_some_and(|field| {
                    result.as_ref().is_ok_and(|text| linux::paste(field, text))
                });
            #[cfg(target_os = "linux")]
            let inserted = inserted.then_some("Inserted");
            #[cfg(target_os = "macos")]
            let (inserted, internal) = target.map_or((None, false), |mut process| {
                use std::io::{BufRead, BufReader, Write};
                let input = process.stdin.take();
                if let (Some(mut input), Some(output), true, Ok(text)) = (
                    input,
                    process.stdout.take(),
                    copied && !cancelled(),
                    &result,
                ) {
                    let mut lines = BufReader::new(output).lines();
                    if writeln!(input, "{}", serde_json::json!(text)).is_ok()
                        && lines.next().and_then(Result::ok).as_deref() == Some("verified")
                    {
                        let original = text.clone();
                        let stop = observer_cancel;
                        thread::spawn(move || {
                            learning::watch(&original, &stop, || {
                                writeln!(input, "sample").ok()?;
                                serde_json::from_str(&lines.next()?.ok()?).ok()
                            });
                            drop(input);
                            let _ = process.wait();
                        });
                        return (Some("Inserted"), false);
                    }
                }
                match process.wait().ok().and_then(|s| s.code()) {
                    Some(0) => (Some("Inserted"), false),
                    Some(3) => (Some("Pasted"), false),
                    code => (None, code == Some(2)),
                }
            });
            #[cfg(windows)]
            let target = external.then(crate::windows_keys::target);
            #[cfg(windows)]
            let internal = target == Some(-1);
            #[cfg(windows)]
            let inserted = result
                .as_ref()
                .ok()
                .filter(|text| external && copied && !cancelled() && clipboard_matches(text))
                .and_then(|_| crate::windows_keys::insert())
                .map(|seen| if seen { "Inserted" } else { "Pasted" });
            #[cfg(any(windows, target_os = "linux"))]
            if inserted.is_some()
                && let (Some(field), Ok(value)) = (target, &result)
                && value.len() <= 1024
            {
                let original = value.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(100));
                    #[cfg(target_os = "linux")]
                    linux::observe(field, original, observer_cancel);
                    #[cfg(windows)]
                    if crate::windows_keys::dictated_field(field).as_deref() == Some(&original) {
                        learning::watch(&original, &observer_cancel, || {
                            crate::windows_keys::dictated_field(field)
                        });
                    }
                });
            }
            handle.update(move |s, _| {
                if cancelled() || (composing && result.is_ok()) {
                    s.listening("");
                } else if let Some(notice) = inserted {
                    s.hud_notice(notice);
                }
                s.library.active = None;
                if s.page == crate::Page::History {
                    s.library.refresh(s.handle.clone());
                }
                if !saved {
                    s.library.message = "Could not save all dictation data.".into();
                }
                s.set_escape(false);
                s.speech.stop = None;
                s.speech.busy = false;
                if cancelled() {
                    s.speech.status = "Recording cancelled.".into();
                    return;
                }
                match result {
                    Ok(text) => {
                        s.speech.status = if copied {
                            "Transcript copied."
                        } else {
                            "Clipboard unavailable."
                        }
                        .into();
                        if composing && !s.speech.composing {
                            s.hud_notice("Copied");
                        } else if inserted.is_none() {
                            if composing || internal || !copied {
                                s.transcript(text, copied)
                            } else {
                                s.hud_notice("Copied");
                            }
                        }
                        if !copied {
                            s.hud_notice("Copy failed");
                        }
                    }
                    Err(e) => {
                        s.hud_notice(failure_notice(mic_error, &e));
                        s.speech.status = e;
                    }
                }
                if !saved {
                    s.speech.status = "History write failed.".into();
                    s.hud_notice("History write failed");
                }
            });
        }));
    }
}

fn failure_notice(mic: Option<ErrorKind>, message: &str) -> &'static str {
    match mic {
        Some(ErrorKind::DeviceUnavailable) => "No microphone found. Connect a microphone.",
        Some(ErrorKind::PermissionDenied) => "Allow microphone access in system settings.",
        Some(ErrorKind::DeviceBusy) => "Microphone in use by another app.",
        Some(ErrorKind::OpenTimedOut) => "Microphone timed out. Try again.",
        Some(_) => "Could not start microphone.",
        None => match message {
            "No speech detected." => "No speech detected",
            "Recording too short." => "Recording too short",
            "Microphone disconnected." => "Microphone disconnected",
            "Microphone interrupted. Try again." => "Microphone interrupted. Try again.",
            _ => "Dictation failed",
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn explains_microphone_failure_without_exposing_driver_details() {
        use super::{ErrorKind, failure_notice};
        assert_eq!(
            failure_notice(Some(ErrorKind::DeviceUnavailable), "driver"),
            "No microphone found. Connect a microphone."
        );
        assert!(failure_notice(Some(ErrorKind::PermissionDenied), "driver").contains("access"));
        assert_eq!(
            failure_notice(None, "No speech detected."),
            "No speech detected"
        );
    }

    #[test]
    fn meter_tracks_signal_energy() {
        assert_eq!(super::meter_level(super::rms(&[])), 0.);
        assert_eq!(super::meter_level(super::rms(&[0.; 128])), 0.);
        let soft = super::meter_level(super::rms(&[-0.01, 0.01]));
        assert!(soft > 0. && soft < super::meter_level(super::rms(&[-0.15, 0.15])));
        assert_eq!(super::meter_level(super::rms(&[1.])), 1.);
    }
    #[test]
    fn cancellation_stops_without_delivery() {
        let mut state = crate::State::default();
        let (tx, rx) = std::sync::mpsc::channel();
        state.speech.stop = Some(tx);
        state.cancel_dictation();
        assert!(!rx.recv().unwrap());
        assert!(state.speech.stop.is_none());
        assert!(
            state
                .speech
                .cancel
                .load(std::sync::atomic::Ordering::Acquire)
        );
    }
    #[test]
    fn copy_is_independent_of_insertion_and_skips_cancelled_or_empty_audio() {
        let text = Ok("A local transcript 📝".to_string());
        let mut written = Vec::new();
        assert!(super::deliver_copy(
            &text,
            || false,
            |v| {
                written.push(v.to_owned());
                written.len() == 2
            }
        ));
        assert_eq!(written, ["A local transcript 📝"; 2]);
        assert!(!super::deliver_copy(&text, || true, |_| panic!()));
        assert!(!super::deliver_copy(
            &Err("no audio".into()),
            || false,
            |_| panic!()
        ));
        assert!(!super::deliver_copy(
            &Ok(" ".into()),
            || false,
            |_| panic!()
        ));
    }

    #[test]
    #[ignore = "Requires a verified model and an IR_TEST_PCM 16kHz mono f32 fixture"]
    fn english() {
        let path = super::model::prepare(|_| {}).unwrap().0;
        let audio = std::fs::read(std::env::var("IR_TEST_PCM").unwrap()).unwrap();
        let samples = audio
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| f32::from_le_bytes(*v))
            .collect::<Vec<_>>();
        let mut audio = super::vad::Audio::new(true);
        for chunk in samples.chunks(317) {
            audio.push(chunk);
        }
        let samples = audio.finish();
        assert!(!samples.is_empty());
        let mut session = super::load_session(&path).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        for chunk in samples.chunks(4000) {
            tx.send(chunk.to_vec()).unwrap();
        }
        drop(tx);
        let mut partials = Vec::new();
        super::preview(&mut session, rx, |s| partials.push(s)).unwrap();
        println!("Live: {partials:?}");
        assert!(!partials.is_empty());
        let text = super::transcribe(&mut session, &samples).unwrap();
        let cleaned = super::cleanup::clean(&text, &[], true).unwrap();
        println!("Parakeet: {text}\nCleaned: {cleaned}");
        assert!(cleaned.to_lowercase().contains("quick brown fox"));
    }
}
