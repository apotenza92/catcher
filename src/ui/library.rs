use super::*;
use crate::{history, speech::learning};

fn list(key: &str) -> El {
    col()
        .key(key.to_owned())
        .grow(1.)
        .min_h(0.)
        .w_full()
        .gap(9.)
        .scroll(rune::ScrollSpec::default())
}
fn summary(s: &str, max: usize) -> String {
    let mut chars = s.chars();
    let mut value = chars
        .by_ref()
        .take(max)
        .collect::<String>()
        .replace(['\n', '\r'], " ");
    if chars.next().is_some() {
        value.push('…');
    }
    value
}
pub(super) fn vocabulary(p: Paint, s: &State) -> El {
    let lib = &s.library;
    let mut page = p.page("Vocabulary").child(
        row()
            .items_center()
            .child(p.note("A spelling is learned after you correct it twice."))
            .child(spacer())
            .child(p.action("refresh-words", "Refresh", false, |s, _| {
                s.library.words = learning::entries();
            })),
    );
    let mut rows = list("learned-list");
    if lib.words.is_empty() {
        rows = rows.child(p.note("No corrections learned yet."));
    }
    for (idx, (from, to)) in lib.words.iter().enumerate() {
        let name = from.clone();
        let button = p.action(&format!("word-{idx}"), "Forget", false, move |s, _| {
            if learning::forget(&name).is_err() {
                s.library.message = "Could not save vocabulary.".into();
            } else {
                s.library.message.clear();
                s.library.words = learning::entries();
            }
        });
        let item = p.setting(to, &format!("Heard “{from}”"), button);
        rows = rows.child(p.group(vec![item]));
    }
    if !lib.message.is_empty() {
        page = page.child(p.note(&lib.message));
    }
    page.child(rows)
}

pub(super) fn history_page(p: Paint, s: &State) -> El {
    let lib = &s.library;
    let mut page = p.page("History");
    if !lib.message.is_empty() {
        page = page.child(p.note(&lib.message));
    }
    if lib.loading {
        return page.child(p.note("Loading history…"));
    }
    if let Some(id) = lib.selected {
        let mut actions = row()
            .items_center()
            .gap(8.)
            .child(p.action("back", "Back", false, |s, _| {
                s.library.back();
            }))
            .child(spacer());
        if lib.has_audio {
            actions = actions.child(p.action("listen", "Open audio", false, move |s, _| {
                if history::open_audio(id).is_err() {
                    s.library.message = "Could not open audio.".into();
                }
            }));
        }
        if lib.retrying == Some(id) {
            actions = actions.child(p.note("Transcribing…"));
        } else if lib.active != Some(id) {
            if lib.has_audio && lib.retrying.is_none() && !lib.deleting {
                actions = actions.child(p.action(
                    "retranscribe",
                    "Re-transcribe",
                    true,
                    move |s, _| s.retry_history(id),
                ));
            }
            actions = actions.child(p.action(
                "delete",
                if lib.deleting {
                    "Confirm delete"
                } else {
                    "Delete"
                },
                false,
                move |s, _| {
                    if s.library.deleting {
                        s.library.remove(id, s.handle.clone());
                    } else {
                        s.library.deleting = true;
                    }
                },
            ));
        } else {
            actions = actions.child(p.action("refresh", "Refresh", false, |s, _| {
                s.library.refresh(s.handle.clone())
            }));
        }
        let status = if lib.active == Some(id) {
            "Recording…"
        } else {
            lib.entries
                .iter()
                .rev()
                .find(|(k, _)| k == "Status")
                .map(|(_, v)| v.as_str())
                .unwrap_or("Unavailable")
        };
        page = page
            .child(actions)
            .child(p.note(format!("{}  ·  {status}", history::date(id))).wrap());
        if let Some((kind, error)) = lib.entries.iter().rev().find(|(kind, _)| kind != "Status")
            && kind.starts_with("Error")
        {
            page = page.child(p.note(error).wrap());
        }
        let Some(&idx) = lib.versions.get(lib.version) else {
            return page.child(p.note("No text was captured."));
        };
        let (kind, value) = &lib.entries[idx];
        let mut nav = row()
            .items_center()
            .gap(6.)
            .child(p.note(format!(
                "Version {} of {}",
                lib.versions.len() - lib.version,
                lib.versions.len()
            )))
            .child(spacer());
        if lib.version + 1 < lib.versions.len() {
            nav = nav.child(p.action("previous-version", "Older", false, |s, _| {
                s.library.version += 1
            }));
        }
        if lib.version > 0 {
            nav = nav
                .child(p.action("next-version", "Newer", false, |s, _| {
                    s.library.version -= 1
                }))
                .child(p.action("latest-version", "Latest", false, |s, _| {
                    s.library.version = 0
                }));
        }
        if lib.versions.len() > 1 {
            page = page.child(nav);
        }
        return page.child(list(&format!("record-{id}-{idx}")).child(block(p, idx, kind, value)));
    }
    let query = lib.search(s.handle.as_ref());
    let searching = !query.is_empty();
    let results = lib.results.as_ref().filter(|(q, _)| q == &query);
    let (offset, count, records) = if searching {
        let all = results.map(|(_, rows)| rows.as_slice()).unwrap_or_default();
        let start = lib.result_offset.min(all.len());
        (start, all.len(), &all[start..(start + 6).min(all.len())])
    } else {
        (lib.offset, lib.ids.len(), lib.summaries.as_slice())
    };
    let input = text_input(&lib.query, TextStyle::new(14., 400.))
        .key("history-search")
        .label("Search history")
        .placeholder("Search history…", p.t.text_secondary)
        .color(p.t.text)
        .grow(1.)
        .min_w(0.)
        .h(34.)
        .padding(7.)
        .radius(8.)
        .border(1., p.hair)
        .fill(p.t.card)
        .on_edit(|s: &mut State| &mut s.library.query);
    let mut controls = row().items_center().gap(8.).child(input);
    if !lib.query.text.is_empty() {
        controls = controls.child(p.action("clear-search", "Clear", false, |s, tx| {
            s.library.query = TextEdit::new("");
            s.library.offset = 0;
            tx.focus("history-search", true);
        }));
    }
    controls = controls.child(p.action("refresh", "Refresh", false, |s, _| {
        s.library.refresh(s.handle.clone())
    }));
    if offset > 0 {
        controls = controls.child(p.action("newer", "Newer", false, move |s, _| {
            if searching {
                s.library.result_offset = offset.saturating_sub(6);
            } else {
                s.library.offset = offset.saturating_sub(6);
                s.library.refresh(s.handle.clone());
            }
        }));
    }
    if offset + 6 < count {
        controls = controls.child(p.action("older", "Older", false, move |s, _| {
            if searching {
                s.library.result_offset = offset + 6;
            } else {
                s.library.offset = offset + 6;
                s.library.refresh(s.handle.clone());
            }
        }));
    }
    let mut rows = list(&format!("history-{offset}-{searching}"));
    for (idx, (id, status, preview)) in records.iter().enumerate() {
        let id = *id;
        let mut actions = row().items_center().gap(6.);
        if !preview.is_empty() && !searching {
            actions = actions
                .child(
                    p.action(&format!("hud-{idx}"), "Open in HUD", false, move |s, _| {
                        if let Some((_, status, value)) =
                            s.library.summaries.iter().find(|r| r.0 == id)
                        {
                            let target = status.split_once(" · ").and_then(|(name, _)| {
                                crate::capture::APPS.iter().position(|app| *app == name)
                            });
                            s.reopen_history(value.clone(), target);
                        }
                    }),
                )
                .child(
                    p.action(&format!("quick-copy-{idx}"), "Copy", false, move |s, tx| {
                        if let Some((_, _, value)) = s.library.summaries.iter().find(|r| r.0 == id)
                        {
                            copy_text(tx, value.clone());
                        }
                    }),
                );
        }
        actions = actions.child(
            p.action(&format!("entry-{idx}"), "View", false, move |s, _| {
                s.library.select(id, s.handle.clone())
            }),
        );
        let label = if status.contains(" · ") {
            status.clone()
        } else {
            format!("Dictation · {status}")
        };
        rows = rows.child(
            col()
                .w_full()
                .gap(7.)
                .padding(12.)
                .radius(10.)
                .fill(p.t.card)
                .child(
                    p.label(&if preview.is_empty() {
                        "No text captured".into()
                    } else {
                        summary(preview, 52)
                    })
                    .wrap(),
                )
                .child(
                    row()
                        .items_center()
                        .gap(5.)
                        .child(
                            col()
                                .min_w(0.)
                                .grow(1.)
                                .child(p.note(label).wrap())
                                .child(p.note(history::date(id))),
                        )
                        .child(actions),
                ),
        );
    }
    if searching && results.is_none() {
        rows = rows.child(p.note("Searching…"));
    } else if count == 0 {
        rows = rows.child(p.note(if searching {
            "No matching history."
        } else {
            "No dictations or prompts yet."
        }));
    }
    page.child(controls).child(rows)
}
fn copy_text(tx: &mut Tx, value: String) {
    tx.copy_then(value, |s: &mut State, result, _| {
        s.library.message = if result.is_ok() {
            "Copied."
        } else {
            "Copy failed."
        }
        .into();
    });
}
fn block(p: Paint, idx: usize, kind: &str, value: &str) -> El {
    let header = row()
        .items_center()
        .gap(6.)
        .child(p.label(kind).wrap())
        .child(spacer())
        .child(p.action(
            &format!("reopen-{idx}"),
            "Open in HUD",
            false,
            move |s, _| {
                if let Some((_, text)) = s.library.entries.get(idx) {
                    let target = s
                        .library
                        .entries
                        .iter()
                        .find(|(k, _)| k == "Destination")
                        .and_then(|(_, v)| crate::capture::APPS.iter().position(|app| app == v));
                    s.reopen_history(text.clone(), target);
                }
            },
        ))
        .child(
            p.action(&format!("copy-{idx}"), "Copy", false, move |s, tx| {
                if let Some((_, text)) = s.library.entries.get(idx) {
                    copy_text(tx, text.clone());
                }
            }),
        );
    col()
        .w_full()
        .padding(14.)
        .radius(10.)
        .fill(p.t.card)
        .gap(7.)
        .child(header)
        .child(
            text(value.to_owned())
                .font(TextStyle::new(14., 400.).lh(21.))
                .color(p.t.text)
                .w_full()
                .wrap(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};
    use std::{fs, process::Command};

    #[test]
    fn exit_while_typing() {
        use crate::history::Draft;
        let mode = std::env::var("IR_DRAFT_TEST_PHASE").unwrap_or_default();
        if mode.is_empty() {
            let root = std::env::temp_dir().join(format!(
                "ir-recovery-{}-{}",
                std::process::id(),
                chrono::Local::now().timestamp_micros()
            ));
            fs::create_dir(&root).unwrap();
            for phase in ["write", "recover"] {
                let status = Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "ui::library::tests::exit_while_typing"])
                    .env("IR_TEST_LIBRARY_ROOT", &root)
                    .env("IR_DRAFT_TEST_PHASE", phase)
                    .env("HOME", &root)
                    .env("APPDATA", &root)
                    .env("XDG_CONFIG_HOME", &root)
                    .status()
                    .unwrap();
                assert!(status.success());
            }
            fs::remove_dir_all(root).unwrap();
            return;
        }
        let root = std::path::PathBuf::from(std::env::var_os("IR_TEST_LIBRARY_ROOT").unwrap());
        assert!(crate::appearance::path().unwrap().starts_with(&root));
        let (hud, body, target) = Draft::restore("hud.current");
        let (autosave, draft, destination) = Draft::restore("editor.current");
        if mode == "write" {
            hud.save("Previous text", 0).unwrap();
            hud.save("🦀 HUD\n  draft ", 2).unwrap();
            // Legacy editor drafts must still be accessible from History.
            for text in ["O", "On", "One", "One!"] {
                autosave.save(text, 1).unwrap();
            }
            // No shutdown hook or Drop.
            std::process::exit(0);
        }
        assert_eq!(body.text, "🦀 HUD\n  draft ");
        assert_eq!(target, 2);
        assert_eq!(draft.text, "One!");
        assert_eq!(destination, 1);
        let mut lib = history::Library::default();
        lib.refresh(None);
        assert_eq!(lib.ids.len(), 2);
        let id = lib
            .summaries
            .iter()
            .find(|(_, _, s)| s.contains("HUD"))
            .unwrap()
            .0;
        lib.select(id, None);
        assert!(
            lib.entries
                .iter()
                .any(|(k, v)| k == "Earlier draft" && v == "Previous text")
        );
        let row = history::Library::matching(id, &lib.entries, false, "previous").unwrap();
        assert_eq!(row.2, "Previous text");
        assert!(history::Library::matching(id, &lib.entries, false, "claude").is_some());
        assert!(history::Library::matching(id, &lib.entries, false, "missing").is_none());
        hud.save("", 2).unwrap();
        assert!(Draft::restore("hud.current").1.text.is_empty());
        lib.refresh(None);
        assert_eq!(lib.ids.len(), 2);
        autosave.submitted();
        assert!(Draft::restore("editor.current").1.text.is_empty());
        lib.remove(id, None);
        assert!(lib.ids.is_empty());
        hud.save("in progress", 1).unwrap();
        let copy = hud.fork("in progress!", 1, &body.text, target).unwrap();
        let (_, restored, app) = Draft::restore("hud.current");
        assert_eq!((&restored.text, app), (&body.text, target));
        copy.save("edited copy", target).unwrap();
        lib.refresh(None);
        assert_eq!(lib.ids.len(), 2);
        assert!(lib.summaries.iter().any(|(_, _, v)| v == "in progress!"));
        assert!(lib.summaries.iter().any(|(_, _, v)| v == "edited copy"));
    }
    // Run UI actions with a fresh profile so tests never touch a user's history.
    #[test]
    fn library_actions() {
        if std::env::var_os("IR_TEST_LIBRARY_ROOT").is_none() {
            let root = std::env::temp_dir().join(format!(
                "ir-library-{}-{}",
                std::process::id(),
                chrono::Local::now().timestamp_micros()
            ));
            fs::create_dir(&root).unwrap();
            let status = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "ui::library::tests::library_actions"])
                .env("IR_TEST_LIBRARY_ROOT", &root)
                .env("HOME", &root)
                .env("APPDATA", &root)
                .env("XDG_CONFIG_HOME", &root)
                .status()
                .unwrap();
            fs::remove_dir_all(root).unwrap();
            assert!(status.success());
            return;
        }
        let root = std::path::PathBuf::from(std::env::var_os("IR_TEST_LIBRARY_ROOT").unwrap());
        assert!(crate::appearance::path().unwrap().starts_with(&root));
        for _ in 0..2 {
            learning::remember("Open test case", "Open TestCase");
        }
        let session = history::Session::start().unwrap();
        let id = session.id;
        session.log.audio(&[0.; 3200]);
        for n in 0..200 {
            session
                .log
                .text("Partial", &format!("{} {n}", "spoken words ".repeat(60)));
        }
        session.log.text("Raw", "um, test words");
        session.log.text("Final", "Test words.");
        assert!(session.finish("Complete"));
        let wav = history::audio_path(id).unwrap();
        let mut rt = Runtime::new(
            State::default(),
            view,
            (710., 540.),
            Env {
                system_dark: false,
                scale: 1.,
            },
        );
        rt.frame(0.);
        let click = |rt: &mut Runtime<State>, id: &str| {
            let (x, y) = rt.find(id).unwrap_or_else(|| panic!("Missing {id}"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.02);
        };
        click(&mut rt, "Vocabulary");
        click(&mut rt, "word-0");
        assert!(learning::entries().is_empty());
        click(&mut rt, "History");
        click(&mut rt, "entry-0");
        assert!(rt.find("listen").is_some());
        assert!(rt.find("retranscribe").is_some());
        assert!(rt.find("copy-202").is_some());
        assert!(rt.find("copy-201").is_none());
        click(&mut rt, "previous-version");
        assert!(rt.find("copy-201").is_some());
        click(&mut rt, "latest-version");
        assert!(rt.find("copy-202").is_some());
        click(&mut rt, "back");
        assert!(rt.find("hud-0").is_some());
        click(&mut rt, "entry-0");
        click(&mut rt, "delete");
        assert!(wav.exists());
        click(&mut rt, "delete");
        click(&mut rt, "refresh");
        assert!(!wav.exists());
        assert!(rt.state.library.ids.is_empty());
        let prompt = "  Review this 🦀\nwith two lines.  ";
        let attempt = crate::capture::Submission::new(0, prompt.into());
        assert!(attempt.finish("Copy failed"));
        click(&mut rt, "refresh");
        assert_eq!(rt.state.library.ids.len(), 1);
        assert_eq!(rt.state.library.summaries[0].1, "T3 Code · Copy failed");
        click(&mut rt, "entry-0");
        assert!(rt.find("listen").is_none());
        assert!(rt.find("retranscribe").is_none());
        assert!(rt.find("copy-2").is_some());
        assert!(rt.find("reopen-2").is_some());
        assert!(rt.find("reopen-1").is_none());
        assert_eq!(
            rt.state.library.entries[2],
            ("Quick Capture".into(), prompt.into())
        );
        click(&mut rt, "delete");
        click(&mut rt, "delete");
        assert!(rt.state.library.ids.is_empty());
    }
}
