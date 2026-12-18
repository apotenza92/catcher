use crate::{Page, State};
use rune::{FileDialogOptions, Tx};
use std::{path::PathBuf, process::Command};

pub const APPS: [&str; 5] = ["T3 Code", "Codex", "ChatGPT", "Claude", "Clipboard"];

fn launch(target: usize, folder: Option<PathBuf>) -> Result<(), String> {
    if target == 4 {
        return Ok(());
    }
    let mut cmd = if let (0, Some(folder)) = (target, folder) {
        if !folder.is_dir() || !folder.is_absolute() {
            return Err("Choose an existing project folder.".into());
        }
        let bin = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(".local/bin/t3"))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| "t3".into());
        let mut c = Command::new(bin);
        c.arg("app").arg(folder);
        c
    } else {
        #[cfg(target_os = "macos")]
        {
            let mut c = Command::new("/usr/bin/open");
            match target {
                0 => c.args(["-b", "com.t3tools.t3code"]),
                1 => c.arg("codex://new"),
                2 => c.args(["-a", "ChatGPT"]),
                _ => c.args(["-b", "com.anthropic.claudefordesktop"]),
            };
            c
        }
        #[cfg(windows)]
        {
            let mut c = Command::new("powershell.exe");
            let name = APPS[target];
            c.args(["-NoProfile","-NonInteractive","-Command"]).arg(format!("$a = Get-StartApps | Where-Object {{ $_.Name -eq '{name}' -or $_.Name -eq '{name} (Nightly)' }} | Select-Object -First 1; if (!$a) {{ exit 1 }}; Start-Process explorer.exe ('shell:AppsFolder\\' + $a.AppID)"));
            c
        }
    };
    #[cfg(windows)]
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

impl State {
    pub fn show_capture(&mut self, tx: &mut Tx) {
        self.page = Page::Capture;
        if let Some(handle) = &self.handle {
            handle.open();
        }
        tx.focus("draft", true);
    }
    pub fn project(&mut self, tx: &mut Tx) {
        tx.open_folder(
            FileDialogOptions {
                title: "Choose a T3 project folder".into(),
                ..Default::default()
            },
            |s: &mut State, result, tx| {
                match result {
                    Ok(Some(p)) => {
                        s.folder = Some(p);
                        s.destination = 0;
                        s.message.clear();
                    }
                    Err(_) => s.message = "Could not open folder picker.".into(),
                    _ => {}
                }
                tx.focus("draft", true);
            },
        );
    }
    pub fn handoff(&mut self, tx: &mut Tx) {
        if self.draft.text.trim().is_empty() {
            self.message = "Type or dictate a prompt first.".into();
            return;
        }
        let destination = self.destination;
        let folder = self.folder.clone();
        tx.copy_then(self.draft.text.clone(), move |s: &mut State, result, _| {
            if result.is_err() {
                s.message = "Copy failed. Your draft is still here.".into();
                return;
            }
            s.message = "Copied to clipboard.".into();
            if destination == 4 {
                return;
            }
            if let Some(h) = s.handle.clone() {
                std::thread::spawn(move || {
                    let result = launch(destination, folder);
                    h.update(move |s, _| {
                        s.message = match result {
                            Ok(()) => {
                                format!("Copied. Paste into {} when ready.", APPS[destination])
                            }
                            Err(e) => e,
                        }
                    });
                });
            }
        });
    }
}
