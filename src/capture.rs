use std::{path::PathBuf, process::Command};

pub const APPS: [&str; 3] = ["T3 Code", "ChatGPT", "Claude"];

pub const ACTION: &str = if cfg!(target_os = "macos") {
    "Send"
} else {
    "Copy & open"
};

#[cfg(windows)]
pub(crate) fn launch(target: usize, _draft: &str, _files: &[PathBuf]) -> Result<(), String> {
    let mut cmd = Command::new("powershell.exe");
    let name = APPS[target];
    cmd.args(["-NoProfile","-NonInteractive","-Command"]).arg(format!("$a = Get-StartApps | Where-Object {{ $_.Name -eq '{name}' -or $_.Name -eq '{name} (Nightly)' }} | Select-Object -First 1; if (!$a) {{ exit 1 }}; Start-Process explorer.exe ('shell:AppsFolder\\' + $a.AppID)"));
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let status = cmd.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "Could not open {}. The draft is on the clipboard.",
            APPS[target]
        ))
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn launch(target: usize, draft: &str, files: &[PathBuf]) -> Result<(), String> {
    use std::{io::Write, process::Stdio};
    let mut child = Command::new(crate::keyboard::executable().map_err(|_| "Missing helper")?)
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

#[cfg(target_os = "linux")]
pub(crate) fn launch(target: usize, _draft: &str, _files: &[PathBuf]) -> Result<(), String> {
    let commands: &[&str] = match target {
        0 => &["t3-code", "t3-code-nightly"],
        1 => &["chatgpt"],
        2 => &["claude-desktop"],
        _ => return Err("Unknown destination".into()),
    };
    for name in commands {
        if Command::new("gtk-launch")
            .arg(name)
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(());
        }
    }
    let url = match target {
        1 => "https://chatgpt.com/",
        2 => "https://claude.ai/new",
        _ => return Err("Install T3 Code to open it. Draft copied.".into()),
    };
    Command::new("xdg-open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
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
        let status = match &result {
            Ok(()) if !files.is_empty() => "Opened for review",
            Ok(()) if cfg!(target_os = "macos") => "Sent",
            Ok(()) => "Copied",
            Err(_) if cfg!(target_os = "macos") => "Unconfirmed",
            Err(_) => "Open failed",
        };
        (result, self.finish(status))
    }
}
