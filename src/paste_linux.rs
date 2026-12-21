use std::process::Command;
pub fn target() -> Option<String> {
    let out = Command::new("timeout")
        .args([
            "2",
            "/usr/bin/python3",
            "-I",
            "-c",
            include_str!("../native/linux/focus.py"),
        ])
        .output()
        .ok()?;
    let field = String::from_utf8(out.stdout).ok()?;
    (out.status.success() && !field.is_empty()).then_some(field)
}
pub fn paste(original: &str, text: &str) -> bool {
    if target().as_deref() != Some(original) || !super::clipboard_matches(text) {
        return false;
    }
    let mut cmd = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let mut c = Command::new("wtype");
        c.args(["-M", "ctrl", "-k", "v", "-m", "ctrl"]);
        c
    } else {
        let mut c = Command::new("xdotool");
        c.args(["key", "--clearmodifiers", "ctrl+v"]);
        c
    };
    cmd.status().is_ok_and(|s| s.success())
}

pub fn observe(
    original: String,
    text: String,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use std::{
        io::{BufRead, BufReader, Write},
        process::Stdio,
    };
    let Ok(mut child) = Command::new("timeout")
        .args([
            "16",
            "/usr/bin/python3",
            "-I",
            "-c",
            include_str!("../native/linux/focus.py"),
            original.trim(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
    else {
        return;
    };
    if let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) {
        let mut lines = BufReader::new(output).lines();
        let mut sample = || {
            writeln!(input, "sample").ok()?;
            serde_json::from_str::<String>(&lines.next()?.ok()?).ok()
        };
        if sample().as_deref() == Some(&text) {
            super::learning::watch(&text, &cancel, sample);
        }
    }
    let _ = child.wait();
}
