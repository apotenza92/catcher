use super::*;

// Physical US positions, matching the scan codes the native helpers use.
const ROWS: [&str; 6] = [
    "Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12",
    "` 1 2 3 4 5 6 7 8 9 0 - = Backspace",
    "Tab Q W E R T Y U I O P [ ] \\",
    "Caps A S D F G H J K L ; ' Enter",
    "Shift Z X C V B N M , . / Shift",
    "Fn Ctrl Opt Cmd Space Cmd Opt ← ↑ ↓ →",
];
#[cfg(windows)]
const PC: &str = "Ctrl Win Alt Space Alt Win Ctrl ← ↑ ↓ →";
#[cfg(not(windows))]
const PC: &str = "Ctrl Super Alt Space Alt Super Ctrl ← ↑ ↓ →";

fn binding(key: &str) -> Option<&'static str> {
    Some(match key {
        "Caps" => "Hyper + H means hold Caps Lock and press H to move left.",
        "Shift" => "Add Shift to a movement shortcut to select text.",
        "H" => "Move left one character.",
        "J" => "Move down one line.",
        "K" => "Move up one line.",
        "L" => "Move right one character.",
        ";" => "Move back one word.",
        "'" => "Move forward one word.",
        "I" => "Go to the start of the line.",
        "O" => "Go to the end of the line.",
        "U" => "Move up one page.",
        "P" => "Move down one page.",
        "M" => "Delete the character before the cursor.",
        "N" => "Delete the word before the cursor.",
        "," | "Backspace" => "Delete the character after the cursor.",
        "." => "Delete the word after the cursor.",
        "Space" => "Insert a new line.",
        "Ctrl" => "Start or stop dictation.",
        "Win" | "Opt" | "Super" => "Open or hide Quick Capture.",
        "Esc" => "Toggle Caps Lock.",
        _ => return None,
    })
}

fn width(key: &str) -> f32 {
    match key {
        "Backspace" | "Enter" => 2.2,
        "Tab" | "Caps" => 1.65,
        "Shift" => 2.5,
        "Space" => 5.4,
        "Ctrl" | "Opt" | "Win" | "Super" | "Alt" | "Cmd" => 1.3,
        _ => 1.,
    }
}

pub(super) fn diagram(p: Paint, s: &State) -> El {
    let chosen = s.keys.hovered.or(s.keys.selected).unwrap_or("Caps");
    let global = matches!(chosen, "Ctrl" | "Opt" | "Win" | "Super");
    let mut board = col()
        .key("keymap")
        .w_full()
        .gap(4.)
        .padding(7.)
        .radius(12.)
        .fill(p.side)
        .border(1., p.hair);
    for (index, mut keys) in ROWS.into_iter().enumerate() {
        if index == 5 && !cfg!(target_os = "macos") {
            keys = PC;
        }
        let mut line = row().w_full().gap(4.);
        for (i, key) in keys.split_whitespace().enumerate() {
            let info = binding(key);
            let selected = key == chosen
                || (if global {
                    key == "Space"
                } else {
                    key == "Caps"
                });
            let ink = if selected {
                p.t.bg
            } else if info.is_some() {
                p.t.text
            } else {
                p.t.text_secondary
            };
            let fill = if selected {
                p.t.text
            } else if info.is_some() {
                p.t.text.alpha(0.16)
            } else {
                p.t.card
            };
            let mut cap = col()
                .w(0.)
                .grow(width(key))
                .h(if index == 0 { 22. } else { 29. })
                .radius(5.)
                .center()
                .fill(fill)
                .border(1., p.hair)
                .child(
                    text(key)
                        .font(TextStyle::new(
                            if key.len() > 2 { 10. } else { 12. },
                            if info.is_some() { 650. } else { 450. },
                        ))
                        .color(ink),
                );
            if let Some(action) = info {
                let id = if keys.split_whitespace().take(i).any(|k| k == key) {
                    format!("right-{key}")
                } else {
                    key.to_owned()
                };
                cap = cap
                    .key(format!("key-{id}"))
                    .role("button")
                    .focusable(true)
                    .label(format!("{key}. {action}"))
                    .hover_fill(if selected { fill } else { p.t.text.alpha(0.25) })
                    .on_hover_change(move |s: &mut State, inside, _| {
                        if inside {
                            s.keys.hovered = Some(key);
                        } else if s.keys.hovered == Some(key) {
                            s.keys.hovered = None;
                        }
                    })
                    .on_press(move |s: &mut State, _: &mut Tx| s.keys.selected = Some(key));
            }
            line = line.child(cap);
        }
        board = board.child(line);
    }
    let title = if chosen == "Caps" {
        "Caps Lock".to_owned()
    } else if global {
        format!("{chosen} + Space")
    } else {
        format!("Hyper + {chosen}")
    };
    let mut detail = row()
        .items_center()
        .gap(10.)
        .child(p.label(&title))
        .child(p.note(binding(chosen).unwrap()).wrap());
    if global {
        #[cfg(windows)]
        let enabled = s.keys.active()
            && if chosen == "Ctrl" {
                s.keys.voice
            } else {
                s.keys.quick
            };
        #[cfg(not(windows))]
        let enabled = if chosen == "Ctrl" {
            s.keys.dictation.is_some()
        } else {
            s.keys.capture.is_some()
        };
        detail = detail.child(p.note(if enabled { "On" } else { "Off in General" }));
    }
    let column = |items: &[(&str, &str, &str)]| {
        let mut list = col().grow(1.).w(0.).gap(2.);
        for &(key, name, meaning) in items {
            let active = key.split_whitespace().any(|part| part == chosen);
            list = list.child(
                row()
                    .items_center()
                    .h(17.)
                    .child(
                        text(name.to_owned())
                            .font(TextStyle::new(12., 600.))
                            .color(p.t.text)
                            .w(88.),
                    )
                    .child(
                        text(meaning.to_owned())
                            .font(TextStyle::new(12., if active { 650. } else { 450. }))
                            .color(if active { p.t.text } else { p.t.text_secondary }),
                    ),
            );
        }
        list
    };
    let legend = row()
        .w_full()
        .gap(14.)
        .child(column(&[
            ("H J K L", "H  J  K  L", "Left, down, up, right"),
            (";", ";  Semicolon", "Move back one word"),
            ("'", "'  Apostrophe", "Move forward one word"),
            ("I", "I", "Go to start of line"),
            ("O", "O", "Go to end of line"),
            ("U P", "U  /  P", "Page up / down"),
            ("Shift", "Shift", "Select while moving"),
        ]))
        .child(column(&[
            ("N", "N", "Delete previous word"),
            (".", ".  Period", "Delete next word"),
            ("M", "M", "Delete character left"),
            (", Backspace", ",  Backspace", "Delete character right"),
            ("Space", "Space", "Insert a new line"),
            ("Esc", "Esc", "Toggle Caps Lock"),
        ]));
    col()
        .gap(10.)
        .w_full()
        .child(board)
        .child(detail)
        .child(el().h(1.).w_full().fill(p.hair))
        .child(legend)
}
