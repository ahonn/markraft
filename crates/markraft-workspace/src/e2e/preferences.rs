//! Preferences changed while notes are open, as the Settings window changes them:
//! each reaches every open note, not only the one on screen, applies from the next
//! edit on, and is what the next launch reads.

use super::harness::{Harness, open, open_with};
use crate::settings::Pref;
use crate::storage::*;
use gpui::TestAppContext;

#[gpui::test]
fn locale_changes_preserve_search_document_and_undo(cx: &mut TestAppContext) {
    use crate::locale::{I18n, LanguagePreference};

    let mut h = open(cx, |_| {});
    h.type_text("unchanged note");
    let source = h.markdown();
    h.keys("cmd-k");
    h.type_text("new note");
    h.app.update(h.cx, |app, cx| {
        app.test_set_locale(I18n::fixture("zh-Hans"), cx);
    });
    h.cx.run_until_parked();
    assert_eq!(
        h.app.update(h.cx, |app, cx| app.test_query_text(cx)),
        "new note"
    );
    assert_eq!(
        h.app.update(h.cx, |app, cx| app.test_action_labels(cx)),
        Some(vec!["新建测试笔记".to_owned()])
    );
    assert_eq!(h.markdown(), source);

    h.set_preference(Pref::Language(LanguagePreference::Locale("en".into())));
    assert_eq!(
        h.app.update(h.cx, |app, cx| app.test_query_text(cx)),
        "new note"
    );
    assert_eq!(
        h.app.update(h.cx, |app, cx| app.test_action_labels(cx)),
        Some(vec!["New Note".to_owned()])
    );
    h.keys("escape cmd-z");
    assert_eq!(h.markdown(), "");
}

#[gpui::test]
fn locale_changes_reach_a_slash_provider_in_an_existing_editor(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    h.app.update(h.cx, |app, cx| {
        app.test_set_locale(crate::locale::I18n::fixture("zh-Hans"), cx);
    });
    h.cx.run_until_parked();
    h.type_text("/测试标题");
    h.keys("enter");
    h.type_text("Title");
    assert_eq!(h.markdown(), "# Title");
}

// A note left open in the background takes a change made while another is on
// screen: coming back to it, typing follows the new preferences.
#[gpui::test]
fn a_changed_preference_reaches_every_open_note(cx: &mut TestAppContext) {
    let mut h = open_with(
        cx,
        &[("alpha.md", "alpha\n"), ("beta.md", "beta\n")],
        |_| {},
    );
    h.browse_to("alpha");
    h.browse_to("beta");
    h.set_preference(Pref::AutoPair(false));
    h.set_preference(Pref::MarkdownShortcuts(false));

    h.browse_to("alpha");
    h.keys("cmd-down cmd-right enter");
    h.type_text("(a");
    assert_eq!(h.markdown(), "alpha\n\n(a");
    h.keys("enter");
    h.type_text("- b");
    assert_eq!(h.markdown(), "alpha\n\n(a\n\n\\- b");
    h.assert_round_trip("typing after the change");

    // Turning them back on applies as promptly.
    h.set_preference(Pref::AutoPair(true));
    h.set_preference(Pref::MarkdownShortcuts(true));
    h.browse_to("beta");
    h.keys("cmd-down cmd-right enter");
    h.type_text("- (c");
    assert_eq!(h.markdown(), "beta\n\n- (c)");
}

// Numbering reaches background sessions and notes opened after the change,
// without rewriting the Markdown source.
#[gpui::test]
fn equation_numbering_reaches_existing_and_new_editors(cx: &mut TestAppContext) {
    let mut h = open_with(
        cx,
        &[
            ("alpha.md", "alpha\n\n$$x$$\n"),
            ("beta.md", "beta\n\n$$y$$\n"),
        ],
        |preferences| preferences.editor.auto_number_equations = true,
    );
    let first = h.app.update(h.cx, |app, _| app.test_editor());
    assert!(first.update(h.cx, |editor, _| editor.auto_number_equations()));
    h.browse_to("alpha");
    h.browse_to("beta");
    let source = h.markdown();
    for enabled in [false, true] {
        h.set_preference(Pref::AutoNumberEquations(enabled));
        let editors = h.app.update(h.cx, |app, _| app.test_editors());
        assert!(editors.len() >= 2, "both notes stay open");
        for editor in editors {
            assert_eq!(
                editor.update(h.cx, |editor, _| editor.auto_number_equations()),
                enabled
            );
        }
        assert_eq!(h.markdown(), source);
    }
    h.keys("cmd-n");
    let created = h.app.update(h.cx, |app, _| app.test_editor());
    assert!(created.update(h.cx, |editor, _| editor.auto_number_equations()));
}

// Tab in a code block writes what the preference now names, in an open note.
#[gpui::test]
fn the_tab_key_preference_applies_to_an_open_code_block(cx: &mut TestAppContext) {
    let mut h = open_with(cx, &[("c.md", "```\nx\n```\n")], |_| {});
    h.set_preference(Pref::TabKey(TabKey::TwoSpaces));
    h.keys("cmd-up tab");
    assert!(h.markdown().contains("\n  x"), "{:?}", h.markdown());
    h.set_preference(Pref::TabKey(TabKey::Tab));
    h.keys("tab");
    assert!(h.markdown().contains("\n  \tx"), "{:?}", h.markdown());
}

// Vim turned on while a note is open starts in normal mode; turned off, keys type.
#[gpui::test]
fn vim_turned_on_and_off_while_a_note_is_open(cx: &mut TestAppContext) {
    let mut h = open_with(cx, &[("v.md", "abc\n")], |_| {});
    h.set_preference(Pref::VimMode(true));
    h.keys("cmd-up");
    h.type_text("x");
    assert_eq!(h.markdown(), "bc");
    h.set_preference(Pref::VimMode(false));
    h.type_text("x");
    assert_eq!(h.markdown(), "xbc");
    h.assert_round_trip("vim off");
}

// The Markdown written by a command follows a style changed after the note opened.
#[gpui::test]
fn markdown_style_changes_apply_to_the_next_command(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    h.set_preference(Pref::Emphasis(EmphasisMarker::Underscore));
    h.type_text("a ");
    h.keys("cmd-i");
    h.type_text("b");
    assert_eq!(h.markdown(), "a _b_");

    let mut h = open(cx, |_| {});
    h.set_preference(Pref::Bullet(BulletMarker::Plus));
    h.set_preference(Pref::OrderedDelimiter(OrderedDelimiter::Parenthesis));
    h.type_text("a");
    h.keys("cmd-*");
    assert_eq!(h.markdown(), "+ a");
    h.keys("cmd-&");
    assert_eq!(h.markdown(), "1) a");
    h.assert_round_trip("list markers");

    let mut h = open(cx, |_| {});
    h.set_preference(Pref::EmojiCharacters(true));
    h.type_text(":smile:");
    assert_eq!(h.markdown(), "😄");
}

// Theme and typography restyle every open note, the one off screen as well.
#[gpui::test]
fn theme_and_typography_restyle_every_open_note(cx: &mut TestAppContext) {
    let mut h = open_with(
        cx,
        &[("alpha.md", "alpha\n"), ("beta.md", "beta\n")],
        |_| {},
    );
    h.browse_to("alpha");
    h.browse_to("beta");
    h.set_preference(Pref::Theme(Some(true)));
    assert!(h.app.update(h.cx, |app, _| app.test_dark()));
    h.set_preference(Pref::Font(EditorFont::Serif));
    h.set_preference(Pref::LineHeight(LineHeight::Relaxed));
    h.set_preference(Pref::ParagraphSpacing(ParagraphSpacing::Loose));
    h.set_preference(Pref::TextSize(18.));
    h.set_preference(Pref::LineWidth(LineWidth::Full));

    let editors = h.app.update(h.cx, |app, _| app.test_editors());
    assert!(editors.len() >= 2, "both notes stay open");
    for editor in editors {
        editor.update(h.cx, |editor, _| {
            let style = editor.style();
            assert_eq!(style.font_family.as_ref(), EditorFont::Serif.family());
            assert_eq!(style.line_height_ratio, LineHeight::Relaxed.ratio());
            // The theme's 10 at 14 pt, scaled to 18 pt (13), then by Loose.
            assert_eq!(style.paragraph_gap, gpui::px(29.));
            // The theme's list gap, scaled to 18 pt.
            assert_eq!(style.list_gap, gpui::px(8.));
            assert_eq!(style.max_line_width, None);
        });
    }
    // Tight halves the blocks' 13 to 7, below the list's 8: the list closes up with them.
    h.set_preference(Pref::ParagraphSpacing(ParagraphSpacing::Tight));
    for editor in h.app.update(h.cx, |app, _| app.test_editors()) {
        editor.update(h.cx, |editor, _| {
            let style = editor.style();
            assert_eq!(style.paragraph_gap, gpui::px(7.));
            assert_eq!(style.list_gap, gpui::px(7.));
        });
    }
    h.set_preference(Pref::Theme(Some(false)));
    assert!(!h.app.update(h.cx, |app, _| app.test_dark()));
}

// What was changed is what the next launch reads, with a text size kept to the
// sizes the note offers.
#[gpui::test]
fn a_changed_preference_is_what_the_next_launch_reads(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    let language = crate::locale::LanguagePreference::Locale("future-Language".into());
    h.set_preference(Pref::Language(language.clone()));
    h.set_preference(Pref::VimMode(true));
    h.set_preference(Pref::Font(EditorFont::Mono));
    h.set_preference(Pref::AutoNumberEquations(true));
    h.set_preference(Pref::Bullet(BulletMarker::Star));
    h.set_preference(Pref::TextSize(99.));
    h.set_preference(Pref::SettingsPage("editor".into()));
    let expected = h.app.update(h.cx, |app, _| app.test_preferences());
    assert_eq!(
        expected.editor.text_size,
        *EditorPreferences::TEXT_SIZES.end()
    );

    let saved = h.saved_preferences(|saved| {
        saved.editor.vim_mode
            && saved.settings_page == "editor"
            && saved.editor.language == language
    });
    let saved = saved.expect("a readable settings file");
    assert!(saved.editor.vim_mode);
    assert!(saved.editor.auto_number_equations);
    assert_eq!(saved.editor.font, EditorFont::Mono);
    assert_eq!(saved.editor.bullet_marker, BulletMarker::Star);
    assert_eq!(saved.editor.text_size, expected.editor.text_size);
    assert_eq!(saved.settings_page, "editor");
    assert_eq!(saved.editor.language, language);
}

// The next launch restores the files that were open from outside the notes
// folder, so the settings file has to learn of each as it is opened.
#[gpui::test]
fn a_file_opened_from_outside_the_folder_is_remembered_for_the_next_launch(
    cx: &mut TestAppContext,
) {
    let mut h = open(cx, |_| {});
    let outside = h.root().join("outside.md");
    std::fs::write(&outside, "elsewhere\n").expect("a writable temporary directory");
    h.open_path(&outside);
    let outside = outside.canonicalize().expect("the opened file");
    let settings = h.root().join("settings.json");
    let mut remembered = Vec::new();
    h.wait_until(|_| {
        remembered = crate::settings::Settings::read(&settings)
            .map(|settings| settings.open_files)
            .unwrap_or_default();
        !remembered.is_empty()
    });
    assert_eq!(remembered, [outside]);
}

// The settings are the application's own. A notes folder that could not be
// opened is no reason to lose a setting changed on the screen that says so.
#[gpui::test]
fn a_setting_changed_without_a_notes_folder_is_kept(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().expect("a temporary directory");
    let settings = root.path().join("settings.json");
    let file = crate::settings::SettingsFile::read(settings.clone());
    let (view, cx) = cx.add_window_view(|window, cx| {
        crate::WorkspaceView::new(
            crate::app::Parts::over_store(
                None,
                file,
                None,
                Default::default(),
                crate::app::Services::headless(),
            ),
            window,
            cx,
        )
    });
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.test_set_preference(Pref::VimMode(true), window, cx)
        })
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let kept = loop {
        cx.run_until_parked();
        let kept = crate::settings::Settings::read(&settings)
            .is_ok_and(|settings| settings.preferences.editor.vim_mode);
        if kept || std::time::Instant::now() > deadline {
            break kept;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(50));
    };
    assert!(kept, "the setting did not reach the settings file");
}

/// Change one command's shortcut as the Settings window does.
fn assign(h: &mut super::harness::Harness, id: &'static str, chords: &[&str]) {
    use crate::shortcuts::{Assignment, Chord};
    let chords = chords.iter().filter_map(|key| Chord::parse(key)).collect();
    let app = h.app.clone();
    h.cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.assign_shortcut(Assignment::Command(id, chords), window, cx)
        })
    });
    h.cx.run_until_parked();
}

#[gpui::test]
fn a_changed_shortcut_replaces_the_old_one_at_once(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    assign(&mut h, "bold", &["ctrl-alt-j"]);
    h.type_text("word");
    h.keys("cmd-a cmd-b");
    assert_eq!(h.markdown(), "word", "the old shortcut does nothing");
    h.keys("ctrl-alt-j");
    assert_eq!(h.markdown(), "**word**");
    let saved = h.saved_preferences(|p| !p.shortcuts.is_empty()).unwrap();
    assert_eq!(saved.shortcuts["bold"], ["ctrl-alt-j"]);

    // Its default again, the settings file holds nothing for it.
    assign(&mut h, "bold", &["cmd-b"]);
    h.keys("cmd-b");
    assert_eq!(h.markdown(), "word");
    h.keys("ctrl-alt-j");
    assert_eq!(h.markdown(), "word");
    assert!(h.saved_preferences(|p| p.shortcuts.is_empty()).is_some());
}

// A command of the window and one of the editor swap chords: the deeper context of the
// editor's must not decide who has which.
#[gpui::test]
fn a_shortcut_taken_from_another_command_runs_only_the_new_one(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    h.type_text("word");
    assign(&mut h, "bold", &["cmd-k"]);
    h.keys("cmd-a cmd-k");
    assert_eq!(h.markdown(), "**word**");
    assert_eq!(
        h.app.update(h.cx, |app, cx| app.test_action_labels(cx)),
        None,
        "the actions panel gave its shortcut up"
    );
    assign(&mut h, "actions", &["cmd-b"]);
    h.keys("cmd-b");
    assert!(
        h.app
            .update(h.cx, |app, cx| app.test_action_labels(cx))
            .is_some()
    );
}

#[gpui::test]
fn restoring_the_defaults_brings_every_shortcut_back(cx: &mut TestAppContext) {
    let mut h = open(cx, |preferences| {
        preferences.hotkey = "Ctrl+Alt+M".into();
        preferences.daily_note_hotkey = "Alt+N".into();
    });
    assign(&mut h, "bold", &[]);
    let app = h.app.clone();
    h.cx.update(|window, cx| app.update(cx, |app, cx| app.restore_shortcuts(window, cx)));
    let saved = h.saved_preferences(|p| p.hotkey == "Alt+N").unwrap();
    assert!(saved.shortcuts.is_empty() && saved.daily_note_hotkey.is_empty());
    h.type_text("word");
    h.keys("cmd-a cmd-b");
    assert_eq!(h.markdown(), "**word**");
}

// Pinning has a shortcut that goes both ways, and it can be changed like the others.
#[gpui::test]
fn the_pin_shortcut_pins_and_unpins_the_note(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    h.type_text("word");
    h.keys("cmd-shift-p");
    assert!(h.active_note().pinned);
    h.keys("cmd-shift-p");
    assert!(!h.active_note().pinned);
    assign(&mut h, "pin-note", &["ctrl-alt-j"]);
    h.keys("cmd-shift-p");
    assert!(!h.active_note().pinned, "the old shortcut does nothing");
    h.keys("ctrl-alt-j");
    assert!(h.active_note().pinned);
    assert_eq!(h.markdown(), "word");
}

// The window draws a translucent ground once; the editor over it must add none.
#[cfg(target_os = "macos")]
#[gpui::test]
fn a_translucent_window_leaves_the_ground_to_the_window(cx: &mut TestAppContext) {
    let long = "A paragraph.\n\n".repeat(80);
    let mut h = open_with(cx, &[("long.md", &long)], |p| p.auto_height = false);
    let ground = |h: &mut Harness| {
        h.app.read_with(h.cx, |view, cx| {
            view.active_editor().read(cx).style().background.a
        })
    };
    assert_eq!(ground(&mut h), 1.);
    h.set_preference(Pref::Translucent(true));
    assert_eq!(ground(&mut h), 0.);
    // Restyling for another reason keeps it so.
    h.set_preference(Pref::TextSize(18.));
    assert_eq!(ground(&mut h), 0.);
    h.set_preference(Pref::Translucent(false));
    assert_eq!(ground(&mut h), 1.);
}

// The fades over a translucent ground are drawn only where text runs under them.
#[gpui::test]
fn the_editor_says_where_text_is_scrolled_out(cx: &mut TestAppContext) {
    let long = "A paragraph.\n\n".repeat(80);
    let mut h = open_with(cx, &[("long.md", &long)], |p| p.auto_height = false);
    let scrolled = |h: &Harness| {
        h.app.read_with(h.cx, |view, cx| {
            view.active_editor().read(cx).scrolled_out()
        })
    };
    let center = h.cx.debug_bounds("note").unwrap().center();
    let wheel = |h: &mut Harness, y: f32| {
        h.cx.simulate_event(gpui::ScrollEvent {
            position: center,
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(y))),
            ..Default::default()
        });
        h.cx.run_until_parked();
    };
    assert_eq!(scrolled(&h), (false, true));
    wheel(&mut h, -100.);
    assert_eq!(scrolled(&h), (true, true));
    wheel(&mut h, -100_000.);
    assert_eq!(scrolled(&h), (true, false));
}
