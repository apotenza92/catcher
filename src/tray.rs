//! The tray owns the process lifetime. Closing the editor frees its GPU resources.
use rune::{App, AppSpec, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

const ID: &str = "com.apotenza.InputRouter";

pub fn run(spec: AppSpec<super::State>) {
    if rune::is_headless() {
        rune::run(spec);
        return;
    }
    rune::set_app_id(ID);
    if !rune::single_instance(ID) {
        return;
    }

    let app = App::new(spec);
    let handle = app.handle();
    let initial = handle.clone();
    let app = app
        .init(move || {
            let state = super::State {
                handle: Some(initial),
                ..Default::default()
            };
            #[cfg(feature = "speech")]
            let state = {
                let mut state = state;
                state.prepare();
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
    let menu = TraySpec::new(ID, "Input Router", icon())
        .tooltip("Input Router")
        .menu_on_primary_click(cfg!(target_os = "macos"))
        .menu(vec![
            TrayItem::action("capture", "Quick Capture"),
            TrayItem::action("open", "Keyboard Settings"),
            TrayItem::action("pause", "Stop All Shortcuts"),
            TrayItem::Separator,
            TrayItem::action("quit", "Quit Input Router"),
        ]);

    let tray = Tray::new(menu, move |event| match event {
        TrayEvent::Activate { .. } => handle.update(|s, tx| s.show_capture(tx)),
        TrayEvent::Menu(id) if id == "capture" => handle.update(|s, tx| s.show_capture(tx)),
        TrayEvent::Menu(id) if id == "pause" => handle.update(|s, _| s.shutdown()),
        TrayEvent::Menu(id) if id == "open" => {
            handle.update(|s, _| {
                s.page = super::Page::Keyboard;
                s.keys.refresh()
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
                    if let Some(handle) = &state.handle {
                        handle.open();
                    }
                    true
                })
            };
            app.windowless().release_gpu_when_closed().run();
        }
        Err(error) => {
            // An invisible process with no way to reopen or quit is worse than a regular window.
            eprintln!("Input Router tray unavailable: {error}");
            app.run();
        }
    }
}

// A tiny keyboard with two rows of keycaps and a space bar. macOS supplies
// the tint. Windows gets a mint case with dark keys.
fn icon() -> TrayIcon {
    const SIZE: u32 = 44;
    let mac = cfg!(target_os = "macos");
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = (x as f32 - 21.5).abs();
            let dy = (y as f32 - 21.5).abs();
            let corner = (dx - 15.).max(0.).hypot((dy - 9.).max(0.));
            let alpha = ((5.5 - corner).clamp(0., 1.) * 255.) as u8;
            let key = ((13..17).contains(&y) || (20..24).contains(&y))
                && (6..38).contains(&x)
                && (x - 6) % 7 < 4
                || (27..31).contains(&y) && dx < 10.;
            let pixel = match (mac, key) {
                (true, true) => [0, 0, 0, 0],
                (true, false) => [0, 0, 0, alpha],
                (false, true) => [24, 40, 34, 255],
                (false, false) => [105, 230, 161, alpha],
            };
            pixels.extend_from_slice(&pixel);
        }
    }
    TrayIcon::rgba(SIZE, SIZE, pixels).template(mac)
}
