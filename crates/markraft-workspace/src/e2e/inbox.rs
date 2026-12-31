//! The inbox note: made where the settings put it, opened with an entry started, and
//! left without that entry when nothing was written in it.

use super::harness::{Harness, open, open_with};
use crate::inbox::InboxPosition;
use gpui::TestAppContext;
use std::path::PathBuf;

fn run_command(h: &mut Harness) {
    h.keys("cmd-k");
    h.type_text("inbox");
    h.keys("enter");
    h.wait_for_io();
}

/// Entries without the date, which would tie the tests to a clock.
fn plain(h: &mut Harness) {
    h.app.update(h.cx, |app, _| {
        app.test_set_inbox(|inbox| inbox.entry = "- [ ] ".into())
    });
}

fn hide(h: &mut Harness) {
    let app = h.app.clone();
    h.cx.update(|window, cx| app.update(cx, |app, cx| app.hide(window, cx)));
    h.cx.run_until_parked();
}

fn text(h: &Harness, file: &str) -> String {
    std::fs::read_to_string(h.notes.join(file)).unwrap()
}

#[gpui::test]
fn the_inbox_is_made_once_and_takes_an_entry_each_time(cx: &mut TestAppContext) {
    let mut h = open_with(cx, &[("alpha.md", "alpha\n")], |_| {});
    let before = chrono::Local::now().format("- %Y-%m-%d ").to_string();
    run_command(&mut h);
    h.type_text("milk");
    let after = chrono::Local::now().format("- %Y-%m-%d ").to_string();
    let written = h.wait_for_file("Inbox.md", |text| text.contains("milk"));
    assert!(
        written.starts_with(&before) || written.starts_with(&after),
        "{written}"
    );
    assert!(written.trim_end().ends_with(" milk"), "{written}");

    h.browse_to("alpha");
    plain(&mut h);
    run_command(&mut h);
    h.type_text("eggs");
    let written = h.wait_for_file("Inbox.md", |text| text.contains("eggs"));
    assert_eq!(written.lines().count(), 2, "{written}");
    assert_eq!(written.lines().last(), Some("- [ ] eggs"));
    assert_eq!(h.files(), ["Inbox.md", "alpha.md"]);
}

#[gpui::test]
fn an_entry_left_empty_goes_and_what_was_there_stays(cx: &mut TestAppContext) {
    // Spelled in ways the editor would not choose itself.
    let source = "---\ntags: x\n---\n\nTitle\n=====\n\n* one\n* two\n";
    let mut h = open_with(cx, &[("Inbox.md", source), ("alpha.md", "alpha\n")], |_| {});
    plain(&mut h);
    h.browse_to("alpha");
    run_command(&mut h);
    assert!(h.markdown().contains("[ ]"), "{}", h.markdown());
    // Saved with the empty entry in it, as a pause in the typing does.
    h.save();
    assert!(text(&h, "Inbox.md").contains("[ ]"));
    h.browse_to("alpha");
    h.save();
    assert_eq!(text(&h, "Inbox.md"), source);

    // Hiding the window leaves the note as much as opening another does.
    run_command(&mut h);
    hide(&mut h);
    h.save();
    assert_eq!(text(&h, "Inbox.md"), source);

    run_command(&mut h);
    h.type_text("three");
    hide(&mut h);
    h.save();
    let written = text(&h, "Inbox.md");
    assert!(written.starts_with(source.trim_end()), "{written}");
    assert!(written.trim_end().ends_with("[ ] three"), "{written}");
}

#[gpui::test]
fn asking_again_replaces_an_empty_entry_and_keeps_a_written_one(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    plain(&mut h);
    run_command(&mut h);
    run_command(&mut h);
    h.type_text("one");
    run_command(&mut h);
    h.type_text("two");
    assert_eq!(h.markdown(), "- [ ] one\n- [ ] two");
}

#[gpui::test]
fn the_settings_say_which_note_and_where_in_it(cx: &mut TestAppContext) {
    let mut h = open_with(
        cx,
        &[("Notes/Log.md", "# Log\n\n## Later\n\n- one\n\n## Done\n")],
        |_| {},
    );
    h.app.update(h.cx, |app, _| {
        app.test_set_inbox(|inbox| {
            inbox.path = PathBuf::from("Notes/Log.md");
            inbox.entry = "-".into();
            inbox.position = InboxPosition::Heading;
            inbox.heading = "later".into();
        })
    });
    run_command(&mut h);
    h.type_text("two");
    assert_eq!(
        h.wait_for_file("Notes/Log.md", |text| text.contains("two")),
        "# Log\n\n## Later\n\n- one\n- two\n\n## Done\n"
    );
}

// A path that settings edited by hand take outside the notes folder makes nothing there.
#[gpui::test]
fn a_path_outside_the_notes_folder_is_refused(cx: &mut TestAppContext) {
    let mut h = open(cx, |_| {});
    h.app.update(h.cx, |app, _| {
        app.test_set_inbox(|inbox| inbox.path = PathBuf::from("../Outside.md"))
    });
    run_command(&mut h);
    assert!(!h.notes.join("../Outside.md").exists());
    assert!(
        h.notices().iter().any(|notice| notice.contains("inbox")),
        "{:?}",
        h.notices()
    );
}

// The global shortcut goes both ways, and puts an entry nobody wrote in away with it.
#[gpui::test]
fn the_shortcut_opens_the_inbox_and_puts_it_away(cx: &mut TestAppContext) {
    let mut h = open_with(cx, &[("Inbox.md", "- one\n"), ("alpha.md", "a\n")], |_| {});
    plain(&mut h);
    h.browse_to("alpha");
    let press = |h: &mut Harness| {
        let app = h.app.clone();
        h.cx.update(|window, cx| app.update(cx, |app, cx| app.test_toggle_inbox(window, cx)));
        h.wait_for_io();
    };
    press(&mut h);
    assert!(h.markdown().contains("[ ]"), "{}", h.markdown());
    press(&mut h);
    assert_eq!(h.markdown(), "- one");
}

// The disk decides: where names differ only by case, one file must not become two notes.
#[gpui::test]
fn an_inbox_named_in_another_case_is_the_same_note(cx: &mut TestAppContext) {
    let mut h = open_with(cx, &[("inbox.md", "- one\n"), ("alpha.md", "a\n")], |_| {});
    if !h.notes.join("INBOX.md").exists() {
        return;
    }
    plain(&mut h);
    h.browse_to("alpha");
    let app = h.app.clone();
    let notes = |h: &mut Harness| app.update(h.cx, |app, _| app.test_note_count());
    let before = notes(&mut h);
    run_command(&mut h);
    h.type_text("two");
    h.save();
    assert_eq!(notes(&mut h), before);
    assert_eq!(text(&h, "inbox.md"), "- one\n- [ ] two\n");
}
