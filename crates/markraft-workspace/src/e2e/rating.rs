//! The request for a store rating, with a store that counts what it is asked.

use super::harness::{Harness, open_over};
use crate::app::Services;
use crate::settings::Settings;
use crate::updater::UpdateServices;
use gpui::TestAppContext;
use std::{cell::Cell, rc::Rc};

/// A copy that a store distributes. `0` counts the requests for a rating.
struct Store(Rc<Cell<u32>>);

impl UpdateServices for Store {
    fn review_page(&self) -> Option<&'static str> {
        Some("store://review")
    }
    fn request_rating(&self) {
        self.0.set(self.0.get() + 1);
    }
}

fn services(updater: impl UpdateServices + 'static) -> Services {
    Services::Standalone {
        platform: None,
        updater: Box::new(updater),
        instance: Box::new(crate::instance::NoRequests),
    }
}

/// The settings file as the next launch reads it, once it satisfies `ready`,
/// or what it last held when the wait ran out.
fn settings(h: &mut Harness<'_>, ready: impl Fn(&str) -> bool) -> String {
    let path = h.root().join("settings.json");
    let mut text = String::new();
    h.wait_until(|_| {
        text = Settings::read(&path)
            .ok()
            .and_then(|settings| serde_json::to_string(&settings).ok())
            .unwrap_or_default();
        ready(&text)
    });
    text
}

// One save and one day short of enough use: nothing is asked. The save that
// follows, on a later day, makes the rating due, and it is asked for when the
// person next finds a note, once for this version.
#[gpui::test]
fn a_rating_is_asked_for_once_after_enough_use(cx: &mut TestAppContext) {
    let asked = Rc::new(Cell::new(0));
    let mut h = open_over(
        cx,
        &[("alpha.md", "alpha\n"), ("beta.md", "beta\n")],
        Some(r#"{"usage":{"saves":9,"days":4,"last_day":1}}"#),
        |_| {},
        services(Store(asked.clone())),
    );
    h.browse_to("beta");
    assert_eq!(asked.get(), 0, "not enough use yet");

    h.type_text("x");
    h.save();
    assert_eq!(asked.get(), 0, "a save is not the moment to ask");
    h.browse_to("alpha");
    assert_eq!(asked.get(), 1);
    h.browse_to("beta");
    assert_eq!(asked.get(), 1, "a version asks once");

    // The next launch reads that this version has asked.
    let again = Rc::new(Cell::new(0));
    let asked_by_a_version = |text: &str| text.contains(r#""rating_asked":""#);
    let text = settings(&mut h, asked_by_a_version);
    assert!(asked_by_a_version(&text), "{text}");
    drop(h);
    let mut h = open_over(
        cx,
        &[("alpha.md", "alpha\n"), ("beta.md", "beta\n")],
        Some(&text),
        |_| {},
        services(Store(again.clone())),
    );
    h.browse_to("beta");
    assert_eq!(again.get(), 0);
}

// A copy that no store distributes counts nothing and never asks.
#[gpui::test]
fn a_copy_without_a_store_counts_nothing(cx: &mut TestAppContext) {
    let mut h = open_over(
        cx,
        &[("alpha.md", "alpha\n")],
        None,
        |_| {},
        Services::headless(),
    );
    h.type_text("x");
    h.save();
    // A change that is written, so that the file is known to be current.
    h.set_preference(crate::settings::Pref::VimMode(true));
    let text = settings(&mut h, |text| text.contains(r#""vim_mode":true"#));
    assert!(text.contains(r#""vim_mode":true"#), "{text}");
    assert!(!text.contains("usage"), "{text}");
}
