//! macOS stores login registration and shortcut choices per bundle identifier.
use std::ffi::{CStr, c_char};
unsafe extern "C" {
    #[cfg(sparkle)]
    fn catcher_auto_updates() -> bool;
    #[cfg(sparkle)]
    fn catcher_set_auto_updates(enabled: bool);
    fn catcher_login_status() -> i32;
    fn catcher_login_set(enabled: bool) -> bool;
    fn catcher_shortcut(key: *const c_char) -> bool;
    fn catcher_remember(key: *const c_char, enabled: bool);
}

pub const HYPER: &CStr = c"HyperEnabled";
pub const QUICK: &CStr = c"QuickCaptureEnabled";
pub const VOICE: &CStr = c"DictationEnabled";

pub fn wanted(key: &CStr) -> bool {
    unsafe { catcher_shortcut(key.as_ptr()) }
}

pub fn remember(key: &CStr, enabled: bool) {
    unsafe { catcher_remember(key.as_ptr(), enabled) }
}

pub fn login_status() -> i32 {
    unsafe { catcher_login_status() }
}

impl crate::State {
    pub fn refresh_startup(&mut self) {
        self.login = login_status();
        #[cfg(sparkle)]
        {
            self.updates = unsafe { catcher_auto_updates() };
        }
    }

    #[cfg(sparkle)]
    pub fn toggle_updates(&mut self) {
        self.updates = !self.updates;
        unsafe { catcher_set_auto_updates(self.updates) };
    }

    pub fn toggle_login(&mut self) {
        let enabled = login_status() != 1;
        let ok = unsafe { catcher_login_set(enabled) };
        self.login = login_status();
        self.keys.notice = if self.login == 2 {
            "Allow this app in System Settings → General → Login Items.".into()
        } else if !ok || (self.login == 1) != enabled {
            "Could not change launch at login. Check Login Items in System Settings.".into()
        } else {
            String::new()
        };
    }
}
