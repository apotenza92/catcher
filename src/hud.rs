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
    files: Vec<std::path::PathBuf>,
    hovered_file: Option<usize>,
    previews: std::collections::HashMap<std::path::PathBuf, Option<attachments::Preview>>,
    #[cfg(feature = "speech")]
    autosave: history::Draft,
    target: usize,
    available: Option<Vec<usize>>,
    status: String,
}
const ATTACHMENT_HEIGHT: f32 = 72.;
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
            prewarm: !voice || cfg!(windows),
            input: if cfg!(target_os = "macos") && !voice {
                OverlayInput::Regions
            } else {
                OverlayInput::All
            },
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
            hovered_file: None,
            previews: Default::default(),
            files: if voice || std::env::args().any(|a| a == "--preview-hud") {
                vec![]
            } else {
                attachments::restore()
            },
            #[cfg(feature = "speech")]
            autosave,
            target,
            available: None,
            status: String::new(),
        };
        let handle = app.overlay(spec, state);
        let copy = handle.clone();
        handle.update(move |p, _| {
            p.window = Some(copy);
            p.load_previews(&p.files);
        });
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
        let installed = app_icons::load();
        compose.update(move |p, tx| {
            p.available = Some(installed);
            p.resolve_target();
            tx.request_urgent_frame();
        });
        handle.update(|_, _| {});
    });
}
impl State {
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
                let ms = if matches!(status, "Inserted" | "Pasted" | "Copied") {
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
                tx.request_urgent_frame();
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
    fn available(&self) -> &[usize] {
        self.available.as_deref().unwrap_or_default()
    }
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
#[cfg(target_os = "macos")]
fn register_drop(window: &OverlayHandle<Panel>) {
    use std::{
        ffi::{CStr, OsStr, c_char},
        os::unix::ffi::OsStrExt,
        path::PathBuf,
        sync::OnceLock,
    };
    static COMPOSER: OnceLock<OverlayHandle<Panel>> = OnceLock::new();
    extern "C" fn receive(paths: *const *const c_char, count: usize) {
        // Drop.m lends an array of count valid, terminated paths until we return.
        let files: Vec<_> = unsafe { std::slice::from_raw_parts(paths, count) }
            .iter()
            .map(|&path| {
                let bytes = unsafe { CStr::from_ptr(path) }.to_bytes();
                PathBuf::from(OsStr::from_bytes(bytes))
            })
            .collect();
        if let Some(w) = COMPOSER.get() {
            w.update(move |p, tx| {
                if p.visible {
                    p.attach(&files, tx);
                }
            });
        }
    }
    unsafe extern "C" {
        fn catcher_register_drop(number: i32, receive: extern "C" fn(*const *const c_char, usize));
    }
    if let Some(number) = window.window_number() {
        COMPOSER.get_or_init(|| window.clone());
        // The callback has static lifetime. The shim resolves the window on AppKit's main queue.
        unsafe { catcher_register_drop(number as i32, receive) };
    }
}

impl Panel {
    // Keep the Metal drawable at the same height when the first or last
    // attachment changes. Only the painted panel participates in hit testing.
    fn surface(&self) -> (rune::OverlayPlacement, f32, f32) {
        let visible = self.position.placement(self.bounds);
        if !cfg!(target_os = "macos") || self.voice || !self.files.is_empty() {
            return (visible, 0., 0.);
        }
        let reserve = ATTACHMENT_HEIGHT;
        let full = self
            .position
            .placement((self.bounds.0, self.bounds.1 + reserve));
        let above = match (visible, full) {
            (
                rune::OverlayPlacement::Rect { y, .. },
                rune::OverlayPlacement::Rect { y: outer, .. },
            ) => (y - outer).clamp(0., reserve),
            _ => reserve,
        };
        (full, above, reserve - above)
    }
    fn text_limit(&self) -> f32 {
        // Vertical padding, row gap and footer.
        let reserve = if !self.voice && (cfg!(target_os = "macos") || !self.files.is_empty()) {
            ATTACHMENT_HEIGHT
        } else {
            0.
        };
        (self.position.max_height() - 54. - reserve).max(56.)
    }
    fn resolve_target(&mut self) {
        if self.voice || self.available().contains(&self.target) {
            return;
        }
        // Never redirect a restored, unsent draft to another service.
        if let Some(&first) = self.available().first() {
            if self.draft.text.is_empty() && self.files.is_empty() {
                self.target = first;
            } else {
                self.status = "Choose an installed app".into();
            }
        }
    }
    fn open(&mut self, tx: &mut Tx) {
        self.resolve_target();
        self.visible = true;
        let w = self.window.as_ref().unwrap();
        self.position.refresh();
        w.set_placement(Some(self.surface().0));
        w.show();
        w.after_presented(|p, _, _| {
            if p.visible
                && let Some(w) = &p.window
            {
                #[cfg(target_os = "macos")]
                if !p.voice {
                    register_drop(w);
                }
                p.position
                    .locate(|point| w.screen_to_local(point), p.bounds);
                w.set_placement(Some(p.surface().0));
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
        self.hovered_file = None;
        self.recording = false;
        self.live.clear();
        self.status.clear();
        if let Some(w) = &self.window {
            if !self.voice {
                #[cfg(feature = "speech")]
                self.parent.update(|s, _| {
                    s.speech.composing = false;
                    if s.page == Page::History {
                        s.library.refresh(s.handle.clone());
                    }
                });
                w.release_keys();
            }
            w.hide();
        }
    }
    fn reset_position(&mut self) {
        let (display, _) = self.position.reset();
        if let Some(w) = &self.window {
            w.set_display(display);
            w.set_placement(Some(self.surface().0));
        }
    }
    fn load_previews(&self, paths: &[std::path::PathBuf]) {
        let Some(window) = self.window.clone() else {
            return;
        };
        if paths.is_empty() {
            return;
        }
        let paths = paths.to_vec();
        std::thread::spawn(move || {
            for path in paths {
                let preview = attachments::preview(&path);
                window.update(move |p, tx| {
                    if p.files.contains(&path) {
                        p.previews.insert(path, preview);
                        tx.instant();
                    }
                });
            }
        });
    }
    fn save_files(&mut self) {
        self.previews.retain(|path, _| self.files.contains(path));
        self.status.clear();
        if attachments::save(&self.files).is_err() {
            self.status = "Files not saved".into();
        }
    }
    fn attach(&mut self, files: &[std::path::PathBuf], tx: &mut Tx) {
        if files.iter().any(|f| !f.is_absolute() || !f.is_file()) {
            self.status = "Invalid file".into();
            return;
        }
        let start = self.files.len();
        for file in files {
            if !self.files.contains(file) {
                self.files.push(file.clone());
            }
        }
        if self.files.len() > start {
            self.load_previews(&self.files[start..]);
            tx.scroll_into_view(format!("attachment-{}", self.files.len() - 1));
        }
        self.save_files();
        tx.focus("entry", true);
        tx.settle();
    }
    fn paste(&mut self, content: &rune::ClipboardContent, tx: &mut Tx) -> bool {
        if !content.files().is_empty() {
            self.attach(content.files(), tx);
        } else if let Some(image) = content.image() {
            match attachments::image(image.png()) {
                Ok(file) => self.attach(&[file], tx),
                Err(_) => self.status = "Image save failed".into(),
            }
        } else {
            return false;
        }
        true
    }
    fn send(&mut self, tx: &mut Tx) {
        if !self.available().contains(&self.target) {
            if !self.available().is_empty() {
                self.status = "Choose an installed app".into();
            }
            return;
        }
        if self.files.iter().any(|f| !f.is_file()) {
            self.status = "Missing file".into();
            return;
        }
        if self.draft.text.trim().is_empty() && self.files.is_empty() {
            tx.focus("entry", true);
            return;
        }
        let target = self.target;
        let draft = self.draft.text.clone();
        let submission = capture::Submission::new(target, draft.clone());
        let files = self.files.clone();
        tx.copy_rich_then(
            attachments::clipboard(&draft, &files),
            move |p: &mut Panel, result, _| {
                if result.is_err() {
                    p.status = if submission.finish("Copy failed") {
                        "Copy failed"
                    } else {
                        "Copy and history save failed"
                    }
                    .into();
                    #[cfg(feature = "speech")]
                    p.parent.update(|s, _| {
                        if s.page == Page::History {
                            s.library.refresh(s.handle.clone());
                        }
                    });
                    return;
                }
                if p.draft.text == draft && p.files == files {
                    if files.is_empty() {
                        #[cfg(feature = "speech")]
                        if submission.recorded() {
                            p.autosave.submitted();
                        }
                        p.draft = TextEdit::new("");
                    }
                    p.close();
                }
                p.parent.update(move |s, _| {
                    s.destination = target;
                });

                let window = p.window.clone();
                let parent = p.parent.clone();
                std::thread::spawn(move || {
                    let (result, saved) = submission.deliver(&files);
                    parent.update(move |s, _| {
                        #[cfg(feature = "speech")]
                        {
                            if s.page == Page::History {
                                s.library.refresh(s.handle.clone());
                            }
                            if s.speech.stop.is_none() {
                                if let Err(notice) = result {
                                    s.hud_notice(notice);
                                } else if !saved {
                                    s.hud_notice("History save failed");
                                }
                            }
                        }
                        #[cfg(not(feature = "speech"))]
                        let _ = (s, saved, result);
                    });
                    if result.is_ok()
                        && !files.is_empty()
                        && let Some(w) = &window
                    {
                        w.update(move |p, _| {
                            if !p.visible && p.draft.text == draft && p.files == files {
                                #[cfg(feature = "speech")]
                                if saved {
                                    p.autosave.submitted();
                                }
                                p.draft = TextEdit::new("");
                                p.files.clear();
                                p.save_files();
                            }
                        });
                    } else if result.is_err()
                        && let Some(w) = window
                    {
                        w.update(move |p, _| {
                            p.restore_unconfirmed(target, &draft);
                        });
                    }
                });
            },
        );
    }

    fn restore_unconfirmed(&mut self, target: usize, draft: &str) {
        // Keep the result in History. Never take focus or replace a newer draft.
        if !self.visible && self.draft.text.is_empty() && self.files.is_empty() {
            self.target = target;
            self.draft = TextEdit::new(draft);
        }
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
            if let Some((display, _)) = p.position.drag(d, p.bounds, p.surface().1)
                && let Some(w) = &p.window
            {
                tx.request_urgent_frame();
                w.set_display(display);
                w.set_placement(Some(p.surface().0));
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
                    window.set_placement(Some(p.surface().0));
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
        .on_edit(|p: &mut Panel| &mut p.draft)
        .on_input_paste(Panel::paste);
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
    let mut panel = panel;
    if save_error || !p.status.is_empty() {
        let error = if save_error {
            "Draft save failed"
        } else {
            &p.status
        };
        panel = panel.child(label(error, dim).key("capture-error"));
    }
    let action = capture::ACTION;
    if !p.files.is_empty() {
        let mut strip = row()
            .key("attachments")
            .h(ATTACHMENT_HEIGHT - 6.)
            .items_center()
            .gap(5.)
            .scroll_x()
            .scroll_x_wheel(true);
        for (i, path) in p.files.iter().enumerate() {
            let name = attachments::name(path);
            let (preview, width, left, top) = if let Some(Some(image)) = p.previews.get(path) {
                let side = attachments::SIDE as f32;
                // Anchor to the painted image, excluding any letterboxing.
                let right = (side + image.width) / 2.;
                let top = (64. - image.height) / 2.;
                (
                    rune::canvas(image.shape.clone()).size(side, side),
                    side,
                    right - 13.,
                    (top - 6.).max(0.),
                )
            } else if !p.previews.contains_key(path) && attachments::is_image(path) {
                // Keep the thumbnail slot stable while the background decoder runs.
                let side = attachments::SIDE as f32;
                (el().size(side, side), side, side - 13., 0.)
            } else {
                let width = (name.chars().count() as f32 * 8. + 8.).clamp(60., 280.);
                (label(&name, fg), width, width - 12., 5.)
            };
            let (circle, mark) = if p.hovered_file != Some(i) {
                (Color::TRANSPARENT, Color::TRANSPARENT)
            } else if dark {
                (Color::BLACK, Color::WHITE)
            } else {
                (Color::WHITE, Color::BLACK)
            };
            let card = row()
                .key(format!("attachment-{i}"))
                .label(name.clone())
                .size(width + 8., 64.)
                .on_hover_change(move |p: &mut Panel, inside, tx| {
                    tx.instant();
                    tx.request_urgent_frame();
                    if inside {
                        p.hovered_file = Some(i);
                    } else if p.hovered_file == Some(i) {
                        p.hovered_file = None;
                    }
                })
                .child(el().size(width, 64.).center().child(preview))
                .child(
                    el().key(format!("remove-{i}"))
                        .role("button")
                        .label(format!("Remove {name}"))
                        .absolute(left, top)
                        .size(20., 20.)
                        .radius(10.)
                        .fill(circle)
                        .border(
                            1.,
                            if p.hovered_file == Some(i) {
                                fg.alpha(0.16)
                            } else {
                                Color::TRANSPARENT
                            },
                        )
                        .center()
                        .child(text("×").font(TextStyle::new(17., 600.)).color(mark))
                        .on_press(move |p: &mut Panel, tx: &mut Tx| {
                            if i < p.files.len() {
                                tx.settle();
                                tx.request_urgent_frame();
                                p.files.remove(i);
                                p.hovered_file = None;
                                p.save_files();
                            }
                            tx.focus("entry", true);
                        }),
                );
            strip = strip.child(card);
        }
        panel = panel.child(strip);
    }
    let mut actions = row()
        .items_center()
        .gap(6.)
        .child(if p.available.is_some() {
            picker::strip(p, fg)
        } else {
            label("Finding apps…", dim)
        });
    if p.available().contains(&p.target) {
        actions = actions.child(el().grow(1.)).child(
            button("send", &format!("{action} ↵"), bg, Panel::send)
                .fill(fg)
                .hover_fill(fg.mix(bg, 0.12)),
        );
    }
    let panel = panel
        .child(prompt_row(viewport, dim))
        .on_drop_files(Panel::attach)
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
        .child(actions);
    if cfg!(target_os = "macos") {
        let (_, above, below) = p.surface();
        col()
            .key("compose-surface")
            .w_full()
            .child(el().h(above))
            .child(panel.hit())
            .child(el().h(below))
    } else {
        panel
    }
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

    fn test_panel(app: &App<State>, voice: bool) -> Panel {
        Panel {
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
            files: vec![],
            hovered_file: None,
            previews: Default::default(),
            #[cfg(feature = "speech")]
            autosave: Default::default(),
            target: 0,
            available: Some(vec![0, 1, 2, 3]),
            status: if voice { "Listening" } else { "" }.into(),
        }
    }

    #[test]
    fn missing_app_preserves_draft_and_requires_explicit_selection() {
        let app = App::new(AppSpec::new("Test", (750., 640.), State::default, ui::view));
        let mut p = test_panel(&app, false);
        p.available = Some(vec![1, 3]);
        p.resolve_target();
        assert_eq!(p.target, 0);
        assert_eq!(p.draft.text, "draft");
        assert_eq!(p.status, "Choose an installed app");
        let mut rt = Runtime::new(p, view, (460., 160.), Env::new(true, 1.));
        rt.frame(0.);
        assert!(rt.find("send").is_none());
        assert!(rt.find("Claude").is_none() && rt.find("T3 Code").is_none());
        assert!(rt.find("ChatGPT").is_some() && rt.find("Hermes").is_some());
        rt.update(|p, tx| {
            p.route_key(
                &KeyEvent {
                    key: Key::Command('2'),
                    mods: Mods::NONE,
                },
                tx,
            );
        });
        assert_eq!(rt.state.target, 3);
    }

    #[test]
    fn capture_errors_keep_the_picker_clear_and_recover_the_draft() {
        let app = App::new(AppSpec::new("Test", (750., 640.), State::default, ui::view));
        let mut panel = test_panel(&app, false);
        panel.close();
        panel.draft = TextEdit::new("");
        panel.restore_unconfirmed(3, "recover this");
        assert!(!panel.visible);
        assert!(panel.status.is_empty());
        assert_eq!(panel.draft.text, "recover this");
        assert_eq!(panel.target, 3);
        panel.restore_unconfirmed(0, "late result");
        assert_eq!(panel.draft.text, "recover this");
        assert_eq!(panel.target, 3);
        panel.visible = true;
        panel.draft = TextEdit::new("");
        panel.restore_unconfirmed(0, "late result");
        assert!(panel.draft.text.is_empty());
        let mut rt = Runtime::new(panel, view, (HUD_SIZE.0, 720.), Env::new(false, 1.));
        rt.frame(0.);
        assert!(rt.find("capture-error").is_none());
        let positions = |rt: &Runtime<Panel>| capture::APPS.map(|name| rt.find(name).unwrap().0);
        let before = positions(&rt);
        rt.update(|p, tx| {
            p.files.push(std::path::PathBuf::new());
            p.send(tx);
            tx.settle();
        });
        rt.frame(0.02);
        assert_eq!(rt.state.status, "Missing file");
        assert!(rt.find("capture-error").unwrap().1 < rt.find("entry").unwrap().1);
        assert_eq!(positions(&rt), before);
        assert!(before[3] < rt.find("send").unwrap().0);
    }

    #[test]
    fn compact_panels_preserve_input_and_keep_settings_out() {
        let app = App::new(AppSpec::new("Test", (750., 640.), State::default, ui::view));
        for voice in [false, true] {
            let panel = test_panel(&app, voice);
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
            let original = rt.state.draft.text.clone();
            rt.paste_content(rune::ClipboardContent::new("plain"));
            rt.frame(0.02);
            assert!(rt.state.draft.text.contains("plain"));
            let after_text = rt.state.draft.text.clone();
            #[cfg(target_os = "macos")]
            let initial_surface = {
                assert!(!rt.hit_regions().is_empty());
                assert!(rt.hit_regions().iter().all(|r| r[1] >= ATTACHMENT_HEIGHT));
                rt.find("compose-surface").unwrap()
            };
            let file = std::fs::canonicalize("assets/hicolor/16.png").unwrap();
            rt.paste_content(
                rune::ClipboardContent::new("not a path in the prompt").with_files([file.clone()]),
            );
            rt.frame(0.02);
            assert_eq!(rt.state.files, std::slice::from_ref(&file));
            let image = rune::ClipboardImage::from_png(std::fs::read(&file).unwrap()).unwrap();
            rt.paste_content(rune::ClipboardContent::new("").with_image(image));
            rt.frame(0.02);
            assert_eq!(rt.state.files.len(), 2);
            assert_eq!(
                std::fs::read(&rt.state.files[1]).unwrap(),
                std::fs::read(&file).unwrap()
            );
            let preview = attachments::preview(&rt.state.files[1]).unwrap();
            rt.update(move |p, _| {
                p.previews.insert(p.files[1].clone(), Some(preview));
            });
            rt.frame(0.02);
            assert!(rt.find("attachments").unwrap().1 < rt.find("entry").unwrap().1);
            let second = std::fs::canonicalize("README.md").unwrap();
            let at = rt.find("entry").unwrap();
            rt.drop_files(vec![file, second], Some(at));
            rt.frame(0.02);
            assert_eq!(rt.state.files.len(), 3);
            #[cfg(target_os = "macos")]
            assert_eq!(rt.find("compose-surface").unwrap(), initial_surface);
            assert_eq!(rt.state.draft.text, after_text);
            assert_eq!(attachments::restore(), rt.state.files);
            for remaining in (0..3).rev() {
                let (x, y) = rt.find("attachment-0").unwrap();
                rt.pointer_move(x, y);
                rt.frame(0.);
                assert_eq!(rt.state.hovered_file, Some(0));
                let (rx, ry) = rt.find("remove-0").unwrap();
                assert!(rx > x && ry < y);
                rt.pointer_move(rx, ry);
                rt.frame(0.02);
                rt.pointer_down(rx, ry);
                rt.pointer_up(rx, ry);
                rt.frame(0.);
                assert!(rt.find(&format!("attachment-{remaining}")).is_none());
                assert_eq!(rt.state.files.len(), remaining);
                rt.pointer_move(2., 2.);
                rt.frame(0.02);
                assert!(rt.state.hovered_file.is_none());
            }
            #[cfg(target_os = "macos")]
            assert_eq!(rt.find("compose-surface").unwrap(), initial_surface);
            assert!(attachments::restore().is_empty());
            attachments::cleanup_test_files();
            rt.update(move |p, _| p.draft = TextEdit::new(&original));
            assert_eq!(capture::APPS, ["T3 Code", "ChatGPT", "Claude", "Hermes"]);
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
            assert_eq!(rt.state.target, 3);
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
            let last = rect("Hermes");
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
            assert_eq!(rt.state.target, 3);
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
