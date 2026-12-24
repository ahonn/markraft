use super::super::{FormatMenu, Intent};
use crate::e2e::harness::open_with;
use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};

#[gpui::test]
fn hidden_count_keeps_its_mode_and_toolbar_controls_in_a_narrow_window(cx: &mut TestAppContext) {
    use crate::settings::Pref;
    use gpui::{px, size};

    let mut h = open_with(cx, &[("count.md", "First word\n\nLast word")], |_| {});
    let window = h.cx.update(|window, _| window.window_handle());
    h.cx.simulate_window_resize(window, size(px(360.), px(300.)));
    h.cx.run_until_parked();
    let count = h.cx.debug_bounds("word-count").expect("visible by default");
    h.cx.simulate_click(count.center(), Default::default());
    h.cx.run_until_parked();
    assert!(h.app.update(h.cx, |app, _| app.toolbar.counts_words()));
    let toggle = h.cx.debug_bounds("format-toolbar-toggle").unwrap();
    assert!(toggle.left() >= px(0.) && toggle.right() <= px(360.));

    h.set_preference(Pref::ShowWordCount(false));
    assert!(h.cx.debug_bounds("word-count").is_none());
    assert_eq!(h.cx.debug_bounds("format-toolbar-toggle"), Some(toggle));
    h.cx.simulate_click(toggle.center(), Default::default());
    h.cx.run_until_parked();
    assert!(h.app.update(h.cx, |app, _| app.toolbar.shown()));
    assert!(h.cx.debug_bounds("word-count").is_none());

    h.set_preference(Pref::ShowWordCount(true));
    assert!(
        h.cx.debug_bounds("word-count").is_none(),
        "the toolbar owns the center while open"
    );
    h.cx.simulate_click(toggle.center(), Default::default());
    h.cx.run_until_parked();
    assert!(!h.app.update(h.cx, |app, _| app.toolbar.shown()));
    assert!(h.app.update(h.cx, |app, _| app.toolbar.counts_words()));
    let restored = h.cx.debug_bounds("word-count").unwrap();
    assert!(restored.left() >= px(0.) && restored.right() < toggle.left());
}

#[gpui::test]
fn hidden_count_preference_survives_saving_and_reopening(cx: &mut TestAppContext) {
    use crate::settings::Pref;

    let saved = {
        let mut h = open_with(cx, &[("count.md", "A note")], |_| {});
        h.set_preference(Pref::ShowWordCount(false));
        let saved = h
            .saved_preferences(|p| !p.editor.show_word_count)
            .expect("saved preferences");
        assert!(!saved.editor.show_word_count);
        saved
    };
    let h = open_with(cx, &[("count.md", "A note")], |p| *p = saved);
    assert!(h.cx.debug_bounds("word-count").is_none());
    assert!(h.cx.debug_bounds("format-toolbar-toggle").is_some());
}

#[gpui::test]
fn repeated_count_clicks_preserve_the_note_selection(cx: &mut TestAppContext) {
    let mut h = open_with(cx, &[("count.md", "First word\n\nLast word")], |_| {});

    for (anchor, head) in [(1, 1), (6, 1)] {
        h.select(anchor, head);
        let selection = h.selection();
        for click_count in 1..=3 {
            let position =
                h.cx.debug_bounds("word-count")
                    .expect("the rendered count button")
                    .center();
            let counted_words = h.app.update(h.cx, |app, _| app.toolbar.counts_words());

            h.cx.simulate_event(MouseDownEvent {
                position,
                button: MouseButton::Left,
                modifiers: Default::default(),
                click_count,
                first_mouse: false,
            });
            h.cx.run_until_parked();
            assert_eq!(
                h.selection(),
                selection,
                "count press {click_count} must preserve the note selection"
            );

            h.cx.simulate_event(MouseUpEvent {
                position,
                button: MouseButton::Left,
                modifiers: Default::default(),
                click_count,
            });
            h.cx.run_until_parked();
            assert_eq!(
                h.selection(),
                selection,
                "count click {click_count} must preserve the note selection"
            );
            assert_eq!(
                h.app.update(h.cx, |app, _| app.toolbar.counts_words()),
                !counted_words,
                "count click {click_count} must still switch the count mode"
            );
        }
    }
}

#[gpui::test]
fn the_wheel_lights_the_row_it_brings_under_a_resting_pointer(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, point, px};

    let notes: Vec<(String, String)> = (0..20)
        .map(|n| (format!("{n:02}.md"), format!("Note {n:02}")))
        .collect();
    let notes: Vec<(&str, &str)> = notes
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let mut h = open_with(cx, &notes, |_| {});
    h.keys("cmd-p");
    let list = h
        .app
        .update(h.cx, |app, _| app.picker.browse_scroll().clone());
    // The lit row, and where it is on screen: a row's bounds are those of the list at
    // rest, before its scroll.
    let lit = |h: &mut crate::e2e::harness::Harness| {
        let row = h.app.update(h.cx, |app, _| app.picker.row());
        let mut bounds = list.bounds_for_item(row).expect("the lit row is drawn");
        bounds.origin += list.offset();
        (row, bounds)
    };

    let pointer = point(list.bounds().center().x, list.bounds().top() + px(80.));
    h.cx.simulate_mouse_move(pointer, None, Default::default());
    h.cx.run_until_parked();
    let (before, bounds) = lit(&mut h);
    assert!(bounds.contains(&pointer));

    // The pointer rests while the list moves three rows under it.
    h.cx.simulate_event(ScrollEvent {
        position: pointer,
        delta: ScrollDelta::Pixels(point(px(0.), px(-174.))),
        ..Default::default()
    });
    h.cx.run_until_parked();
    let (after, bounds) = lit(&mut h);
    assert_eq!(after, before + 3);
    assert!(bounds.contains(&pointer));
}

// The toolbar is a view the user keeps, not something Escape puts away: with it
// up, one Escape hides the window, and the toolbar is still there on return.
#[gpui::test]
fn escape_hides_the_window_and_leaves_the_toolbar_up(cx: &mut TestAppContext) {
    use std::cell::Cell;
    use std::rc::Rc;

    let mut h = open_with(cx, &[("note.md", "A note")], |_| {});
    let hidden = Rc::new(Cell::new(0));
    let seen = hidden.clone();
    let app = h.app.clone();
    h.cx.update(|_, cx| {
        cx.subscribe(&app, move |_, event: &crate::host::WorkspaceEvent, _| {
            if matches!(event, crate::host::WorkspaceEvent::HideRequested) {
                seen.set(seen.get() + 1);
            }
        })
        .detach()
    });
    let toggle = h.cx.debug_bounds("format-toolbar-toggle").unwrap();
    h.cx.simulate_click(toggle.center(), Default::default());
    h.cx.run_until_parked();
    assert!(h.app.update(h.cx, |app, _| app.toolbar.shown()));

    h.keys("escape");
    assert_eq!(hidden.get(), 1, "one Escape hides the window");
    assert!(h.app.update(h.cx, |app, _| app.toolbar.shown()));
}

// "No List" is not the paragraph command: the line in a list item is already a
// paragraph, so that command left the list as it was.
#[gpui::test]
fn no_list_in_the_list_menu_takes_the_item_out_of_its_list(cx: &mut TestAppContext) {
    for source in ["- one\n- two", "1. one\n2. two", "- [ ] one\n- [ ] two"] {
        let mut h = open_with(cx, &[("list.md", source)], |_| {});
        h.select(3, 3);
        h.app.update_in(h.cx, |app, window, cx| {
            app.intent(Intent::FormatMenu(FormatMenu::List), window, cx)
        });
        h.cx.run_until_parked();
        // The first row of the open menu, run as a click on it runs it.
        h.app.update_in(h.cx, |app, window, cx| {
            let (label, _, intent, _) = app.format_items(cx).remove(0);
            assert_eq!(label.to_string(), "No List");
            app.intent(intent, window, cx)
        });
        h.cx.run_until_parked();

        let markdown = h.markdown();
        assert!(
            markdown.starts_with("one\n\n"),
            "{source:?} became {markdown:?}"
        );
    }
}
