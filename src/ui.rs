use super::*;
mod keymap;
#[cfg(feature = "speech")]
mod library;

impl State {
    pub fn shutdown(&mut self) {
        #[cfg(feature = "speech")]
        self.speech
            .cancel
            .store(true, std::sync::atomic::Ordering::Release);
        #[cfg(feature = "speech")]
        self.cancel_dictation();
        self.pause();
    }
    #[cfg(not(feature = "speech"))]
    pub fn dictate_global(&mut self) {
        self.keys.notice = "Build with speech enabled to dictate.".into();
    }
}

use rune::{Color, Icon, icon};

macro_rules! glyph {
    ($name:ident,$path:literal) => {
        static $name:Icon=Icon{name:stringify!($name),view:24.,body:concat!(r#"<path stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" fill="none" d=""#,$path,r#""/>"#)};
    };
}
#[cfg(feature = "speech")]
glyph!(CLOCK, "M12 3a9 9 0 1 0 .01 0 M12 7v5l3 2");
#[cfg(feature = "speech")]
glyph!(
    BOOK,
    "M3 4h6a3 3 0 0 1 3 3v14a3 3 0 0 0 -3 -3H3Z M21 4h-6a3 3 0 0 0 -3 3v14a3 3 0 0 1 3 -3h6Z"
);
glyph!(
    SLIDERS,
    "M3 6H6 M12 6H21 M3 18H12 M18 18H21 M6 6a3 3 0 1 0 6 0a3 3 0 1 0 -6 0 M12 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0"
);
glyph!(
    KEYS,
    "M4 5H20Q22 5 22 7V17Q22 19 20 19H4Q2 19 2 17V7Q2 5 4 5Z M6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M8 15h8"
);
glyph!(
    MIC,
    "M9 5a3 3 0 0 1 6 0V11a3 3 0 0 1 -6 0Z M5 10V11a7 7 0 0 0 14 0V10 M12 18V22M9 22H15"
);
#[derive(Clone, Copy)]
struct Paint {
    t: tok::Theme,
    selection: Color,
    hair: Color,
    side: Color,
}
impl Paint {
    fn new(dark: bool) -> Self {
        let mut t = tok::theme(dark);
        for color in [
            &mut t.bg,
            &mut t.card,
            &mut t.text,
            &mut t.text_secondary,
            &mut t.control_off,
            &mut t.control_track,
            &mut t.knob_shadow,
        ] {
            let gray = 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b;
            *color = Color {
                r: gray,
                g: gray,
                b: gray,
                a: color.a,
            };
        }
        Self {
            t,
            selection: if dark { t.control_off } else { Color::WHITE },
            hair: t.text.alpha(0.11),
            side: t.text.alpha(if dark { 0.055 } else { 0.04 }),
        }
    }
    fn note(self, value: impl Into<String>) -> El {
        text(value.into())
            .font(TextStyle::new(12., 400.).lh(17.))
            .color(self.t.text_secondary)
    }
    fn title(self, title: &str) -> El {
        text(title.to_owned())
            .font(TextStyle::new(22., 650.))
            .color(self.t.text)
    }
    fn label(self, label: &str) -> El {
        text(label.to_owned())
            .font(TextStyle::new(13., 500.))
            .color(self.t.text)
    }
    fn action(
        self,
        id: &str,
        label: &str,
        primary: bool,
        handler: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let bg = if primary {
            self.t.text
        } else {
            self.t.control_track
        };
        el().key(id.to_owned())
            .label(label.to_owned())
            .role("button")
            .focusable(true)
            .h(28.)
            .px(11.)
            .radius(7.)
            .center()
            .fill(bg)
            .hover_fill(if primary {
                bg.mix(self.t.bg, 0.12)
            } else {
                self.t.control_off
            })
            .child(
                self.label(label)
                    .color(if primary { self.t.bg } else { self.t.text }),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                #[cfg(feature = "speech")]
                if s.page == Page::History {
                    tx.settle();
                    tx.request_urgent_frame();
                }
                handler(s, tx);
            })
    }
    fn segment(self, id: &str, selected: bool, f: impl Fn(&mut State, &mut Tx) + 'static) -> El {
        el().key(id.to_owned())
            .role("button")
            .label(id.to_owned())
            .focusable(true)
            .h(26.)
            .px(11.)
            .radius(6.)
            .center()
            .fill(if selected {
                self.selection
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(if selected { self.selection } else { self.side })
            .child(self.label(id))
            .on_press(f)
    }
    fn group(self, items: Vec<El>) -> El {
        let mut g = col()
            .w_full()
            .fill(self.t.card)
            .border(1., self.hair)
            .radius(11.)
            .px(15.);
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                g = g.child(el().w_full().h(1.).fill(self.hair));
            }
            g = g.child(item);
        }
        g
    }
    fn setting(self, label: &str, detail: &str, control: El) -> El {
        let mut left = col().gap(3.).child(self.label(label));
        if !detail.is_empty() {
            left = left.child(self.note(detail));
        }
        row()
            .items_center()
            .w_full()
            .h(if detail.is_empty() { 48. } else { 62. })
            .child(left)
            .child(spacer())
            .child(control)
    }
    fn toggle(
        self,
        id: &str,
        label: &str,
        detail: &str,
        on: bool,
        f: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let knob = el()
            .size(34., 20.)
            .radius(10.)
            .fill(if on { self.t.text } else { self.t.control_off })
            .child(
                el().size(16., 16.)
                    .absolute(if on { 16. } else { 2. }, 2.)
                    .radius(8.)
                    .fill(if on { self.t.bg } else { Color::WHITE })
                    .shadow(1., 2., self.t.knob_shadow),
            );
        self.setting(label, detail, knob)
            .key(id.to_owned())
            .role("switch")
            .label(label.to_owned())
            .checked(on)
            .focusable(true)
            .on_press(f)
    }
    fn section(self, title: &str, items: Vec<El>) -> El {
        col()
            .gap(7.)
            .w_full()
            .child(
                text(title.to_owned())
                    .font(TextStyle::new(13., 620.))
                    .color(self.t.text),
            )
            .child(self.group(items))
    }
    fn page(self, name: &str) -> El {
        col()
            .w_full()
            .h_full()
            .padding(26.)
            .gap(19.)
            .child(self.title(name))
    }
}
fn spacer() -> El {
    el().grow(1.)
}
fn segments(p: Paint) -> El {
    row().gap(2.).radius(8.).padding(2.).fill(p.t.control_track)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = Paint::new(appearance::dark(s.appearance, cx.system_dark()));
    let mut side = col().w(181.).h_full().px(10.).py(18.).gap(3.).fill(p.side);
    for (page, title, symbol) in [
        (Page::General, "General", &SLIDERS),
        (Page::Keyboard, "Keyboard", &KEYS),
        (Page::Dictation, "Dictation", &MIC),
        #[cfg(feature = "speech")]
        (Page::History, "History", &CLOCK),
        #[cfg(feature = "speech")]
        (Page::Vocabulary, "Vocabulary", &BOOK),
    ] {
        let selected = page == s.page;
        let ink = if selected { p.t.bg } else { p.t.text };
        side = side.child(
            row()
                .key(title)
                .label(title)
                .role("button")
                .focusable(true)
                .items_center()
                .gap(10.)
                .px(11.)
                .w_full()
                .h(35.)
                .radius(8.)
                .fill(if selected {
                    p.t.text
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if selected { p.t.text } else { p.side })
                .child(icon(symbol, 17.).color(ink))
                .child(p.label(title).color(ink))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    tx.settle();
                    tx.request_urgent_frame();
                    s.keys.refresh();
                    s.page = page;
                    #[cfg(target_os = "macos")]
                    if page == Page::General {
                        s.refresh_startup();
                    }
                    #[cfg(feature = "speech")]
                    {
                        s.library.message.clear();
                        if page == Page::History {
                            s.library.selected = None;
                            s.library.offset = 0;
                            tx.focus("history-search", true);
                            s.library.refresh(s.handle.clone());
                        } else if page == Page::Vocabulary {
                            s.library.words = crate::speech::learning::entries();
                        }
                    }
                }),
        );
    }
    let pane = match s.page {
        Page::General => general(p, s),
        Page::Keyboard => keyboard_page(p, s),
        Page::Dictation => dictation(p, s),
        #[cfg(feature = "speech")]
        Page::Vocabulary => library::vocabulary(p, s),
        #[cfg(feature = "speech")]
        Page::History => library::history_page(p, s),
    };
    let root = row();
    #[cfg(feature = "speech")]
    let root = root.on_key_preview(|s: &mut State, e, _| {
        if e.key == Key::Escape && s.speech.stop.is_some() {
            s.cancel_dictation();
            return true;
        }
        false
    });
    root.w_full()
        .h_full()
        .fill(p.t.bg)
        .child(side)
        .child(el().w(1.).h_full().fill(p.hair))
        .child(col().grow(1.).h_full().child(pane))
}
fn general(p: Paint, s: &State) -> El {
    let mut modes = segments(p);
    for (name, mode) in appearance::OPTIONS {
        modes = modes.child(p.segment(name, s.appearance == mode, move |s, tx| {
            s.appearance = mode;
            tx.set_color_scheme(mode);
            if let Some(h) = &s.handle {
                h.set_color_scheme(mode);
            }
            if let Some(h) = &s.panels {
                h.appearance(mode);
            }
            if appearance::save(mode).is_err() {
                s.keys.notice = "Could not save appearance.".into();
            }
        }));
    }
    #[cfg(not(windows))]
    let shortcuts = vec![
        p.toggle(
            "quick",
            "Quick Capture",
            if cfg!(target_os = "linux") {
                "Super + Space"
            } else {
                "Option + Space"
            },
            s.keys.capture.is_some(),
            |s, _| {
                s.toggle_space(true);
                s.save_space(true, s.keys.capture.is_some());
            },
        ),
        p.toggle(
            "voice",
            "Dictation",
            "Control + Space",
            s.keys.dictation.is_some(),
            |s, _| {
                s.toggle_space(false);
                s.save_space(false, s.keys.dictation.is_some());
            },
        ),
    ];
    #[cfg(windows)]
    let shortcuts = vec![
        p.toggle(
            "quick",
            "Quick Capture",
            "Win + Space",
            s.keys.quick,
            |s, _| {
                if change(s, |k| k.quick = !k.quick) {
                    s.save_space(true, s.keys.quick);
                }
            },
        ),
        p.toggle(
            "voice",
            "Dictation",
            "Ctrl + Space",
            s.keys.voice,
            |s, _| {
                if change(s, |k| k.voice = !k.voice) {
                    s.save_space(false, s.keys.voice);
                }
            },
        ),
    ];
    let mut page = p
        .page("General")
        .child(p.group(vec![
            p.setting("Appearance", "", modes),
            #[cfg(target_os = "macos")]
            p.toggle(
                "login",
                "Launch at login",
                if s.login == 2 {
                    "Waiting for approval in Login Items"
                } else {
                    ""
                },
                s.login == 1,
                |s, _| s.toggle_login(),
            ),
            #[cfg(any(sparkle, portable_updates))]
            p.toggle(
                "updates",
                "Automatically install updates",
                #[cfg(sparkle)]
                "",
                #[cfg(portable_updates)]
                s.update_status,
                s.updates,
                |s, _| s.toggle_updates(),
            ),
        ]))
        .child(p.section("Global shortcuts", shortcuts))
        .child(p.group(vec![p.setting(
            "Current session",
            "Saved shortcuts resume on next launch.",
            p.action("pause", "Stop all shortcuts", false, |s, _| s.shutdown()),
        )]));
    if cfg!(windows) {
        page = page.child(
            p.note("Win + Space replaces language switching. Shortcuts pause in games.")
                .wrap(),
        );
    }
    if s.keys.notice != "Enabled for this session." {
        page = page.child(p.note(&s.keys.notice));
    }
    page
}
#[cfg(windows)]
fn change(s: &mut State, f: fn(&mut keyboard::Keyboard)) -> bool {
    s.keys.refresh();

    f(&mut s.keys);
    s.keys.notice.clear();
    if let Err(reason) = s.apply_shortcuts() {
        // These handlers toggle one flag, so toggling again restores the previous setup.
        f(&mut s.keys);
        s.keys.notice = match s.apply_shortcuts() {
            Ok(()) => format!("Kept previous settings. {reason}"),
            Err(e) => {
                s.pause();
                e
            }
        };
        return false;
    }
    true
}
fn keyboard_page(p: Paint, s: &State) -> El {
    #[cfg(target_os = "linux")]
    let rows = vec![p.setting(
        "Caps Lock as Hyper",
        "Managed by system-wide keyd. Hold for editing shortcuts. Tap for Escape.",
        el(),
    )];
    #[cfg(not(target_os = "linux"))]
    let rows = vec![p.toggle(
        "start",
        "Caps Lock as Hyper",
        if cfg!(target_os = "macos") {
            "Hold for Control + Option + Command. Tap for Escape."
        } else {
            "Hold for editing shortcuts in supported apps. Tap for Escape."
        },
        #[cfg(windows)]
        s.keys.hyper,
        #[cfg(target_os = "macos")]
        s.keys.active(),
        #[cfg(windows)]
        |s, _| {
            if change(s, |k| k.hyper = !k.hyper)
                && keyboard::hyper_preference()
                    .and_then(|path| keyboard::save_choice(&path, s.keys.hyper))
                    .is_err()
            {
                s.keys.notice = "Could not save Hyper preference.".into();
            }
        },
        #[cfg(target_os = "macos")]
        |s, _| {
            s.keys.refresh();
            s.keys.notice.clear();
            if s.keys.active() {
                s.keys.stop();
                #[cfg(target_os = "macos")]
                startup::remember(startup::HYPER, false);
            } else if let Err(e) = s.keys.start(s.handle.clone()) {
                s.keys.notice = e;
            } else {
                #[cfg(target_os = "macos")]
                startup::remember(startup::HYPER, true);
            }
        },
    )];
    let mut page = p.page("Keyboard").child(p.group(rows));
    if !s.keys.notice.is_empty() && s.keys.notice != "Enabled for this session." {
        page = page.child(p.note(&s.keys.notice));
    }
    page.child(keymap::diagram(p, s))
}
#[cfg(feature = "speech")]
fn dictation(p: Paint, s: &State) -> El {
    let mut model = vec![p.setting("Speech model", "", p.note(&s.speech.status))];
    if s.speech.model.is_none() && !s.speech.busy {
        model.push(p.setting(
            "Set up local dictation",
            "",
            p.action("retry", "Retry", false, |s, _| s.prepare()),
        ));
    }
    p.page("Dictation")
        .child(p.section("On this device", model))
        .child(p.note("Audio is processed locally. Press Control + Space again to finish."))
        .child(p.section(
            "Playback",
            vec![
                p.toggle(
                    "media",
                    "Pause media while recording",
                    crate::media::pause_hint(),
                    s.speech.pause_media,
                    |s, _| {
                        s.speech.pause_media = !s.speech.pause_media;
                        s.speech.save_playback();
                    },
                ),
                p.toggle(
                    "resume",
                    "Resume after recording",
                    "Only resume what Catcher paused.",
                    s.speech.resume_media,
                    |s, _| {
                        s.speech.resume_media = !s.speech.resume_media;
                        s.speech.save_playback();
                    },
                ),
            ],
        ))
}
#[cfg(not(feature = "speech"))]
fn dictation(p: Paint, _: &State) -> El {
    p.page("Dictation")
        .child(p.note("Local speech is unavailable in this build."))
}
#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};
    #[test]
    fn keyboard_diagram_selects_shortcuts_without_turning_them_on() {
        let mut rt = Runtime::new(
            State {
                page: Page::Keyboard,
                ..Default::default()
            },
            view,
            (710., 540.),
            Env::new(false, 1.),
        );
        rt.frame(0.);
        for key in ["H", "Shift", "Ctrl", "Space", "Esc"] {
            let (x, y) = rt.find(&format!("key-{key}")).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.02);
            assert_eq!(rt.state.keys.selected, Some(key));
            assert!(rt.state.keys.dictation.is_none());
        }
    }

    #[test]
    fn settings_fit_at_minimum_size_in_both_appearances() {
        for system_dark in [true, false] {
            for (page, controls) in [
                (
                    Page::General,
                    &[
                        "Auto",
                        "Light",
                        "Dark",
                        #[cfg(target_os = "macos")]
                        "login",
                        #[cfg(any(sparkle, portable_updates))]
                        "updates",
                        "quick",
                        "voice",
                        "pause",
                    ][..],
                ),
                #[cfg(not(target_os = "linux"))]
                (Page::Keyboard, &["start", "key-H", "key-Esc", "key-Space"]),
                #[cfg(target_os = "linux")]
                (Page::Keyboard, &["key-H", "key-Esc", "key-Space"]),
                #[cfg(feature = "speech")]
                (Page::Vocabulary, &["refresh-words"]),
                #[cfg(feature = "speech")]
                (Page::History, &["history-search"]),
                #[cfg(feature = "speech")]
                (Page::Dictation, &["Dictation", "media", "resume"]),
                #[cfg(not(feature = "speech"))]
                (Page::Dictation, &["Dictation"]),
            ] {
                let state = State {
                    page,
                    ..Default::default()
                };
                let mut rt = Runtime::new(
                    state,
                    view,
                    (710., 540.),
                    Env {
                        scale: 1.,
                        system_dark,
                    },
                );
                rt.frame(0.);
                for key in controls {
                    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
                    assert!(
                        x > 0. && x < 710. && y > 0. && y < 540.,
                        "{key} at {x}, {y}"
                    );
                }
            }
        }
    }
}
