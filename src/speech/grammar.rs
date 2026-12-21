use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

// The model streams a growing prefix. Only splice after a complete word that
// we can locate in the source. Hold uncertain edits until a later anchor.
fn preview(original: &str, snapshot: &str) -> Option<String> {
    let (prefix, _) = snapshot.rsplit_once(char::is_whitespace)?;
    let prefix = prefix.trim_end();
    let anchor = prefix.split_whitespace().next_back()?;
    let normalize = |word: &str| {
        word.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let key = normalize(anchor);
    if key.is_empty() {
        return None;
    }
    let pos = prefix.split_whitespace().count() - 1;
    let mut tail = original;
    let mut best = None;
    for (i, word) in original.split_whitespace().enumerate().take(pos + 5) {
        tail = &tail.trim_start()[word.len()..];
        let distance = pos.abs_diff(i);
        if distance <= 4 && normalize(word) == key && best.is_none_or(|(d, _)| distance < d) {
            best = Some((distance, tail));
            if distance == 0 {
                break;
            }
        }
    }
    let (_, tail) = best?;
    Some(format!("{prefix}{tail}"))
}

pub fn correct(text: &str, cancel: &AtomicBool, mut show: impl FnMut(String)) -> Option<String> {
    if text.len() > 6000 || cancel.load(Ordering::Acquire) {
        return None;
    }
    let mut child = Command::new(crate::keyboard::executable().ok()?)
        .arg("--grammar")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let start = Instant::now();
    let written = child.stdin.take()?.write_all(text.as_bytes()).is_ok();
    let stdout = child.stdout.take()?;
    // Drain stdout during generation. A long transcript can fill the pipe
    // many times, and the timeout still has to work if the model stalls.
    let (send, recv) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let frame = line
                .ok()
                .and_then(|s| serde_json::from_str::<String>(&s).ok());
            if send.send(frame).is_err() {
                break;
            }
        }
    });
    let mut output = String::new();
    let mut last = text.to_owned();
    let complete = loop {
        if !written || cancel.load(Ordering::Acquire) || start.elapsed() > Duration::from_secs(10) {
            break false;
        }
        match recv.recv_timeout(Duration::from_millis(20)) {
            Ok(Some(frame)) => {
                if frame.len() > text.len() * 2 + 16 {
                    break false;
                }
                if let Some(next) = preview(text, &frame)
                    && next != last
                {
                    last.clone_from(&next);
                    show(next);
                }
                output = frame;
            }
            Ok(None) => break false,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break true,
        }
    };
    if !complete {
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    reader.join().ok()?;
    let output = output.trim();
    (complete
        && status.success()
        && !cancel.load(Ordering::Acquire)
        && output.chars().any(char::is_alphanumeric)
        && output.len() * 2 >= text.len())
    .then(|| output.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_revisions_keep_the_unfinished_tail() {
        let original = "they is going to the café tomorrow";
        assert_eq!(preview(original, "They are go"), None);
        assert_eq!(
            preview(original, "They are going t").unwrap(),
            "They are going to the café tomorrow"
        );
        assert_eq!(
            preview("one two\nthree", "One, two!\n").unwrap(),
            "One, two!\nthree"
        );
        assert_eq!(
            preview("it is very very cold now", "It is very cold n").unwrap(),
            "It is very cold now"
        );
    }

    #[test]
    #[ignore = "Requires the on-device Apple Intelligence model"]
    fn local_grammar() {
        let mut frames = vec![];
        let result = correct("they is going to the shop tomorrow", &false.into(), |s| {
            frames.push(s)
        })
        .unwrap();
        println!("{frames:?} -> {result}");
        assert!(
            frames
                .iter()
                .any(|s| s.starts_with("They are") && s.ends_with("tomorrow"))
        );
        assert!(result.starts_with("They are") && result.ends_with('.'));
    }
}
