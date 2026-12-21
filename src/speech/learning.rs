// Observe only verified dictation insertions. Never persist fields or transcripts.
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+").unwrap());
type Pairs = BTreeMap<String, String>;
static LOCK: Mutex<()> = Mutex::new(());
fn path() -> Option<PathBuf> {
    Some(
        crate::appearance::path()
            .ok()?
            .with_file_name("learned.json"),
    )
}
fn load() -> (Vec<String>, Pairs) {
    path()
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn key(s: &str) -> String {
    s.split_whitespace().collect::<String>().to_lowercase()
}
fn term(s: &str) -> bool {
    (3..=40).contains(&s.len())
        && s.split_whitespace().count() <= 3
        && s.chars()
            .all(|c| c.is_alphabetic() || c == ' ' || c.is_ascii_digit())
        && s.chars().filter(char::is_ascii_digit).count() <= 2
        && s.chars().filter(|c| c.is_alphabetic()).count() >= 3
}

fn correction(before: &str, after: &str) -> Option<(String, String)> {
    if before == after || before.len().abs_diff(after.len()) > 32 {
        return None;
    }
    let words = |s: &str| WORD.find_iter(s).map(|m| m.range()).collect::<Vec<_>>();
    let (a, b) = (words(before), words(after));
    let start = a
        .iter()
        .zip(&b)
        .take_while(|(x, y)| before[(*x).clone()] == after[(*y).clone()])
        .count();
    let a = &a[start..];
    let b = &b[start..];
    let end = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| before[(*x).clone()] == after[(*y).clone()])
        .count();
    let range = |v: &[std::ops::Range<usize>]| -> Option<_> {
        let changed = &v[..v.len() - end];
        Some(changed.first()?.start..changed.last()?.end)
    };
    let (x, y) = (range(a)?, range(b)?);
    if before[..x.start] != after[..y.start] || before[x.end..] != after[y.end..] {
        return None;
    }
    let (from, to) = (&before[x], &after[y]);
    if !term(from) || !term(to) {
        return None;
    }
    let (old, new) = (key(from), key(to));
    if old != new
        && (old.len().min(new.len()) < 5 || strsim::normalized_levenshtein(&old, &new) < 0.72)
    {
        return None;
    }
    Some((from.to_lowercase(), to.to_owned()))
}
fn record(data: &mut (Vec<String>, Pairs), from: String, to: String) {
    let fingerprint = format!("{:x}", Sha256::digest(format!("{from}\0{to}")));
    if let Some(i) = data.0.iter().position(|h| h == &fingerprint) {
        data.0.remove(i);
        if data.1.len() < 500 || data.1.contains_key(&from) {
            data.1.insert(from, to);
        }
    } else {
        if data.0.len() >= 128 {
            data.0.remove(0);
        }
        data.0.push(fingerprint);
    }
}
pub fn remember(before: &str, after: &str) {
    let Some((from, to)) = correction(before, after) else {
        return;
    };

    let Ok(_guard) = LOCK.lock() else { return };
    let mut data = load();
    record(&mut data, from, to);
    let _ = save(&data);
}

fn save(data: &(Vec<String>, Pairs)) -> std::io::Result<()> {
    let p = path().ok_or_else(|| std::io::Error::other("No vocabulary path"))?;
    fs::create_dir_all(p.parent().unwrap())?;
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let tmp = p.with_extension("tmp");
    let mut file = options.create(true).truncate(true).write(true).open(&tmp)?;
    serde_json::to_writer(&mut file, data)?;
    drop(file);
    fs::rename(tmp, p)
}

pub fn entries() -> Vec<(String, String)> {
    let _guard = LOCK.lock().ok();
    load().1.into_iter().collect()
}
pub fn forget(name: &str) -> std::io::Result<()> {
    let _guard = LOCK
        .lock()
        .map_err(|_| std::io::Error::other("Vocabulary unavailable"))?;
    let mut data = load();
    data.1.remove(name);
    save(&data)
}

fn replace(text: &str, learned: &Pairs) -> String {
    let words = WORD.find_iter(text).collect::<Vec<_>>();
    let mut output = String::new();
    let (mut i, mut cursor) = (0, 0);
    while i < words.len() {
        let start = words[i].start();
        let mut found = None;
        for n in (1..=3.min(words.len() - i)).rev() {
            let end = words[i + n - 1].end();
            let phrase = &text[start..end];
            if !term(phrase) {
                continue;
            }
            if let Some(replacement) = learned.get(&phrase.to_lowercase()) {
                found = Some((n, end, replacement));
                break;
            }
        }
        if let Some((n, end, replacement)) = found {
            output.push_str(&text[cursor..start]);
            output.push_str(replacement);
            cursor = end;
            i += n;
        } else {
            i += 1;
        }
    }
    output.push_str(&text[cursor..]);
    output
}
pub fn apply(text: &str) -> String {
    let _guard = LOCK.lock().ok();
    replace(text, &load().1)
}

// Platform observers supply only the bounded dictated span while focus stays put.
pub fn watch(before: &str, cancel: &AtomicBool, mut sample: impl FnMut() -> Option<String>) {
    let mut last = String::new();
    let mut stable = 0;
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(400));
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let Some(now) = sample() else { break };
        if now == last {
            stable += 1;
        } else {
            last = now;
            stable = 0;
        }
    }
    if stable >= 3 {
        remember(before, &last);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_corrections() {
        let mut data = Default::default();
        for i in 0..2 {
            let (from, to) = correction("Open ray cast now.", "Open Raycast now.").unwrap();
            record(&mut data, from, to);
            if i == 0 {
                assert!(data.1.is_empty());
                assert!(!data.0[0].contains("ray"));
            }
        }
        assert_eq!(replace("Try ray cast!", &data.1), "Try Raycast!");
        assert!(correction("try it", "try it again").is_none());
        assert!(correction("open browser", "open terminal").is_none());
        assert!(correction("send this", "send").is_none());
        assert!(correction("my text", "my text.").is_none());
        assert!(correction("go there", "go here").is_none());
    }
}
