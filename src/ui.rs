use super::*;

impl State {
    pub fn shutdown(&mut self) {
        #[cfg(feature = "speech")]
        self.speech
            .cancel
            .store(true, std::sync::atomic::Ordering::Release);
        #[cfg(feature = "speech")]
        if let Some(stop) = self.speech.stop.take() {
            let _ = stop.send(false);
        }
        self.pause();
    }
    #[cfg(not(feature = "speech"))]
    pub fn dictate_global(&mut self) {
        self.message = "Build with speech enabled to dictate.".into();
    }
}

fn control(id: &str, label: &str, active: bool, f: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    let t = tok::theme(true);
    let accent = tok::accent(4, true);
    el().key(id.to_owned())
        .label(label.to_owned())
        .role("button")
        .focusable(true)
        .h(32.)
        .center()
        .px(13.)
        .radius(7.)
        .fill(if active { accent } else { t.control_track })
        .hover_fill(if active {
            accent.brightness(1.12)
        } else {
            t.control_off
        })
        .child(
            text(label.to_owned())
                .font(type_::TITLE)
                .color(if active { t.bg } else { t.text }),
        )
        .on_press(f)
}
fn note(label: impl Into<String>) -> El {
    text(label.into())
        .font(type_::BODY)
        .color(tok::theme(true).text_secondary)
}
fn heading(label: &str) -> El {
    text(label.to_owned())
        .font(TextStyle::new(22., 650.))
        .color(tok::theme(true).text)
}
fn spacer() -> El {
    el().grow(1.)
}
fn line() -> El {
    el().h(1.).w_full().fill(tok::theme(true).control_off)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let mut nav = row().items_center().gap(6.).px(24.).h(62.);
    for (page, name) in [
        (Page::Capture, "Quick Capture"),
        (Page::Keyboard, "Keyboard"),
        (Page::Practice, "Practice"),
    ] {
        nav = nav.child(control(name, name, page == s.page, move |s, tx| {
            s.keys.refresh();
            s.page = page;
            if page == Page::Capture {
                tx.focus("draft", true);
            }
        }));
    }
    nav = nav.child(spacer()).child(note(if s.keys.active() {
        "Hyper on"
    } else {
        "Hyper off"
    }));
    let content = match s.page {
        Page::Capture => capture_view(s),
        Page::Keyboard => keyboard_view(s),
        Page::Practice => practice_view(s, cx),
    };
    col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(nav)
        .child(line())
        .child(col().grow(1.).w_full().child(content))
}

fn capture_view(s: &State) -> El {
    let t = tok::theme(true);
    let mut destinations = row().gap(6.).items_center();
    for (index, name) in capture::APPS.iter().enumerate() {
        destinations =
            destinations.child(control(name, name, s.destination == index, move |s, tx| {
                s.destination = index;
                s.message.clear();
                tx.focus("draft", true);
            }));
    }
    let mut project = row().items_center().gap(10.).h(34.);
    if s.destination == 0 {
        project = project.child(control("project", "Choose folder…", false, |s, tx| {
            s.project(tx)
        }));
        if let Some(path) = &s.folder {
            project = project
                .child(note(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .chars()
                        .take(42)
                        .collect::<String>(),
                ))
                .child(control("current", "Use current", false, |s, _| {
                    s.folder = None
                }));
        } else {
            project = project.child(note("Current T3 workspace"));
        }
    } else {
        project = project.child(note(if s.destination == 4 {
            "Copy the draft without opening an app."
        } else {
            "Open the app with the draft on your clipboard."
        }));
    }
    let editor = text_input(&s.draft, TextStyle::new(16., 400.).lh(25.))
        .key("draft")
        .label("Prompt")
        .placeholder("Type or dictate a prompt…", t.text_secondary)
        .color(t.text)
        .padding(16.)
        .w_full()
        .grow(1.)
        .radius(10.)
        .fill(t.card)
        .border(1., t.control_off)
        .on_edit(|s: &mut State| &mut s.draft);
    let mut actions = row().items_center().gap(8.);
    #[cfg(feature = "speech")]
    {
        let recording = s.speech.stop.is_some();
        actions = actions.child(control(
            "dictate",
            if recording {
                "Stop dictation"
            } else if s.speech.model.is_none() && !s.speech.busy {
                "Retry setup"
            } else {
                "Dictate"
            },
            recording,
            |s, tx| {
                tx.focus("draft", true);
                s.dictate()
            },
        ));
        if recording {
            actions = actions.child(control("cancel", "Cancel", false, |s, _| {
                if let Some(stop) = s.speech.stop.take() {
                    let _ = stop.send(false);
                }
            }));
        }
    }
    actions = actions
        .child(spacer())
        .child(control("clear", "Clear", false, |s, tx| {
            s.draft = TextEdit::new("");
            s.message.clear();
            tx.focus("draft", true);
        }))
        .child(control(
            "handoff",
            if s.destination == 4 {
                "Copy"
            } else {
                "Copy & open"
            },
            !s.draft.text.trim().is_empty(),
            |s, tx| s.handoff(tx),
        ));
    let page = col()
        .padding(24.)
        .gap(14.)
        .w_full()
        .h_full()
        .on_key_preview(|s: &mut State, e, tx| {
            if e.mods.cmd && e.key == Key::Enter {
                s.handoff(tx);
                true
            } else {
                false
            }
        })
        .child(heading("Draft"))
        .child(editor)
        .child(actions);
    #[cfg(feature = "speech")]
    let page = page.child(note(if s.speech.status.is_empty() {
        "Local dictation"
    } else {
        &s.speech.status
    }));
    page.child(line())
        .child(text("Destination").font(type_::TITLE).color(t.text))
        .child(destinations)
        .child(project)
        .child(note(if !s.message.is_empty() {
            &s.message
        } else if cfg!(windows) {
            "Ctrl + Enter to copy. Nothing is submitted."
        } else {
            "⌘ Return to copy. Nothing is submitted."
        }))
}

fn keyboard_view(s: &State) -> El {
    let active = s.keys.active();
    let mut page=col().w_full().h_full().padding(24.).gap(13.)
        .child(row().items_center().child(heading("Keyboard shortcuts")).child(spacer())
            .child(control("pause","Stop all shortcuts",false,|s,_|s.shutdown())))
        .child(note("Session only. Stop the keyboard before changing its options."))
        .child(line())
        .child(row().items_center().child(note("Caps Lock   ·   Tap for Escape, hold for Hyper")).child(spacer())
            .child(control("start",if active{"Stop Hyper"}else{"Start Hyper"},active,|s,_|{
                s.keys.refresh();
                if s.keys.active(){s.keys.stop();s.keys.notice.clear();}
                else{s.keys.notice=s.keys.start(s.handle.clone()).err().unwrap_or_default();}
            })))
        .child(note("H J K L   Arrows      I O   Line edges      U P   Pages      ; '   Words      Shift   Select"))
        .child(note("N M , .   Delete      Space   Enter      V   Plain paste      Escape   Caps Lock"));
    let option = |id: &str, label: &str, value: bool, change: fn(&mut keyboard::Keyboard)| {
        row()
            .items_center()
            .child(note(label))
            .child(spacer())
            .child(control(
                id,
                if value { "On" } else { "Off" },
                value,
                move |s, _| {
                    if s.keys.active() {
                        s.keys.notice = "Stop Hyper to change this setting.".into();
                    } else {
                        change(&mut s.keys);
                        s.keys.notice.clear();
                    }
                },
            ))
    };
    page = page.child(option(
        "spaces",
        "Desktop shortcuts   ·   Hyper + 1–9, Tab and grave",
        s.keys.spaces,
        |k| k.spaces = !k.spaces,
    ));
    #[cfg(target_os = "macos")]
    {
        page = page
            .child(option(
                "apps",
                "App shortcuts   ·   A S D, Q W E R T and Shift S",
                s.keys.apps,
                |k| k.apps = !k.apps,
            ))
            .child(option(
                "hide",
                "Hide the active app on a second press",
                !s.keys.raise_only,
                |k| k.raise_only = !k.raise_only,
            ))
            .child(note(
                "Hyper + Shift A invokes Arrange Windows when Simple Mac Fixes is running.",
            ))
            .child(line())
            .child(
                row()
                    .gap(8.)
                    .child(control(
                        "quick",
                        "⌥ Space   Quick Capture",
                        s.keys.capture.is_some(),
                        |s, _| s.toggle_space(true),
                    ))
                    .child(control(
                        "voice",
                        "⌃ Space   Dictation",
                        s.keys.dictation.is_some(),
                        |s, _| s.toggle_space(false),
                    )),
            );
    }
    #[cfg(windows)]
    {
        page = page
            .child(option(
                "quick",
                "Win + Space   Quick Capture",
                s.keys.quick,
                |k| k.quick = !k.quick,
            ))
            .child(option(
                "voice",
                "Ctrl + Space   Dictation",
                s.keys.voice,
                |k| k.voice = !k.voice,
            ));
        page = page.child(note(
            "Windows pauses routing outside supported work apps and during recognised games.",
        ));
    }
    #[cfg(feature = "speech")]
    {
        page = page.child(
            row()
                .items_center()
                .child(note("Pause playing media while dictating"))
                .child(spacer())
                .child(control(
                    "media",
                    if s.speech.pause_media { "On" } else { "Off" },
                    s.speech.pause_media,
                    |s, _| s.speech.pause_media = !s.speech.pause_media,
                )),
        );
    }
    page.child(note(s.keys.notice.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};
    #[test]
    fn destinations_and_tabs_preserve_the_draft() {
        let mut rt = Runtime::new(
            State::default(),
            view,
            (710., 600.),
            Env {
                system_dark: true,
                scale: 1.,
            },
        );
        rt.frame(0.);
        let click = |rt: &mut Runtime<State>, id: &str| {
            let (x, y) = rt.find(id).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.02);
        };
        click(&mut rt, "draft");
        rt.key(KeyEvent {
            key: Key::Text("A local draft".into()),
            mods: Mods::NONE,
        });
        rt.frame(0.02);
        click(&mut rt, "Claude");
        assert_eq!(rt.state.destination, 3);
        click(&mut rt, "Keyboard");
        assert!(!rt.state.keys.active());
        click(&mut rt, "Quick Capture");
        assert_eq!(rt.state.draft.text, "A local draft");
        click(&mut rt, "clear");
        assert!(rt.state.draft.text.is_empty());
    }
}
