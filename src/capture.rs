use std::{path::PathBuf, process::Command};

pub const APPS: [&str; 4] = ["T3 Code", "ChatGPT", "Claude", "Hermes"];

pub const ACTION: &str = "Send";

// Optional per-installation pin. Keep personal zone names out of the public build.
fn set_zone(cmd: &mut Command, target: usize) -> Result<(), String> {
    cmd.env_remove("CATCHER_HERMES_ZONE");
    if target == 3 {
        let path = crate::appearance::path()
            .map_err(|e| e.to_string())?
            .with_file_name("hermes-zone");
        if path.try_exists().map_err(|e| e.to_string())? {
            let zone = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            if zone.trim().is_empty() {
                return Err("Empty Hermes zone".into());
            }
            cmd.env("CATCHER_HERMES_ZONE", zone.trim());
        }
    }
    Ok(())
}

// Opens a new chat with the prompt already in its composer.
#[cfg(any(windows, test))]
pub fn prompt_link(prompt: &str, target: usize) -> String {
    let mut link = String::from(
        [
            "t3code://new?prompt=",
            "codex://threads/new?mode=chat&prompt=",
            "claude://claude.ai/new?q=",
        ][target],
    );
    for byte in prompt.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            link.push(byte as char);
        } else {
            link.push_str(&format!("%{byte:02X}"));
        }
    }
    link
}

// Composers render Markdown, so markers and spacing can differ from the prompt.
// Everything else must still match in order.
#[cfg(any(windows, test))]
pub fn same_prompt(value: &str, prompt: &str) -> bool {
    let plain = |text: &str| {
        text.chars()
            .filter(|c| {
                !c.is_whitespace() && !"*_`#->+~|\\[]()•\u{200b}\u{feff}\u{fffc}".contains(*c)
            })
            .collect::<String>()
    };
    if value.strip_suffix('\n').unwrap_or(value) == prompt {
        return true;
    }
    let expected = plain(prompt);
    !expected.is_empty() && plain(value) == expected
}

// Claude adds a link's prompt on a new line below text that was already there.
#[cfg(any(windows, test))]
pub fn text_before<'a>(prompt: &str, value: &'a str) -> Option<&'a str> {
    let value = value.strip_suffix('\n').unwrap_or(value);
    let before = value.strip_suffix(prompt)?.strip_suffix('\n')?;
    (!before.is_empty() && !same_prompt(before, prompt)).then_some(before)
}

// The helper's exit code when the app already holds a different unsent draft.
pub const BLOCKED: i32 = 4;
const UNCONFIRMED: &str = "Send not confirmed";
const HAS_DRAFT: &str = "Clear the app’s unsent draft first";

#[cfg(not(target_os = "macos"))]
pub(crate) fn launch(target: usize, draft: &str, files: &[PathBuf]) -> Result<(), &'static str> {
    use std::{
        io::Write,
        process::Stdio,
        time::{Duration, Instant},
    };
    let request = serde_json::to_vec(&serde_json::json!({
        "target":target, "draft":draft, "files":files
    }))
    .map_err(|_| UNCONFIRMED)?;
    #[cfg(windows)]
    let mut cmd = if target < 3 {
        let mut cmd = Command::new(crate::keyboard::executable().map_err(|_| UNCONFIRMED)?);
        cmd.arg("--capture");
        cmd
    } else {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-Command",
            include_str!("../native/windows/capture.ps1"),
        ])
        .creation_flags(0x08000000);
        cmd
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut cmd = Command::new("/usr/bin/python3");
        cmd.args(["-I", "-c", include_str!("../native/linux/capture.py")]);
        cmd
    };
    set_zone(&mut cmd, target).map_err(|_| "Check hermes-zone")?;
    // Pass the full draft and file paths through stdin, not the command line.
    let mut child = cmd.stdin(Stdio::piped()).spawn().map_err(|_| UNCONFIRMED)?;
    let written = child.stdin.take().unwrap().write_all(&request);
    let deadline = Instant::now() + Duration::from_secs(75);
    loop {
        if let Some(status) = child.try_wait().map_err(|_| UNCONFIRMED)? {
            if written.is_ok() && status.success() {
                return Ok(());
            }
            if status.code() == Some(BLOCKED) {
                return Err(HAS_DRAFT);
            }
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(UNCONFIRMED)
}

#[cfg(target_os = "macos")]
pub(crate) fn launch(target: usize, draft: &str, files: &[PathBuf]) -> Result<(), &'static str> {
    use std::{io::Write, process::Stdio};
    let mut cmd = Command::new(crate::keyboard::executable().map_err(|_| UNCONFIRMED)?);
    set_zone(&mut cmd, target).map_err(|_| "Check hermes-zone")?;
    let mut child = cmd
        .arg("--capture")
        .args(files)
        .arg(target.to_string())
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|_| UNCONFIRMED)?;
    let written = child.stdin.take().unwrap().write_all(draft.as_bytes());
    let status = child.wait().map_err(|_| UNCONFIRMED)?;
    if written.is_ok() && status.success() {
        Ok(())
    } else if status.code() == Some(BLOCKED) {
        Err(HAS_DRAFT)
    } else {
        Err(UNCONFIRMED)
    }
}

// Run one handoff in a separate process, so a stuck app can't block Catcher.
#[cfg(windows)]
pub fn handoff() -> i32 {
    let request = || -> Option<(usize, String, Vec<PathBuf>)> {
        let value: serde_json::Value = serde_json::from_reader(std::io::stdin()).ok()?;
        Some((
            value["target"].as_u64()? as usize,
            value["draft"].as_str()?.into(),
            value["files"]
                .as_array()?
                .iter()
                .filter_map(|f| Some(f.as_str()?.into()))
                .collect(),
        ))
    };
    request().map_or(1, |r| crate::capture_windows::run(r.0, &r.1, &r.2))
}

#[test]
fn prompts_survive_links_and_markdown() {
    assert_eq!(
        prompt_link("a&b #1\n🌱+", 1),
        "codex://threads/new?mode=chat&prompt=a%26b%20%231%0A%F0%9F%8C%B1%2B"
    );
    assert!(same_prompt("hello\n", "hello"));
    assert!(same_prompt("one\ntwo\n", "- one\n- **two**"));
    assert!(same_prompt("", "") && !same_prompt("typed", ""));
    assert!(!same_prompt("old draft hello", "hello") && !same_prompt("hell", "hello"));
    assert!(!same_prompt("", "***"));
    assert_eq!(text_before("new", "old\ntext\nnew\n"), Some("old\ntext"));
    assert!(text_before("new", "new").is_none() && text_before("new", "new\nnew").is_none());
    assert!(text_before("new", "renew").is_none());
}

// Both the HUD and editor take one snapshot per explicit submission.
pub(crate) struct Submission {
    pub draft: String,
    destination: usize,
    #[cfg(feature = "speech")]
    history: Option<crate::history::Prompt>,
}
impl Submission {
    pub fn new(destination: usize, draft: String) -> Self {
        #[cfg(feature = "speech")]
        let history = crate::history::Prompt::start(APPS[destination], &draft).ok();
        Self {
            draft,
            destination,
            #[cfg(feature = "speech")]
            history,
        }
    }
    #[cfg(feature = "speech")]
    pub fn recorded(&self) -> bool {
        self.history.is_some()
    }
    pub fn finish(self, status: &str) -> bool {
        #[cfg(feature = "speech")]
        {
            self.history.is_some_and(|h| h.finish(status))
        }
        #[cfg(not(feature = "speech"))]
        {
            let _ = status;
            true
        }
    }
    pub fn deliver(self, files: &[PathBuf]) -> (Result<(), &'static str>, bool) {
        let result = launch(self.destination, &self.draft, files);
        let status = match result {
            Ok(()) => "Sent",
            Err(HAS_DRAFT) => "Not sent",
            Err(_) => "Unconfirmed",
        };
        (result, self.finish(status))
    }
}
