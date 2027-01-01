#![deny(unsafe_op_in_unsafe_fn)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use rune::{
    AppSpec, Cx, El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, el, row, text, text_input, tok,
};

#[cfg(test)]
use rune::Mods;
mod app_icons;
mod appearance;
mod attachments;
mod capture;
#[cfg(windows)]
mod capture_windows;
#[cfg(feature = "speech")]
mod history;
mod hud;
mod keyboard;
#[cfg(any(feature = "speech", all(test, windows)))]
mod media;
#[cfg(feature = "speech")]
mod model;
mod picker;
mod position;
#[cfg(feature = "speech")]
mod speech;
#[cfg(target_os = "macos")]
mod startup;
mod tray;
mod ui;
#[cfg(any(portable_updates, test))]
mod update;
#[cfg(windows)]
mod windows_keys;
#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Page {
    #[default]
    General,
    Dictation,
    #[cfg(feature = "speech")]
    History,
    #[cfg(feature = "speech")]
    Vocabulary,
    Keyboard,
}
struct State {
    #[cfg(target_os = "macos")]
    login: i32,
    #[cfg(any(sparkle, portable_updates))]
    updates: bool,
    #[cfg(portable_updates)]
    checking: bool,
    #[cfg(portable_updates)]
    update_status: &'static str,
    appearance: rune::ColorScheme,
    panels: Option<hud::Panels>,
    page: Page,
    keys: keyboard::Keyboard,
    destination: usize,
    #[cfg(feature = "speech")]
    speech: speech::Speech,
    #[cfg(feature = "speech")]
    library: history::Library,
    handle: Option<rune::AppHandle<Self>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            login: 0,
            #[cfg(sparkle)]
            updates: true,
            #[cfg(portable_updates)]
            updates: update::enabled(),
            #[cfg(portable_updates)]
            checking: false,
            #[cfg(portable_updates)]
            update_status: "",
            appearance: Default::default(),
            panels: None,
            page: Page::General,
            keys: Default::default(),
            destination: 0,
            #[cfg(feature = "speech")]
            speech: Default::default(),
            #[cfg(feature = "speech")]
            library: Default::default(),
            handle: None,
        }
    }
}

fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--list-destinations")
    {
        for i in app_icons::load() {
            println!("{} icon={}", capture::APPS[i], app_icons::get(i).is_some());
        }
        return;
    }
    #[cfg(portable_updates)]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--update-version")
    {
        print!("{}", env!("CARGO_PKG_VERSION"));
        return;
    }
    #[cfg(target_os = "linux")]
    if std::env::args().any(|s| s == "--keyboard") {
        return;
    }
    #[cfg(windows)]
    if std::env::args().any(|s| s == "--keyboard") {
        windows_keys::run();
        return;
    }
    #[cfg(windows)]
    if std::env::args().any(|s| s == "--capture") {
        std::process::exit(capture::handoff());
    }
    #[cfg(windows)]
    rune::set_app_icon_resource(101);
    #[cfg(target_os = "linux")]
    if let Err(error) = rune::set_app_icon(include_bytes!("../assets/hicolor/256.png").as_slice()) {
        eprintln!("Could not set the window icon: {error}");
    }
    tray::run(AppSpec {
        scenes: &[
            ("dictation", |s| s.page = Page::Dictation),
            #[cfg(feature = "speech")]
            ("history", |s| {
                s.page = Page::History;
                s.library.refresh(s.handle.clone());
            }),
            #[cfg(feature = "speech")]
            ("vocabulary", |s| {
                s.page = Page::Vocabulary;
                s.library.words = speech::learning::entries();
            }),
            ("keyboard", |s| s.page = Page::Keyboard),
        ],
        min_size: Some((710., 540.)),
        ..AppSpec::new(tray::NAME, (790., 580.), State::default, ui::view)
    });
}
