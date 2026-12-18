#![deny(unsafe_op_in_unsafe_fn)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use input_router::{Action, KeyCode, Modifier, Platform, binding};
use rune::{
    AppSpec, Cx, El, Key, KeyEvent, Mods, TextEdit, TextStyle, Tx, col, el, row, text, text_input,
    tok::{self, type_},
};

const SAMPLE: &str = "The cursor moves one letter at a time.\nJump to the start or end of this line.\nHold Shift to select a word.";
mod capture;
mod keyboard;
#[cfg(feature = "speech")]
mod media;
#[cfg(feature = "speech")]
mod model;
#[cfg(feature = "speech")]
mod speech;
mod ui;
#[cfg(windows)]
mod windows_keys;
#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Page {
    #[default]
    Capture,
    Keyboard,
    Practice,
}
struct State {
    page: Page,
    keys: keyboard::Keyboard,
    draft: TextEdit,
    message: String,
    destination: usize,
    folder: Option<std::path::PathBuf>,
    #[cfg(feature = "speech")]
    speech: speech::Speech,
    handle: Option<rune::AppHandle<Self>>,
    editor: TextEdit,
    practice: bool,
    last: Option<(char, bool)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            page: Page::Capture,
            keys: Default::default(),
            draft: TextEdit::new(""),
            message: String::new(),
            destination: 0,
            folder: None,
            #[cfg(feature = "speech")]
            speech: Default::default(),
            handle: None,
            editor: TextEdit::new(SAMPLE),
            practice: true,
            last: None,
        }
    }
}

// Rune owns the editor and handles Unicode boundaries, selection and undo.
// Only send events to this window. Never post synthetic keys to the OS.
fn practice(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.practice || ev.mods.cmd || ev.mods.alt || ev.mods.logo || ev.mods.ctrl {
        return false;
    }
    let Key::Text(t) = &ev.key else { return false };
    let mut chars = t.chars();
    let Some(c) = chars.next() else { return false };
    if chars.next().is_some() {
        return false;
    }
    let c = match c {
        ':' => ';',
        '"' => '\'',
        _ => c.to_ascii_lowercase(),
    };
    let Some(Action::Stroke {
        key,
        modifier,
        shift,
    }) = binding(Platform::default(), c, ev.mods.shift)
    else {
        return c.is_ascii_graphic() || c == ' ';
    };
    let key = match key {
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Delete => Key::Delete,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Enter => Key::Enter,
        KeyCode::Escape => Key::Escape,
    };
    let mods = Mods {
        shift,
        cmd: matches!(modifier, Some(Modifier::Command | Modifier::Ctrl)),
        logo: modifier == Some(Modifier::Command),
        ctrl: modifier == Some(Modifier::Ctrl),
        alt: modifier == Some(Modifier::Option),
    };
    tx.send_key(KeyEvent { key, mods });
    s.last = Some((c, shift));
    true
}

fn button(id: &'static str, label: &'static str, active: bool, action: fn(&mut State)) -> El {
    let t = tok::theme(true);
    el().key(id)
        .role("button")
        .label(label)
        .focusable(true)
        .h(30.)
        .px(12.)
        .center()
        .radius(7.)
        .fill(if active {
            tok::accent(4, true)
        } else {
            t.control_track
        })
        .hover_fill(if active {
            tok::accent(4, true).brightness(1.1)
        } else {
            t.control_off
        })
        .child(
            text(label)
                .font(type_::LABEL)
                .color(if active { t.bg } else { t.text }),
        )
        .on_press(action)
}

fn practice_view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let accent = tok::accent(4, true);
    let header = row()
        .items_center()
        .gap(4.)
        .child(
            text("Keyboard practice")
                .font(TextStyle::new(21., 650.))
                .color(t.text),
        )
        .child(el().grow(1.))
        .child(button("hyper", "Hyper", s.practice, |s| s.practice = true))
        .child(button("type", "Type", !s.practice, |s| s.practice = false))
        .child(button("reset", "Reset", false, |s| {
            s.editor = TextEdit::new(SAMPLE);
            s.last = None;
        }));
    let editor = col().w_full().grow(1.).on_key_preview(practice).child(
        text_input(&s.editor, TextStyle::new(16., 400.).lh(26.))
            .key("sample")
            .label("Practice text")
            .color(t.text)
            .padding(16.)
            .w_full()
            .grow(1.)
            .radius(10.)
            .fill(t.card)
            .border(1., t.control_off)
            .on_edit(|s: &mut State| &mut s.editor),
    );
    let last = match s.last {
        None => "Try I to jump to the start of a line.".to_owned(),
        Some((c, shift)) => {
            let label = if c == ' ' {
                "Space".into()
            } else {
                c.to_ascii_uppercase().to_string()
            };
            let chord = if shift { "Hyper + Shift" } else { "Hyper" };
            let output = |os| binding(os, c, shift).unwrap().label();
            format!(
                "{chord} + {label}     →     macOS   {}       /       Windows   {}",
                output(Platform::Mac),
                output(Platform::Windows)
            )
        }
    };
    let mut guide = col().gap(8.);
    for (keys, action) in [
        ("H   J   K   L", "Left, down, up, right"),
        ("I   O", "Start or end of line"),
        (";   '", "Previous or next word"),
        ("U   P", "Preview Page Up or Page Down"),
        (
            "N   M   ,   .",
            "Delete word or character, backward or forward",
        ),
        ("Space", "Insert a line break"),
    ] {
        guide = guide.child(
            row()
                .items_center()
                .child(
                    text(keys)
                        .font(type_::MONO_CAPTION.mono())
                        .w(128.)
                        .color(t.text),
                )
                .child(text(action).font(type_::BODY).color(t.text_secondary)),
        );
    }
    let hint = if s.practice {
        "Click in the text and use the keys below. Hyper is held for you. Hold Shift to select."
    } else {
        "Edit the sample freely. Choose Hyper to practise shortcuts again."
    };
    col()
        .w_full()
        .h_full()
        .padding(24.)
        .gap(15.)
        .fill(t.bg)
        .child(header)
        .child(text(hint).font(type_::BODY).color(t.text_secondary))
        .child(editor)
        .child(text(last).font(type_::TITLE).color(accent))
        .child(el().w_full().h(1.).fill(t.control_off))
        .child(guide)
        .child(
            text("Practice mode applies only to this editor.")
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
}

mod tray;

fn main() {
    #[cfg(windows)]
    if std::env::args().any(|s| s == "--keyboard") {
        windows_keys::run();
        return;
    }
    tray::run(AppSpec {
        scenes: &[
            ("keyboard", |s| s.page = Page::Keyboard),
            ("practice", |s| s.page = Page::Practice),
        ],
        min_size: Some((710., 600.)),
        ..AppSpec::new("Input Router", (750., 640.), State::default, ui::view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn practice_moves_selects_and_returns_to_typing() {
        let mut rt = Runtime::new(
            State::default(),
            practice_view,
            (710., 550.),
            Env {
                scale: 1.,
                system_dark: true,
            },
        );
        rt.frame(0.);
        let click = |rt: &mut Runtime<State>, id: &str| {
            let (x, y) = rt.find(id).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.02);
        };
        let press = |rt: &mut Runtime<State>, key: &str, shift| {
            rt.key(KeyEvent {
                key: Key::Text(key.into()),
                mods: Mods {
                    shift,
                    ..Mods::NONE
                },
            });
            rt.frame(0.02);
        };
        click(&mut rt, "sample");
        rt.state.editor.focus = 5;
        rt.state.editor.anchor = 5;
        press(&mut rt, "h", false);
        assert_eq!(rt.state.editor.focus, 4);
        press(&mut rt, "L", true);
        assert_eq!((rt.state.editor.anchor, rt.state.editor.focus), (4, 5));
        press(&mut rt, "m", false);
        assert_eq!(rt.state.editor.text.len(), SAMPLE.len() - 1);
        click(&mut rt, "type");
        click(&mut rt, "sample");
        press(&mut rt, "h", false);
        assert_eq!(rt.state.editor.text.len(), SAMPLE.len());
        click(&mut rt, "reset");
        assert_eq!(rt.state.editor.text, SAMPLE);
    }
}
