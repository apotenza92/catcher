//! Two transient surfaces. Only the composer may take keyboard focus.
use super::*;
use crate::picker::Host;
use rune::{
    App, AppHandle, Color, DisplayTarget, KeyPolicy, OverlayHandle, OverlayInput, OverlayOptions,
    OverlaySpec,
};

pub struct Panels {
    compose: OverlayHandle<Panel>,
    #[cfg_attr(not(feature = "speech"), allow(dead_code))]
    voice: OverlayHandle<Panel>,
}
impl Panels {
    pub fn appearance(&self, mode: rune::ColorScheme) {
        for panel in [&self.voice, &self.compose] {
            panel.update(move |p, tx| {
                p.appearance = mode;
                tx.set_color_scheme(mode);
            });
        }
    }
}
struct Panel {
    appearance: rune::ColorScheme,
    parent: AppHandle<State>,
    window: Option<OverlayHandle<Self>>,
    voice: bool,
    recording: bool,
    live: String,
    levels: [f32; 8],
    visible: bool,
    bounds: (f32, f32),
    position: position::Position,
    draft: TextEdit,
    #[cfg(feature = "speech")]
    autosave: history::Draft,
    target: usize,
    status: String,
}
const HUD_SIZE: (f32, f32) = (460., 110.);
pub fn install(app: &mut App<State>, mode: rune::ColorScheme) {
    let mut create = |voice: bool| {
        let spec = OverlaySpec::new(
            if voice { "Dictation" } else { "Quick Capture" },
            HUD_SIZE,
            view,
        )
        .on_availability(|p, available, _| {
            if available == rune::Availability::Unavailable && !p.voice {
                p.visible = false;
                #[cfg(feature = "speech")]
                let _ = p.autosave.save(&p.draft.text, p.target);
                p.parent.update(|s, _| {
                    #[cfg(feature = "speech")]
                    {
                        s.speech.composing = false;
                    }
                    s.capture_unavailable();
                });
            }
        })
        .options(OverlayOptions {
            display: DisplayTarget::UnderPointer,
            placement: Some(position::BOTTOM),
            prewarm: !voice,
            input: OverlayInput::All,
            keys: if voice {
                KeyPolicy::None
            } else {
                KeyPolicy::OnDemand
            },
            ..Default::default()
        });
        let spec = spec.fit_content_height();
        #[cfg(feature = "speech")]
        let (autosave, draft, target) =
            if voice || std::env::args().any(|arg| arg == "--preview-hud") {
                (history::Draft::default(), TextEdit::new(""), 0)
            } else {
                history::Draft::restore("hud.current")
            };
        #[cfg(not(feature = "speech"))]
        let (draft, target) = (TextEdit::new(""), 0);
        let state = Panel {
            appearance: mode,
            parent: app.handle(),
            window: None,
            voice,
            visible: false,
            recording: false,
            live: String::new(),
            levels: [0.; 8],
            bounds: HUD_SIZE,
            position: Default::default(),
            draft,
            #[cfg(feature = "speech")]
            autosave,
            target,
            status: String::new(),
        };
        let handle = app.overlay(spec, state);
        let copy = handle.clone();
        handle.update(move |p, _| p.window = Some(copy));
        handle
    };
    let panels = Panels {
        compose: create(false),
        voice: create(true),
    };
    let compose = panels.compose.clone();
    let handle = app.handle();
    handle.update(move |s, _| s.panels = Some(panels));
    std::thread::spawn(move || {
        app_icons::load();
        compose.update(|_, _| {});
        handle.update(|_, _| {});
    });
}
impl State {
    #[cfg(feature = "speech")]
    pub fn reopen_history(&mut self, value: String, destination: Option<usize>) {
        if self.speech.busy && self.speech.composing {
            self.library.message = "Finish dictating before opening a draft.".into();
            return;
        }
        let Some(h) = &self.panels else {
            self.library.message = "Quick Capture is unavailable.".into();
            return;
        };
        let target = destination.unwrap_or(self.destination);
        self.library.message.clear();
        h.compose.update_urgent(move |p, tx| {
            let Ok(copy) = p.autosave.fork(&p.draft.text, p.target, &value, target) else {
                p.parent.update(|s, _| {
                    s.library.message = "Could not save a copy. Your HUD draft is unchanged.".into()
                });
                return;
            };
            p.autosave = copy;
            p.draft = TextEdit::new("");
            p.draft.insert(&value);
            p.target = target;
            p.status.clear();
            p.open(tx);
        });
    }
    fn capture_unavailable(&mut self) {
        self.keys.notice = "Quick Capture is unavailable on this display.".into();
        self.page = Page::General;
        if let Some(handle) = &self.handle {
            handle.open();
        }
    }
    pub fn quick(&mut self, _: &mut Tx) {
        let Some(h) = &self.panels else {
            self.capture_unavailable();
            return;
        };
        let dest = self.destination;
        h.compose.update_urgent(move |p, tx| {
            if p.visible {
                p.close();
                return;
            }
            if p.draft.text.is_empty() {
                p.target = dest;
            }
            p.open(tx);
        });
    }
    #[cfg(feature = "speech")]
    pub fn hud_notice(&self, status: &'static str) {
        self.listening(status);
        if let Some(h) = &self.panels {
            let window = h.voice.clone();
            let session = std::sync::Arc::downgrade(&self.speech.cancel);
            std::thread::spawn(move || {
                let ms = if matches!(status, "Inserted" | "Copied") {
                    1200
                } else {
                    3000
                };
                std::thread::sleep(std::time::Duration::from_millis(ms));
                window.update(move |p, _| {
                    if session.upgrade().is_some() && !p.recording && p.status == status {
                        p.close()
                    }
                });
            });
        }
    }
    #[cfg(feature = "speech")]
    pub fn meter_tick(&self, level: f32) {
        if let Some(h) = &self.panels {
            h.voice.update(move |p, tx| {
                if p.recording {
                    p.levels.rotate_left(1);
                    p.levels[7] = level;
                    tx.settle();
                }
            });
        }
    }
    #[cfg(feature = "speech")]
    pub fn live_words(&self, words: String) {
        if let Some(h) = &self.panels {
            h.voice.update_urgent(move |p, tx| {
                if p.recording {
                    p.live = words;
                    tx.scroll_to_bottom_instant("live-scroll");
                    tx.settle();
                }
            });
        }
    }
    #[cfg(feature = "speech")]
    pub fn proofreading(&self, words: String) {
        self.revise_words(words, "Proofreading…");
    }
    #[cfg(feature = "speech")]
    pub fn final_words(&self, words: String) {
        self.revise_words(words, "Finishing…");
    }
    #[cfg(feature = "speech")]
    fn revise_words(&self, words: String, status: &'static str) {
        if let Some(h) = &self.panels {
            h.voice.update_urgent(move |p, tx| {
                if p.visible && !p.recording {
                    p.live = words;
                    p.status = status.into();
                    tx.settle();
                    tx.request_urgent_frame();
                }
            });
        }
    }
    #[cfg(feature = "speech")]
    pub fn listening(&self, status: &str) {
        let recording = self.speech.stop.is_some();
        if let Some(h) = &self.panels {
            let status = status.to_owned();
            h.voice.update_urgent(move |p, tx| {
                tx.settle();
                if recording && !p.recording {
                    p.live.clear();
                    p.levels.fill(0.);
                }
                p.recording = recording;
                p.status = status;
                if p.status.is_empty() {
                    p.close()
                } else if !p.visible {
                    p.open(tx)
                }
            });
        }
    }
    #[cfg(feature = "speech")]
    pub fn transcript(&mut self, value: String, copied: bool) {
        if let Some(h) = &self.panels {
            let target = self.destination;
            h.compose.update_urgent(move |p, tx| {
                if !p.visible && copied {
                    p.parent.update(move |s, tx| match (s.page, tx.focused()) {
                        (Page::History, Some("history-search")) => s.library.query.insert(&value),
                        _ => s.hud_notice("Copied"),
                    });
                    return;
                }
                if p.draft.text.is_empty() {
                    p.target = target;
                }
                p.draft.insert(&value);
                p.open(tx)
            });
        } else {
            self.hud_notice(if copied { "Copied" } else { "Copy failed" });
        }
    }
}
impl Host for Panel {
    const FIELD: &'static str = "entry";
    fn current(&self) -> usize {
        self.target
    }
    fn select(&mut self, i: usize) {
        self.target = i;
        self.status.clear();
    }
    fn draft(&mut self) -> &mut TextEdit {
        &mut self.draft
    }
}
impl Panel {
    fn text_limit(&self) -> f32 {
        // Vertical padding, row gap and footer.
        (self.position.max_height() - 20. - 6. - 28.).max(56.)
    }
    fn open(&mut self, tx: &mut Tx) {
        self.visible = true;
        let w = self.window.as_ref().unwrap();
        self.position.refresh();
        w.set_placement(Some(self.position.placement(self.bounds)));
        w.show();
        w.after_presented(|p, _, _| {
            if p.visible
                && let Some(w) = &p.window
            {
                p.position
                    .locate(|point| w.screen_to_local(point), p.bounds);
                w.set_placement(Some(p.position.placement(p.bounds)));
            }
        });
        if !self.voice {
            #[cfg(feature = "speech")]
            self.parent.update(|s, _| s.speech.composing = true);
            w.request_keys();
            tx.focus("entry", true);
        }
    }
    fn close(&mut self) {
        #[cfg(feature = "speech")]
        let _ = self.autosave.save(&self.draft.text, self.target);
        self.visible = false;
        self.recording = false;
        self.live.clear();
        self.status.clear();
        if let Some(w) = &self.window {
            if !self.voice {
                #[cfg(feature = "speech")]
                self.parent.update(|s, _| s.speech.composing = false);
                w.release_keys();
            }
            w.hide();
        }
    }
    fn reset_position(&mut self) {
        let (display, _) = self.position.reset();
        if let Some(w) = &self.window {
            w.set_display(display);
            w.set_placement(Some(self.position.placement(self.bounds)));
        }
    }
    fn send(&mut self, tx: &mut Tx) {
        if self.draft.text.trim().is_empty() {
            tx.focus("entry", true);
            return;
        }
        let target = self.target;
        let draft = self.draft.text.clone();
        let submission = capture::Submission::new(target, draft.clone());
        tx.copy_then(draft.clone(), move |p: &mut Panel, result, _| {
            if result.is_err() {
                p.status = if submission.finish("Copy failed") {
                    "Copy failed"
                } else {
                    "Copy and history save failed"
                }
                .into();
                return;
            }
            if p.draft.text == draft {
                #[cfg(feature = "speech")]
                if submission.recorded() {
                    p.autosave.submitted();
                }
                p.draft = TextEdit::new("");
                p.close();
            }
            p.parent.update(move |s, _| {
                s.destination = target;
            });

            let window = p.window.clone();
            let parent = p.parent.clone();
            std::thread::spawn(move || {
                let (result, saved) = submission.deliver();
                parent.update(move |s, _| {
                    #[cfg(feature = "speech")]
                    {
                        if s.page == Page::History {
                            s.library.refresh(s.handle.clone());
                        }
                        if !saved && s.speech.stop.is_none() {
                            s.hud_notice("History save failed");
                        }
                    }
                    #[cfg(not(feature = "speech"))]
                    let _ = (s, saved);
                });
                if result.is_err()
                    && let Some(w) = window
                {
                    w.update(move |p, _| {
                        // A late failure must not steal focus from the destination.
                        if !p.visible && p.draft.text.is_empty() {
                            p.draft = TextEdit::new(&draft);
                            p.status = "Check destination".into();
                        }
                        #[cfg(feature = "speech")]
                        p.parent.update(|s, _| {
                            if s.speech.stop.is_none() {
                                s.hud_notice("Check destination");
                            }
                        });
                    });
                }
            });
        });
    }
}
fn label(s: &str, c: Color) -> El {
    text(s.to_owned()).font(TextStyle::new(13., 550.)).color(c)
}
fn button(id: &str, title: &str, c: Color, f: fn(&mut Panel, &mut Tx)) -> El {
    el().key(id.to_owned())
        .label(title.to_owned())
        .role("button")
        .h(28.)
        .px(8.)
        .radius(8.)
        .center()
        .hover_fill(c.alpha(0.12))
        .child(label(title, c))
        .on_press(f)
}
fn grip(dim: Color) -> El {
    let dots = || {
        col()
            .gap(3.)
            .children((0..3).map(|_| el().size(3., 3.).radius(1.5).fill(dim)))
    };
    row()
        .key("grip")
        .label("Drag to move. Double-click to reset.")
        .on_drag(|p: &mut Panel, d, tx| {
            if d.phase == rune::Phase::Up && !p.voice {
                tx.focus("entry", true);
            }
            if let Some((display, _)) = p.position.drag(d, p.bounds)
                && let Some(w) = &p.window
            {
                tx.request_urgent_frame();
                w.set_display(display);
                w.set_placement(Some(p.position.placement(p.bounds)));
            }
        })
        .hit()
        .cursor(rune::Cursor::Grab)
        .center()
        .size(22., 22.)
        .gap(3.)
        .child(dots())
        .child(dots())
}
fn prompt_row(content: El, dim: Color) -> El {
    row()
        .key("prompt-row")
        .min_h(56.)
        .items_center()
        .gap(4.)
        .child(content)
        .child(grip(dim))
}

fn voice_panel(panel: El, p: &Panel, bg: Color, fg: Color, dim: Color) -> El {
    if !p.recording && p.live.is_empty() {
        return panel.child(
            row()
                .key("voice-notice")
                .min_h(30.)
                .items_center()
                .gap(6.)
                .child(label(&p.status, fg).grow(1.).min_w(0.).wrap())
                .child(grip(dim)),
        );
    }
    let live = col()
        .key("live-scroll")
        .min_w(0.)
        .grow(1.)
        .max_h(p.text_limit())
        .scroll(rune::ScrollSpec::stick_bottom())
        .child(
            text(if p.live.is_empty() {
                if p.status == "Listening" {
                    "Speak now…".into()
                } else {
                    p.status.clone()
                }
            } else {
                p.live.clone()
            })
            .key("live-words")
            .font(TextStyle::new(17., 450.).lh(23.))
            .color(fg)
            .w_full()
            .px(4.)
            .wrap(),
        );
    let mut badge = row()
        .key("voice-status")
        .items_center()
        .gap(3.)
        .px(10.)
        .h(28.)
        .radius(14.)
        .fill(fg.alpha(0.075));
    if p.recording {
        for level in p.levels {
            badge = badge.child(el().size(2., 3. + level * 16.).radius(1.).fill(fg));
        }
    }
    badge = badge.child(el().w(2.)).child(label(
        if p.live.is_empty() {
            "Listening"
        } else {
            &p.status
        },
        fg,
    ));
    let mut footer = row()
        .key("voice-footer")
        .items_center()
        .child(badge)
        .child(el().grow(1.));
    if p.recording {
        footer = footer.child(
            button("stop", "■  Stop", bg, |p, _| {
                p.parent.update(|_state, _| {
                    #[cfg(feature = "speech")]
                    if _state.speech.stop.is_some() {
                        _state.dictate_global();
                    }
                });
            })
            .label("Stop dictation")
            .fill(fg)
            .hover_fill(fg.mix(bg, 0.12)),
        );
    }
    panel.child(prompt_row(live, dim)).child(footer)
}

fn view(p: &Panel, cx: &mut Cx<Panel>) -> El {
    #[cfg(feature = "speech")]
    let save_error = p.autosave.save(&p.draft.text, p.target).is_err();
    #[cfg(not(feature = "speech"))]
    let save_error = false;
    let dark = appearance::dark(p.appearance, cx.system_dark());
    let ink = Color::srgb(0x191919);
    let (bg, fg, dim) = if dark {
        (ink, Color::srgb(0xf5f5f5), Color::srgb(0xb5b5b5))
    } else {
        (Color::WHITE, ink, Color::srgb(0x696969))
    };
    let panel = col()
        .w_full()
        .radius(20.)
        .fill(bg)
        .border(1., fg.alpha(0.18))
        .padding(10.)
        .key(if p.voice {
            "voice-panel"
        } else {
            "compose-panel"
        })
        .on_layout(|p: &mut Panel, [_, _, w, h]| {
            if p.bounds != (w, h) {
                p.bounds = (w, h);
                if p.visible
                    && let Some(window) = &p.window
                {
                    window.set_placement(Some(p.position.placement(p.bounds)));
                }
            }
        })
        .gap(6.);
    if p.voice {
        return voice_panel(panel, p, bg, fg, dim);
    }
    let editor = text_input(&p.draft, TextStyle::new(17., 450.).lh(23.))
        .key("entry")
        .label("Prompt")
        .placeholder("Type a prompt…", dim)
        .color(fg)
        .padding(4.)
        .w_full()
        .on_edit(|p: &mut Panel| &mut p.draft);
    #[cfg(feature = "speech")]
    let editor = editor.on_input_change(|p: &mut Panel, _| {
        // Checkpoint during the edit, even when no subsequent frame is drawn.
        // The view retries failed writes and displays a warning.
        let _ = p.autosave.save(&p.draft.text, p.target);
    });
    let viewport = col()
        .key("prompt-scroll")
        .min_w(0.)
        .grow(1.)
        .min_h(31.)
        .max_h(p.text_limit())
        .scroll(rune::ScrollSpec::default())
        .child(editor);
    let prompt = prompt_row(viewport, dim);
    let mut footer = row().items_center().gap(6.);
    if save_error || !p.status.is_empty() {
        footer = footer.child(label(
            if save_error {
                "Draft save failed"
            } else {
                &p.status
            },
            dim,
        ));
    }
    panel
        .on_key_preview(|p: &mut Panel, e, tx| {
            if p.route_key(e, tx) {
                return true;
            }
            if picker::shortcut(e) == Some('p') {
                p.reset_position();
                return true;
            }
            match e.key {
                Key::Escape => {
                    p.close();
                    true
                }

                Key::Enter if !e.mods.shift => {
                    p.send(tx);
                    true
                }
                _ => false,
            }
        })
        .child(prompt)
        .child(
            footer
                .child(picker::strip::<Panel>(p.target, fg))
                .child(el().grow(1.))
                .child(
                    button("send", &format!("{} ↵", capture::ACTION), bg, Panel::send)
                        .fill(fg)
                        .hover_fill(fg.mix(bg, 0.12)),
                ),
        )
}

/// Exercise both native surfaces without global bindings, model setup or a microphone.
#[cfg(debug_assertions)]
pub fn preview(spec: AppSpec<State>) {
    let mut app = App::new(spec);
    install(&mut app, appearance::load());
    let handle = app.handle();
    std::thread::spawn(move || {
        use std::time::Duration;
        std::thread::sleep(Duration::from_millis(600));
        #[cfg(all(feature = "speech", target_os = "macos", target_arch = "aarch64"))]
        if std::env::args().any(|arg| arg == "--proofread-preview") {
            handle.update(|s, _| s.listening("Transcribing"));
            let input = "they is going to the shop tomorrow and she have a list of things we needs to buy before the weekend".to_owned();
            if let Ok(words) = speech::finish_text(
                input,
                &false.into(),
                |_, _| {},
                |words| {
                    handle.update(move |s, _| s.proofreading(words));
                },
            ) {
                handle.update(move |s, _| {
                    s.final_words(words);
                    s.hud_notice("Done");
                });
            }
            std::thread::sleep(Duration::from_secs(4));
            handle.quit();
            return;
        }
        if !std::env::args().any(|arg| arg == "--voice-first") {
            handle.update(|s, tx| s.quick(tx));
            std::thread::sleep(Duration::from_secs(45));
        }
        handle.update(|s, _| {
            if let Some(h) = &s.panels {
                h.compose.update(|p, _| p.close());
                h.voice.update(|p, tx| {
                    p.status = "Listening".into();
                    p.recording = true;
                    p.levels = [0.15, 0.48, 0.88, 0.58, 0.25, 0.72, 0.4, 0.12];
                    p.open(tx)
                });
            }
        });
        std::thread::sleep(Duration::from_millis(900));
        handle.update(|s,_| {
            if let Some(h)=&s.panels {
                h.voice.update(|p,tx| {
                    p.live="Can you check the latest changes and put together a short summary of what we still need to test before the next release? Please include the results from all three platforms and flag anything that needs another look.".into();
                    tx.settle();
                });
            }
        });
        std::thread::sleep(Duration::from_secs(7));
        handle.quit();
    });
    #[cfg(target_os = "macos")]
    let app = app.accessory();
    app.windowless().run();
}
#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn compact_panels_preserve_input_and_keep_settings_out() {
        let app = App::new(AppSpec::new("Test", (750., 640.), State::default, ui::view));
        for voice in [false, true] {
            let panel = Panel {
                appearance: Default::default(),
                parent: app.handle(),
                window: None,
                voice,
                visible: true,
                recording: voice,
                live: String::new(),
                levels: [0.; 8],
                bounds: HUD_SIZE,
                position: Default::default(),
                draft: TextEdit::new("draft"),
                #[cfg(feature = "speech")]
                autosave: Default::default(),
                target: 0,
                status: if voice { "Listening" } else { "" }.into(),
            };
            let size = (HUD_SIZE.0, 720.);
            let mut rt = Runtime::new(
                panel,
                view,
                size,
                Env {
                    scale: 1.,
                    system_dark: true,
                },
            );
            rt.frame(0.);
            assert!(rt.find("Keyboard").is_none());
            assert!(rt.find("pin").is_none());
            for id in ["grip", if voice { "stop" } else { "send" }] {
                let (x, y) = rt.find(id).unwrap();
                assert!(
                    x > 0. && x < size.0 && y > 0. && y < size.1,
                    "{id} at {x} {y}"
                );
            }
            if voice {
                assert!(rt.find("entry").is_none());
                rt.update(|p, tx| {
                    p.live = "Live transcript ".repeat(100);
                    tx.settle();
                });
                rt.frame(0.02);
                let stop = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("stop"))
                    .unwrap();
                assert!(stop.rect[0] + stop.rect[2] <= size.0);
                assert!(stop.rect[2] > 12.);
                let (x, y) = rt.find("grip").unwrap();
                assert!(x >= stop.rect[0] && y < stop.rect[1]);
                let viewport = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("live-scroll"))
                    .unwrap();
                assert_eq!(viewport.rect[3], rt.state.text_limit());
                rt.update(|p, _| {
                    p.recording = false;
                    p.status = "Transcribing".into();
                });
                rt.frame(0.02);
                assert!(rt.find("stop").is_none());
                assert!(rt.find("live-words").is_some());
                continue;
            }
            let (x, y) = rt.find("entry").unwrap();
            for (draft, height) in [
                ("", 31.),
                ("one\ntwo", 54.),
                ("a\nb\nc", 77.),
                ("a\nb\nc\nd\ne", 123.),
                (
                    "This is a long sentence that wraps naturally across multiple lines. "
                        .repeat(80)
                        .as_str(),
                    rt.state.text_limit(),
                ),
                ("draft", 31.),
            ] {
                rt.update(|p, tx| {
                    p.draft = TextEdit::new(draft);
                    tx.settle();
                });
                rt.frame(0.02);
                let entry = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("prompt-scroll"))
                    .unwrap();
                assert!(
                    (entry.rect[3] - height).abs() <= 0.5,
                    "expected {height}, got {:?}",
                    entry.rect
                );
                let (gx, gy) = rt.find("grip").unwrap();
                assert!(rt.find("close").is_none());
                let send = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("send"))
                    .unwrap()
                    .rect;
                assert!(gx > entry.rect[0] + entry.rect[2]);
                assert!(gx >= send[0] && gx <= send[0] + send[2] && gy < send[1]);
                assert!((entry.rect[1] + height / 2. - gy).abs() < 1.);
            }
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.02);
            let press = |rt: &mut Runtime<Panel>, key, mods| {
                rt.key(KeyEvent { key, mods });
                rt.frame(0.02);
            };
            let primary = Mods {
                cmd: true,
                ..Mods::NONE
            };
            assert_eq!(capture::APPS, ["T3 Code", "ChatGPT", "Claude"]);
            assert!(rt.find("project").is_none());
            press(&mut rt, Key::Command('1'), primary);
            for (i, name) in capture::APPS.iter().enumerate() {
                rt.update(|p, tx| {
                    p.draft = TextEdit::new("");
                    tx.focus("entry", true);
                });
                rt.frame(0.02);
                press(&mut rt, Key::Command(char::from(b'1' + i as u8)), primary);
                press(&mut rt, Key::Text("draft".into()), Mods::NONE);
                press(&mut rt, Key::Enter, Mods::NONE);
                assert_eq!(rt.state.target, i, "{name}");
                assert_eq!(rt.take_copy_request().as_deref(), Some("draft"), "{name}");
            }
            press(&mut rt, Key::Command('1'), primary);
            press(&mut rt, Key::Text("`".into()), Mods::NONE);
            assert_eq!(rt.state.target, 2);
            press(&mut rt, Key::Tab, Mods::NONE);
            assert_eq!(rt.state.target, 0);
            press(&mut rt, Key::Command('k'), primary);
            assert!(rt.find("app-search").is_none());
            assert!(rt.find("entry").is_some());
            assert!(rt.find("previous-app").is_none());
            assert!(rt.find("next-app").is_none());
            let elements = rt.elements();
            let rect = |key: &str| {
                elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let pill = rect("app-pill");
            let last = rect("Claude");
            assert!((pill[0] + pill[2] - last[0] - last[2] - 2.).abs() < 1.);
            assert!(pill[0] + pill[2] < rect("send")[0]);
            for name in capture::APPS {
                let (x, y) = rt.find(name).unwrap();
                assert!(y > rt.find("entry").unwrap().1 && x < rt.find("send").unwrap().0);
            }
            press(&mut rt, Key::Command('1'), primary);
            assert_eq!(rt.state.target, 0);
            press(
                &mut rt,
                Key::Tab,
                Mods {
                    shift: true,
                    ..Mods::NONE
                },
            );
            assert_eq!(rt.state.target, 2);
            press(&mut rt, Key::Tab, Mods::NONE);
            for key in [Key::Tab, Key::Escape] {
                rt.key(KeyEvent {
                    key,
                    mods: Mods::NONE,
                });
                rt.frame(0.02);
            }
            assert_eq!(rt.state.target, 1);
            assert_eq!(rt.state.draft.text, "draft");
            assert!(!rt.state.visible);
        }
    }
}
