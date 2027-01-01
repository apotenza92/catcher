//! Session-scoped keyboard worker. Closing stdin removes hooks on normal exit
//! and if the UI dies. Only status messages cross the process boundary.
use crate::State;
use std::process::Child;
#[cfg(not(target_os = "linux"))]
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
};

#[derive(Default)]
pub struct Keyboard {
    pub selected: Option<&'static str>,
    pub hovered: Option<&'static str>,
    worker: Option<Child>,
    #[cfg(windows)]
    pub hyper: bool,
    #[cfg(windows)]
    pub quick: bool,
    #[cfg(windows)]
    pub voice: bool,
    pub capture: Option<rune::ShortcutId>,
    pub dictation: Option<rune::ShortcutId>,
    pub notice: String,
}
impl Keyboard {
    #[cfg(all(windows, feature = "speech"))]
    pub fn cancel_on_escape(&mut self, enabled: bool) {
        use std::io::Write;
        if let Some(input) = self.worker.as_mut().and_then(|child| child.stdin.as_mut()) {
            let _ = writeln!(input, "{}", if enabled { "recording" } else { "idle" });
        }
    }
    #[cfg(not(target_os = "linux"))]
    pub fn active(&self) -> bool {
        self.worker.is_some()
    }
    pub fn stop(&mut self) {
        if let Some(mut child) = self.worker.take() {
            drop(child.stdin.take());
            let _ = child.wait();
        }
    }
    #[cfg(not(target_os = "linux"))]
    pub fn start(&mut self, _handle: Option<rune::AppHandle<State>>) -> Result<(), String> {
        self.stop();
        let exe = executable()?;
        let mut cmd = Command::new(exe);
        cmd.arg("--keyboard")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        #[cfg(windows)]
        {
            if self.hyper {
                cmd.arg("--hyper");
            }
            if self.quick {
                cmd.arg("--quick");
            }
            if self.voice {
                cmd.arg("--voice");
            }
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let mut line = String::new();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let _ = reader.read_line(&mut line);
        if line.trim() != "ready" {
            drop(child.stdin.take());
            let _ = child.wait();
            return Err(if line.trim().is_empty() {
                "Keyboard worker failed to start.".into()
            } else {
                line.trim().into()
            });
        }
        #[cfg(windows)]
        if let Some(h) = _handle {
            let id = child.id();
            std::thread::spawn(move || {
                for message in reader.lines().map_while(Result::ok) {
                    h.update(move |s, tx| {
                        if s.keys.worker.as_ref().map(Child::id) != Some(id) {
                            return;
                        }
                        match message.as_str() {
                            "capture" => {
                                crate::windows_keys::allow_foreground();
                                s.quick(tx)
                            }
                            "voice" => s.dictate_global(),
                            #[cfg(feature = "speech")]
                            "cancel" => s.cancel_dictation(),
                            _ => {}
                        }
                    });
                }
            });
        }
        self.worker = Some(child);
        Ok(())
    }
    pub fn refresh(&mut self) {
        if self
            .worker
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))))
        {
            self.worker = None;
            #[cfg(windows)]
            {
                self.quick = false;
                self.voice = false;
                self.hyper = false;
            }
            self.notice = "Keyboard stopped. Check for another remapper before restarting.".into();
        }
    }
}
impl Drop for Keyboard {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(not(target_os = "macos"))]
fn preference(capture: bool) -> std::io::Result<std::path::PathBuf> {
    Ok(crate::appearance::path()?.with_file_name(if capture {
        "quick-disabled"
    } else {
        "voice-disabled"
    }))
}

#[cfg(windows)]
pub fn hyper_preference() -> std::io::Result<std::path::PathBuf> {
    Ok(crate::appearance::path()?.with_file_name("hyper-disabled"))
}

pub fn wanted(capture: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        use crate::startup::*;
        wanted(if capture { QUICK } else { VOICE })
    }
    #[cfg(not(target_os = "macos"))]
    preference(capture)
        .and_then(|p| p.try_exists())
        .is_ok_and(|disabled| !disabled)
}

impl State {
    pub fn save_space(&mut self, capture: bool, enabled: bool) {
        #[cfg(target_os = "macos")]
        {
            use crate::startup::*;
            remember(if capture { QUICK } else { VOICE }, enabled);
        }
        #[cfg(not(target_os = "macos"))]
        if preference(capture)
            .and_then(|path| save_choice(&path, enabled))
            .is_err()
        {
            self.keys.notice = "Could not save shortcut preference.".into();
        }
    }
    #[cfg(windows)]
    pub fn apply_shortcuts(&mut self) -> Result<(), String> {
        if self.keys.quick || self.keys.voice || self.keys.hyper {
            self.keys.start(self.handle.clone())?;
            #[cfg(feature = "speech")]
            self.keys.cancel_on_escape(self.speech.stop.is_some());
        } else {
            self.keys.stop();
        }
        Ok(())
    }

    pub fn pause(&mut self) {
        self.keys.stop();
        #[cfg(windows)]
        {
            self.keys.hyper = false;
            self.keys.quick = false;
            self.keys.voice = false;
        }
        if let Some(handle) = &self.handle {
            for id in [&mut self.keys.capture, &mut self.keys.dictation] {
                if let Some(key) = *id
                    && handle.unregister_shortcut(key).is_ok()
                {
                    *id = None;
                }
            }
        }
        self.keys.notice = if self.keys.capture.is_some() || self.keys.dictation.is_some() {
            "Could not unregister a shortcut. Quit Catcher to release it."
        } else {
            "Catcher shortcuts are off."
        }
        .into();
    }
    #[cfg(not(windows))]
    pub fn toggle_space(&mut self, capture: bool) {
        let Some(handle) = self.handle.as_ref() else {
            return;
        };
        let id = if capture {
            &mut self.keys.capture
        } else {
            &mut self.keys.dictation
        };
        if let Some(key) = *id {
            match handle.unregister_shortcut(key) {
                Ok(()) => {
                    *id = None;
                    self.keys.notice.clear();
                }
                Err(e) => self.keys.notice = e.to_string(),
            }
            return;
        }
        let chord = if !capture {
            "ctrl+space"
        } else if cfg!(target_os = "linux") {
            "super+space"
        } else {
            "alt+space"
        };
        match handle.register_shortcut(chord.parse().unwrap(), move |s, tx| {
            if capture {
                s.quick(tx);
            } else {
                s.dictate_global();
            }
        }) {
            Ok(key) => {
                *id = Some(key);
                self.keys.notice = "Enabled for this session.".into();
            }
            Err(_) => {
                self.keys.notice =
                    format!("Could not register {chord}. Release it in the other app first.")
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn executable() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    let exe = {
        let bundled = exe.with_file_name("catcher-keys");
        if exe.parent().is_some_and(|p| p.ends_with("Contents/MacOS")) {
            bundled
        } else {
            env!("IR_HELPER").into()
        }
    };
    Ok(exe)
}

#[cfg(any(test, not(target_os = "macos")))]
pub fn save_choice(path: &std::path::Path, enabled: bool) -> std::io::Result<()> {
    use std::fs;
    if enabled {
        match fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    } else {
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, b"disabled")
    }
}

#[test]
fn disabling_one_shortcut_leaves_the_other_enabled() {
    let base = std::env::temp_dir().join(format!("catcher-keys-{}", std::process::id()));
    let quick = base.join("quick-disabled");
    let voice = base.join("voice-disabled");
    assert!(!quick.exists() && !voice.exists());
    save_choice(&quick, false).unwrap();
    assert!(quick.exists() && !voice.exists());
    save_choice(&quick, true).unwrap();
    assert!(!quick.exists());
    std::fs::remove_dir(base).unwrap();
}
