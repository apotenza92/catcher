// The same system alert at both boundaries. Queue AppKit work on the UI thread.
pub(super) struct RecordingCue<'a>(&'a rune::AppHandle<crate::State>);

impl<'a> RecordingCue<'a> {
    pub(super) fn start(handle: &'a rune::AppHandle<crate::State>) -> Self {
        handle.update(|_, _| play());
        Self(handle)
    }
}

impl Drop for RecordingCue<'_> {
    fn drop(&mut self) {
        self.0.update(|_, _| play());
    }
}

#[cfg(target_os = "macos")]
fn play() {
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        fn NSBeep();
    }
    // SAFETY: Rune dispatches app updates on the main thread. NSBeep takes no arguments.
    unsafe { NSBeep() }
}

#[cfg(windows)]
fn play() {
    use windows_sys::Win32::{
        System::Diagnostics::Debug::MessageBeep, UI::WindowsAndMessaging::MB_OK,
    };
    // SAFETY: MB_OK requests the user's default beep and requires no pointers.
    unsafe {
        MessageBeep(MB_OK);
    }
}

#[cfg(target_os = "linux")]
fn play() {
    // Resolve the event through the user's sound theme, without blocking the UI.
    std::thread::spawn(|| {
        use std::process::{Command, Stdio};
        let _ = Command::new("canberra-gtk-play")
            .args(["--id", "bell-window-system"])
            .stderr(Stdio::null())
            .status();
    });
}
