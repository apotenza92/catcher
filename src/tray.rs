//! The tray owns the process lifetime. Closing the editor frees its GPU resources.
use rune::{App, AppSpec, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

const ID: &str = if cfg!(catcher_dev) {
    "com.apotenza.InputRouter.dev"
} else {
    "com.apotenza.InputRouter"
};
pub const NAME: &str = if cfg!(catcher_dev) {
    "Catcher Dev"
} else {
    "Catcher"
};

#[cfg(sparkle)]
unsafe extern "C" {
    fn catcher_update(manual: bool);
}

pub fn run(spec: AppSpec<super::State>) {
    if rune::is_headless() {
        rune::run(spec);
        return;
    }
    #[cfg(debug_assertions)]
    if std::env::args_os().any(|a| a == "--preview-hud") {
        super::hud::preview(spec);
        return;
    }
    rune::set_app_id(ID);
    if !rune::single_instance(ID) {
        return;
    }

    let mode = super::appearance::load();
    let app = App::new(spec)
        .chrome(rune::Chrome {
            full_size_content: false,
            ..Default::default()
        })
        .color_scheme(mode);
    // Escape is registered only for the lifetime of an active recording.
    #[cfg(all(feature = "speech", not(windows)))]
    let app = app.allow_unmodified_shortcuts();
    let handle = app.handle();
    let initial = handle.clone();
    let mut app = app
        .init(move || {
            #[cfg(sparkle)]
            unsafe {
                catcher_update(false)
            };
            let state = super::State {
                appearance: mode,
                handle: Some(initial),
                ..Default::default()
            };
            #[cfg(feature = "speech")]
            let state = {
                let mut state = state;
                state.speech.load_playback();
                state.prepare();
                state
            };
            #[cfg(target_os = "macos")]
            let state = {
                let mut state = state;
                state.refresh_startup();
                if (std::env::args_os().any(|arg| arg == "--start-hyper")
                    || crate::startup::wanted(crate::startup::HYPER))
                    && let Err(message) = state.keys.start(state.handle.clone())
                {
                    state.page = super::Page::Keyboard;
                    state.keys.notice = message;
                    if let Some(handle) = &state.handle {
                        handle.open();
                    }
                }
                state
            };
            state
        })
        .on_quit(|state, _| {
            state.shutdown();
            #[cfg(feature = "speech")]
            if let Some(thread) = state.speech.recording.take() {
                let _ = thread.join();
            }
        });
    super::hud::install(&mut app, mode);
    app.handle().update(|s, _| {
        let requested = |flag: &str, capture| {
            std::env::args_os().any(|arg| arg == flag) || crate::keyboard::wanted(capture)
        };
        #[cfg(windows)]
        {
            s.keys.quick = requested("--quick", true);
            s.keys.voice = requested("--voice", false);
            s.keys.hyper = std::env::args_os().any(|arg| arg == "--start-hyper")
                || crate::keyboard::hyper_preference()
                    .and_then(|p| p.try_exists())
                    .is_ok_and(|disabled| !disabled);
            if let Err(e) = s.apply_shortcuts() {
                s.pause();
                s.keys.notice = e;
            }
        }
        #[cfg(not(windows))]
        for (flag, capture) in [("--quick", true), ("--voice", false)] {
            if requested(flag, capture) {
                s.toggle_space(capture);
            }
        }
    });
    #[cfg(portable_updates)]
    {
        let timer = app.handle();
        std::thread::spawn(move || {
            loop {
                timer.update(|s, _| s.check_updates(false));
                std::thread::sleep(std::time::Duration::from_secs(6 * 3600));
            }
        });
    }
    let menu = TraySpec::new(ID, NAME, icon())
        .tooltip(NAME)
        .menu_on_primary_click(cfg!(target_os = "macos"))
        .menu(vec![
            TrayItem::action("capture", "Quick Capture"),
            TrayItem::action("voice", "Toggle Dictation"),
            TrayItem::action("open", "Settings…"),
            #[cfg(any(sparkle, portable_updates))]
            TrayItem::action("updates", "Check for Updates…"),
            TrayItem::action("pause", "Stop All Shortcuts"),
            TrayItem::Separator,
            TrayItem::action("quit", format!("Quit {NAME}")),
        ]);

    let tray = Tray::new(menu, move |event| match event {
        TrayEvent::Activate { .. } => handle.update(|s, tx| s.quick(tx)),
        TrayEvent::Menu(id) if id == "capture" => handle.update(|s, tx| s.quick(tx)),
        TrayEvent::Menu(id) if id == "voice" => handle.update(|s, _| s.dictate_global()),
        TrayEvent::Menu(id) if id == "pause" => handle.update(|s, _| s.shutdown()),
        TrayEvent::Menu(id) if id == "open" => {
            handle.update(|s, _| {
                s.page = super::Page::General;
                #[cfg(target_os = "macos")]
                {
                    s.refresh_startup();
                }
                s.keys.refresh()
            });
            handle.open();
        }
        #[cfg(sparkle)]
        TrayEvent::Menu(id) if id == "updates" => unsafe { catcher_update(true) },
        #[cfg(portable_updates)]
        TrayEvent::Menu(id) if id == "updates" => {
            handle.update(|s, _| {
                s.page = super::Page::General;
                s.check_updates(true);
            });
            handle.open();
        }
        TrayEvent::Menu(id) if id == "quit" => handle.quit(),
        _ => {}
    });

    match tray {
        Ok(_tray) => {
            #[cfg(target_os = "macos")]
            let app = {
                // Accessory apps have no default Finder reopen behaviour.
                app.accessory().on_reopen(|state, _, _| {
                    state.refresh_startup();
                    if let Some(handle) = &state.handle {
                        handle.open();
                    }
                    true
                })
            };
            #[cfg(not(target_os = "linux"))]
            let app = app.windowless();
            app.release_gpu_when_closed().run();
        }
        Err(error) => {
            // An invisible process with no way to reopen or quit is worse than a regular window.
            eprintln!("Catcher tray unavailable: {error}");
            app.run();
        }
    }
}

fn icon() -> TrayIcon {
    let png = |bytes: &[u8]| TrayIcon::from_png(bytes).expect("embedded butterfly net icon");
    #[cfg(target_os = "macos")]
    {
        png(include_bytes!("../assets/tray/template-44.png"))
            .with_representation(png(include_bytes!("../assets/tray/template-22.png")))
            .point_size(22., 22.)
            .template(true)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut icon = png(include_bytes!("../assets/tray/24.png"));
        for bytes in [
            include_bytes!("../assets/tray/16.png").as_slice(),
            include_bytes!("../assets/tray/20.png"),
            include_bytes!("../assets/tray/22.png"),
            include_bytes!("../assets/tray/32.png"),
            include_bytes!("../assets/tray/40.png"),
            include_bytes!("../assets/tray/48.png"),
            include_bytes!("../assets/tray/64.png"),
        ] {
            icon = icon.with_representation(png(bytes));
        }
        icon
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tray_has_native_scale_variants() {
        let icon = super::icon();
        let mut sizes: Vec<_> = icon
            .bitmaps()
            .map(|bitmap| {
                assert_eq!(bitmap.width, bitmap.height);
                let (pixels, trailing) = bitmap.rgba.as_chunks::<4>();
                assert!(trailing.is_empty());
                assert_eq!(pixels.len(), (bitmap.width * bitmap.height) as usize);
                assert!(pixels.iter().any(|pixel| pixel[3] != 0));
                bitmap.width
            })
            .collect();
        sizes.sort_unstable();
        assert_eq!(icon.template, cfg!(target_os = "macos"));
        #[cfg(target_os = "macos")]
        assert_eq!(sizes, [22, 44]);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(sizes, [16, 20, 22, 24, 32, 40, 48, 64]);
    }
}
