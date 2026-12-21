//! Moving between notes: each keeps its own edits and its own undo.

use super::harness::open_with;
use gpui::TestAppContext;

// The note left is written, the one moved to shows what its file says, and
// ⌘Z in either reaches only that note's own edits.
#[gpui::test]
fn switching_notes_keeps_each_notes_edits_and_undo(cx: &mut TestAppContext) {
    let mut h = open_with(
        cx,
        &[("alpha.md", "alpha\n"), ("beta.md", "beta\n")],
        |_| {},
    );
    h.browse_to("alpha");
    assert_eq!(h.active_name(), "alpha.md");
    h.keys("cmd-down cmd-right");
    h.type_text("1");

    h.browse_to("beta");
    assert_eq!(h.active_name(), "beta.md");
    assert_eq!(h.markdown(), "beta");
    assert_eq!(
        h.wait_for_file("alpha.md", |text| text == "alpha1\n"),
        "alpha1\n"
    );
    h.keys("cmd-z");
    assert_eq!(h.markdown(), "beta", "undo reached into the note left");
    h.keys("cmd-down cmd-right");
    h.type_text("2");

    h.browse_to("alpha");
    assert_eq!(h.markdown(), "alpha1");
    h.keys("cmd-z");
    assert_eq!(h.markdown(), "alpha");
    h.save();
    assert_eq!(
        h.wait_for_file("alpha.md", |text| text == "alpha\n"),
        "alpha\n"
    );
    assert_eq!(
        h.wait_for_file("beta.md", |text| text == "beta2\n"),
        "beta2\n"
    );
}

// A note that Browse lists for what it says opens with that text selected,
// hidden syntax around it or not. A note listed by its title opens as before.
#[gpui::test]
fn a_note_found_by_its_text_opens_on_the_match(cx: &mut TestAppContext) {
    let mut h = open_with(
        cx,
        &[
            ("alpha.md", "alpha\n"),
            ("plan.md", "Plan\n\nfirst\n\nThe **Budget** is due.\n"),
        ],
        |_| {},
    );
    h.browse_to("alpha");
    h.browse_to("budget");
    assert_eq!(h.active_name(), "plan.md");
    h.type_text("cost");
    assert_eq!(h.markdown(), "Plan\n\nfirst\n\nThe **cost** is due.");

    h.browse_to("alpha");
    h.browse_to("plan");
    assert_eq!(h.active_name(), "plan.md");
    let selection = h.selection();
    assert!(selection.is_cursor(), "{selection:?}");
}

// A search that finds no note offers to make one. The words searched for are
// its first line, and typing goes on below them.
#[gpui::test]
fn a_search_that_finds_nothing_makes_a_note_of_that_name(cx: &mut TestAppContext) {
    let mut h = open_with(cx, &[("alpha.md", "alpha\n")], |_| {});
    h.browse_to("Meeting notes");
    h.type_text("agenda");
    assert_eq!(h.markdown(), "Meeting notes\n\nagenda");
    h.save();
    assert_eq!(
        h.wait_for_file("Meeting notes.md", |text| text.contains("agenda")),
        "Meeting notes\n\nagenda\n"
    );

    // A search that finds a note still opens it, and makes nothing.
    h.browse_to("alpha");
    assert_eq!(h.active_name(), "alpha.md");
    assert_eq!(h.files().len(), 2, "{:?}", h.files());

    // Return on an empty list with nothing asked for makes nothing either.
    h.keys("cmd-p");
    h.type_text("   ");
    h.keys("enter");
    assert_eq!(h.files().len(), 2, "{:?}", h.files());
}

// ⌘[ goes back through the notes the window showed and ⌘] forward again.
// Opening a note from Browse after going back ends what was ahead.
#[gpui::test]
fn the_window_goes_back_and_forward_through_the_notes_it_showed(cx: &mut TestAppContext) {
    let mut h = open_with(
        cx,
        &[
            ("alpha.md", "alpha\n"),
            ("beta.md", "beta\n"),
            ("gamma.md", "gamma\n"),
        ],
        |_| {},
    );
    h.browse_to("alpha");
    h.browse_to("beta");
    h.keys("cmd-[");
    h.wait_for_io();
    assert_eq!(h.active_name(), "alpha.md");
    h.keys("cmd-]");
    h.wait_for_io();
    assert_eq!(h.active_name(), "beta.md");
    h.keys("cmd-]");
    h.wait_for_io();
    assert_eq!(
        h.active_name(),
        "beta.md",
        "nothing is ahead of the newest note"
    );

    h.keys("cmd-[");
    h.wait_for_io();
    h.browse_to("gamma");
    h.keys("cmd-]");
    h.wait_for_io();
    assert_eq!(h.active_name(), "gamma.md");
    h.keys("cmd-[");
    h.wait_for_io();
    assert_eq!(h.active_name(), "alpha.md");
}

// ⌘D opens a copy of the note on screen, edits not yet saved included, and
// leaves the note it was made from as it was.
#[gpui::test]
fn duplicating_a_note_opens_a_copy_of_it(cx: &mut TestAppContext) {
    let mut h = open_with(cx, &[("alpha.md", "alpha\n")], |_| {});
    h.browse_to("alpha");
    h.keys("cmd-down cmd-right");
    h.type_text("1");
    let original = h.active_note().id;
    h.keys("cmd-d");
    h.wait_for_io();
    assert_ne!(h.active_note().id, original);
    assert_eq!(h.markdown(), "alpha1");
    h.keys("cmd-down cmd-right");
    h.type_text("2");
    h.save();
    assert_eq!(h.files().len(), 2, "{:?}", h.files());
    assert_eq!(
        h.wait_for_file("alpha.md", |text| text.contains('1')),
        "alpha1\n",
        "typing in the copy reached the note it was made from"
    );
    h.keys("cmd-[");
    h.wait_for_io();
    assert_eq!(h.active_note().id, original);
}
