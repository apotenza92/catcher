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

#[cfg(not(target_os = "macos"))]
pub(crate) fn launch(target: usize, draft: &str, files: &[PathBuf]) -> Result<(), String> {
    use std::{
        io::Write,
        process::Stdio,
        time::{Duration, Instant},
    };
    let request = serde_json::to_vec(&serde_json::json!({
        "target":target, "draft":draft, "files":files
    }))
    .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let mut cmd = {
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
    set_zone(&mut cmd, target)?;
    // Drafts and file paths never appear in the command line.
    let mut child = cmd
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let written = child.stdin.take().unwrap().write_all(&request);
    let deadline = Instant::now() + Duration::from_secs(75);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if written.is_ok() && status.success() {
                return Ok(());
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
    Err(format!("Check {} before retrying.", APPS[target]))
}

#[cfg(target_os = "macos")]
pub(crate) fn launch(target: usize, draft: &str, files: &[PathBuf]) -> Result<(), String> {
    use std::{io::Write, process::Stdio};
    let mut cmd = Command::new(crate::keyboard::executable().map_err(|_| "Missing helper")?);
    set_zone(&mut cmd, target)?;
    let mut child = cmd
        .arg("--capture")
        .args(files)
        .arg(target.to_string())
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let written = child.stdin.take().unwrap().write_all(draft.as_bytes());
    let status = child.wait().map_err(|e| e.to_string())?;
    if written.is_ok() && status.success() {
        Ok(())
    } else {
        Err(format!(
            "Couldn't verify sending to {}. Check before retrying.",
            APPS[target]
        ))
    }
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
    pub fn deliver(self, files: &[PathBuf]) -> (Result<(), String>, bool) {
        let result = launch(self.destination, &self.draft, files);
        let status = if result.is_ok() {
            "Sent"
        } else {
            "Unconfirmed"
        };
        (result, self.finish(status))
    }
}
