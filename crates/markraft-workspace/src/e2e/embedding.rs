//! Public integration contracts exercised without standalone process services.
use super::harness::open;
use crate::{WorkspaceOptions, WorkspaceView};
use gpui::{AppContext, TestAppContext, px};
use std::{cell::RefCell, rc::Rc};

#[gpui::test]
fn explicit_close_saves_and_releases_the_folder_state(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    h.type_text("A note saved by the host close barrier");
    h.wait_for_io();
    let result = Rc::new(RefCell::new(None));
    let completed = result.clone();
    h.cx.update(|window, cx| {
        h.app.update(cx, |view, cx| {
            view.prepare_close(window, cx, move |saved, _, _| {
                *completed.borrow_mut() = Some(saved)
            });
        })
    });
    h.wait_until(|_| result.borrow().is_some());
    assert!(result.borrow_mut().take().expect("close completes").is_ok());
    // The same state as the workspace held: its lock is what a close releases.
    let reopened = crate::vault::Store::open(h.notes.clone(), h.root());
    assert!(
        reopened.is_ok(),
        "close acknowledgement releases the lock on the folder's state"
    );
    let (_, library) = reopened.unwrap();
    assert!(
        library
            .notes
            .iter()
            .any(|note| crate::doc::to_markdown(&note.document).contains("host close barrier"))
    );
}

// A confirmed reload discards the local edits. A system quit that arrives before
// the reload is answered must not write them over the file the reload reads.
#[gpui::test]
fn system_quit_during_a_reload_writes_nothing(cx: &mut TestAppContext) {
    let mut h = super::harness::open_with(cx, &[("n.md", "on disk\n")], |_| {});
    h.keys("cmd-down cmd-right");
    h.type_text(" and discarded");
    let result = Rc::new(RefCell::new(None));
    let completed = result.clone();
    h.cx.update(|_, cx| {
        let pending = h.app.update(cx, |view, cx| {
            view.test_begin_reload();
            view.flush_on_system_quit(cx)
        });
        cx.spawn(async move |_| *completed.borrow_mut() = Some(pending.await))
            .detach();
    });
    h.wait_until(|_| result.borrow().is_some());
    let receipt = result.borrow_mut().take().expect("the flush answers");
    assert!(receipt.expect("nothing to refuse").notes.is_empty());
    assert_eq!(
        std::fs::read_to_string(h.notes.join("n.md")).unwrap(),
        "on disk\n"
    );
}

// A save panel stays open for as long as the person leaves it. A close that is
// asked for meanwhile is not held back by it.
#[gpui::test]
fn an_open_save_panel_does_not_hold_back_a_close(cx: &mut TestAppContext) {
    let mut h = super::harness::open_with(cx, &[("n.md", "kept\n")], |_| {});
    h.cx.update(|window, cx| h.app.update(cx, |view, cx| view.test_save_as(window, cx)));
    h.wait_for_io();
    assert!(h.cx.did_prompt_for_new_path());
    let result = Rc::new(RefCell::new(None));
    let completed = result.clone();
    h.cx.update(|window, cx| {
        h.app.update(cx, |view, cx| {
            view.prepare_close(window, cx, move |saved, _, _| {
                *completed.borrow_mut() = Some(saved)
            });
        })
    });
    h.wait_until(|_| result.borrow().is_some());
    assert_eq!(result.borrow_mut().take(), Some(Ok(())));
}

#[gpui::test]
fn mounting_another_workspace_does_not_change_existing_format_preferences(cx: &mut TestAppContext) {
    let mut h = open(cx, |preferences| {
        preferences.editor.bullet_marker = crate::storage::BulletMarker::Plus
    });
    let other_root = tempfile::tempdir().unwrap();
    let folders = markraft_notes::NotesConfig::new(
        other_root.path().join("notes"),
        other_root.path().join("state"),
    );
    let mut options = WorkspaceOptions::default();
    options.preferences.bullet_marker = crate::storage::BulletMarker::Star;
    let other = h.cx.update(|window, cx| {
        cx.new(|cx| WorkspaceView::open(folders, options, window, cx).unwrap())
    });
    h.focus_note();
    h.type_text("First workspace");
    h.keys("cmd-*");
    assert_eq!(h.markdown(), "+ First workspace");
    assert_eq!(
        other.read_with(h.cx, |view, _| view.preferences().bullet_marker),
        crate::storage::BulletMarker::Star
    );
}

#[gpui::test]
fn close_rejects_pending_open_and_remains_retryable(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    h.wait_for_io();
    let path = h.root().join("external.md");
    std::fs::write(&path, "An accepted file open").unwrap();
    let result = Rc::new(RefCell::new(None));
    let completed = result.clone();
    h.cx.update(|window, cx| {
        h.app.update(cx, |view, cx| {
            view.open_files(vec![path], window, cx);
            view.prepare_close(window, cx, move |saved, _, _| {
                *completed.borrow_mut() = Some(saved)
            });
        })
    });
    assert_eq!(
        result.borrow_mut().take(),
        Some(Err(crate::host::WorkspaceError::Busy))
    );
    h.wait_for_io();
    assert!(h.markdown().contains("An accepted file open"));
    let completed = result.clone();
    h.cx.update(|window, cx| {
        h.app.update(cx, |view, cx| {
            view.prepare_close(window, cx, move |saved, _, _| {
                *completed.borrow_mut() = Some(saved)
            });
        })
    });
    h.wait_until(|_| result.borrow().is_some());
    assert!(result.borrow_mut().take().expect("retry closes").is_ok());
}

#[gpui::test]
fn embedded_rendering_preserves_the_host_window_title_and_size(cx: &mut TestAppContext) {
    let mut h = super::harness::open_records(cx, &[], |preferences| preferences.auto_height = true);
    let bounds = h.cx.update(|window, _| {
        window.set_window_title("Host application");
        window.bounds()
    });
    h.type_text("A workspace note must not rename the host");
    h.wait_for_io();
    assert_eq!(h.cx.window_title().as_deref(), Some("Host application"));
    h.cx.update(|window, _| assert_eq!(window.bounds(), bounds));
}

// Leaving the window alone is for a host. The standalone application names its
// window whether or not its menu bar and shortcuts could start: the headless
// harness is that application without them.
#[gpui::test]
fn a_standalone_window_is_named_after_its_note(cx: &mut TestAppContext) {
    let mut h = super::harness::open_with(cx, &[("named.md", "body\n")], |_| {});
    h.wait_for_io();
    assert_eq!(h.cx.window_title().as_deref(), Some("named"));
}

#[gpui::test]
fn constructing_an_embedded_workspace_preserves_host_focus(cx: &mut TestAppContext) {
    let h = open(cx, |_| {});
    let other_root = tempfile::tempdir().unwrap();
    let folders = markraft_notes::NotesConfig::new(
        other_root.path().join("notes"),
        other_root.path().join("state"),
    );
    let options = WorkspaceOptions::default();
    h.cx.update(|window, cx| {
        let host_focus = cx.focus_handle();
        window.focus(&host_focus, cx);
        let _workspace = cx.new(|cx| WorkspaceView::open(folders, options, window, cx).unwrap());
        assert!(host_focus.is_focused(window));
    });
}

use markraft_notes::memory::MemoryBackend;

#[gpui::test]
fn database_workspace_saves_without_creating_markdown_files(cx: &mut TestAppContext) {
    let backend = MemoryBackend::default();
    let mut h = super::harness::open_backend(cx, Box::new(backend.clone()));
    h.type_text("Saved through a host backend");
    h.save();
    assert!(
        backend
            .notes()
            .iter()
            .any(|note| note.markdown.contains("host backend"))
    );
    assert!(!h.notes.exists());
    let result = Rc::new(RefCell::new(None));
    let completed = result.clone();
    h.cx.update(|window, cx| {
        h.app.update(cx, |view, cx| {
            view.prepare_close(window, cx, move |saved, _, _| {
                *completed.borrow_mut() = Some(saved)
            });
        })
    });
    h.wait_until(|_| result.borrow().is_some());
    result.borrow_mut().take().unwrap().unwrap();
    assert!(h.app.read_with(h.cx, |view, _| view.is_closed()));
}

#[gpui::test]
fn database_workspace_preserves_unedited_source_on_close(cx: &mut TestAppContext) {
    use markraft_notes::*;
    let source = "---\ncustom: preserved\n---\n\nTitle\n=====\n\nA  paragraph.\n";
    let backend = MemoryBackend::default();
    backend.state().records.insert(
        "original".into(),
        BackendNote {
            id: NoteId::new("original"),
            markdown: source.into(),
            title: None,
            logical_key: None,
            revision: StorageRevision("original-revision".into()),
            created_at: 1,
            updated_at: 1,
            pinned: false,
        },
    );
    let mut h = super::harness::open_backend(cx, Box::new(backend.clone()));
    h.save();
    assert_eq!(backend.notes()[0].markdown, source);
    assert!(h.active_note().path.is_none());
    h.keys("cmd-down");
    h.type_text(" Edited.");
    h.save();
    let saved = backend.notes()[0].markdown.clone();
    assert!(saved.starts_with("---\ncustom: preserved\n---\n\nTitle\n=====\n"));
    assert!(saved.contains("Edited."));
}

#[gpui::test]
fn database_workspace_rename_changes_metadata_without_rewriting_markdown(cx: &mut TestAppContext) {
    let backend = MemoryBackend::default();
    let mut h = super::harness::open_backend(cx, Box::new(backend.clone()));
    h.type_text("Original body");
    h.save();
    let original = backend.notes()[0].markdown.clone();
    h.keys("cmd-k");
    h.type_text("Rename");
    h.keys("enter");
    h.keys("cmd-a");
    h.type_text("Renamed record");
    h.keys("enter");
    h.wait_for_io();
    let notes = backend.notes();
    assert_eq!(notes[0].title.as_deref(), Some("Renamed record"));
    assert_eq!(notes[0].markdown, original);
}

#[gpui::test]
fn database_daily_notes_use_a_stable_logical_key(cx: &mut TestAppContext) {
    let backend = MemoryBackend::default();
    let mut h = super::harness::open_backend(cx, Box::new(backend.clone()));
    for _ in 0..2 {
        h.keys("cmd-k");
        h.type_text("today");
        h.keys("enter");
        h.wait_for_io();
    }
    let expected = crate::daily::record_key(chrono::Local::now().date_naive());
    let notes = backend.notes();
    assert_eq!(
        notes
            .iter()
            .filter(|note| note.logical_key.as_deref() == Some(&expected))
            .count(),
        1
    );
    let daily = notes
        .iter()
        .find(|note| note.logical_key.as_deref() == Some(&expected))
        .unwrap();
    assert_eq!(daily.id, markraft_notes::NoteId::for_logical_key(&expected));
}

fn seeded(notes: &[(&str, &str)]) -> Box<markraft_notes::memory::MemoryBackend> {
    let backend = markraft_notes::memory::MemoryBackend::default();
    for (title, text) in notes {
        backend.seed(Some(title), text);
    }
    Box::new(backend)
}

#[gpui::test]
fn the_inset_layout_keeps_the_note_and_the_panels_off_the_controls(cx: &mut TestAppContext) {
    let options = WorkspaceOptions {
        layout: crate::WorkspaceLayout::Inset,
        ..Default::default()
    };
    let backend = seeded(&[("One", "Apples"), ("Two", "Pears"), ("Three", "Plums")]);
    let mut h = super::harness::open_backend_with(cx, backend, options);
    let window = h.cx.update(|window, _| window.bounds().size);
    let note = h.cx.debug_bounds("note").unwrap();
    assert_eq!(note.top(), px(54.));
    assert_eq!(note.bottom(), window.height - px(46.));
    assert_eq!((note.left(), note.right()), (px(8.), window.width - px(8.)));

    h.keys("cmd-p");
    let panel = h.cx.debug_bounds("notes-overlay").unwrap();
    assert_eq!(panel.right(), window.width - px(12.));
    // A search field, three rows of one line, and the borders.
    assert_eq!(panel.size.height, px(44. + 3. * 34. + 8. + 2.));

    // A note found by what it says takes a second line to say it.
    h.type_text("Pears");
    let panel = h.cx.debug_bounds("notes-overlay").unwrap();
    assert_eq!(panel.size.height, px(44. + 52. + 8. + 2.));
    h.keys("enter");
    h.wait_for_io();
    assert_eq!(h.markdown(), "Pears");
}

#[gpui::test]
fn the_floating_layout_gives_the_note_the_whole_window(cx: &mut TestAppContext) {
    let backend = seeded(&[("One", "Apples")]);
    let h = super::harness::open_backend_with(cx, backend, WorkspaceOptions::default());
    let window = h.cx.update(|window, _| window.bounds().size);
    assert_eq!(h.cx.debug_bounds("note").unwrap().size, window);
}

#[gpui::test]
fn a_host_changes_the_theme_of_a_workspace_on_screen(cx: &mut TestAppContext) {
    let mut theme = crate::WorkspaceTheme::dark();
    theme.window = gpui::rgb(0x102030).into();
    theme.background = theme.window;
    let mut options = WorkspaceOptions {
        theme: Some(theme),
        ..Default::default()
    };
    // The host's theme stands above the preference.
    options.preferences.dark_mode = Some(false);
    let mut h = super::harness::open_backend_with(cx, seeded(&[("One", "Apples")]), options);
    let ground = |h: &mut super::harness::Harness| {
        h.app.read_with(h.cx, |view, cx| {
            view.active_editor().read(cx).style().background
        })
    };
    let close = |a: gpui::Hsla, b: gpui::Hsla| {
        let (a, b) = (gpui::Rgba::from(a), gpui::Rgba::from(b));
        (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs() < 0.01
    };
    assert!(close(ground(&mut h), theme.background));

    let light = crate::WorkspaceTheme::light();
    let set = |h: &mut super::harness::Harness, theme| {
        h.cx.update(|window, cx| {
            h.app
                .update(cx, |view, cx| view.set_theme(theme, window, cx))
        })
    };
    set(&mut h, Some(light));
    assert!(close(ground(&mut h), light.background));
    assert_eq!(h.markdown(), "Apples");

    set(&mut h, None);
    assert!(close(ground(&mut h), light.background));
}

/// Notes in a host's storage have no Trash, so the words and the question say so
/// whatever the preference is.
#[gpui::test]
fn a_hosted_note_is_deleted_and_not_moved_to_the_trash(cx: &mut gpui::TestAppContext) {
    use markraft_notes::memory::MemoryBackend;
    let backend = MemoryBackend::default();
    backend.seed(Some("Groceries"), "milk");
    let mut options = crate::WorkspaceOptions::default();
    options.preferences.confirm_delete = false;
    options.preferences.language = crate::locale::LanguagePreference::Locale("en".into());
    options.hide_support_commands = true;
    let mut h = crate::e2e::harness::open_backend_with(cx, Box::new(backend.clone()), options);

    for query in ["delete note", "trash"] {
        h.keys("cmd-k");
        h.type_text(query);
        let labels = h
            .app
            .update(h.cx, |app, cx| app.test_action_labels(cx))
            .unwrap();
        assert_eq!(labels, ["Delete Note"], "{query}");
        h.keys("escape");
    }
    h.keys("cmd-k");
    let labels = h
        .app
        .update(h.cx, |app, cx| app.test_action_labels(cx))
        .unwrap();
    for label in &labels {
        assert!(
            !label.contains("Finder") && !label.contains("Markraft"),
            "{label}"
        );
    }
    assert!(
        !labels.contains(&"Report an Issue…".to_owned()),
        "{labels:?}"
    );

    h.type_text("delete note");
    h.keys("enter");
    assert_eq!(
        h.cx.pending_prompt(),
        Some((
            "Delete “Groceries”?".into(),
            "This cannot be undone.".into()
        ))
    );
    assert_eq!(backend.notes().len(), 1);
    h.cx.simulate_prompt_answer("Delete");
    h.wait_for_io();
    assert!(backend.notes().iter().all(|note| note.markdown != "milk"));
    assert!(
        h.app
            .update(h.cx, |app, _| app.test_notice())
            .unwrap()
            .contains("Note deleted")
    );
}
