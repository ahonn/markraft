//! One vocabulary for the chrome. Every floating surface takes its radius, border and
//! shadow from here, every keycap is the same part, and every list row is the same
//! height, so the panels, the menus and the tooltips read as one set of components.

use super::*;

/// A keycap, as the editor's completion menu draws it.
const KEYCAP_WIDTH: Pixels = px(17.);
const KEYCAP_HEIGHT: Pixels = px(18.);
const KEYCAP_RADIUS: Pixels = px(5.);

/// The keys of a shortcut hint. It takes the colours rather than the app, so the
/// tooltip view, which owns no palette, draws the same caps as the panels.
///
/// Mac labels are one glyph per key (`⌘N`). Windows labels name the key
/// (`Ctrl+N`), so those split on `+` and each cap grows to fit the word.
pub(super) fn keycaps(hint: &str, chrome: Chrome) -> Div {
    let keys: Vec<String> = if hint.contains('+') {
        hint.split('+')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect()
    } else {
        hint.chars().map(|key| key.to_string()).collect()
    };
    div()
        .flex()
        .gap(px(3.))
        .children(keys.into_iter().map(move |key| {
            let wide = key.chars().count() > 1;
            let mut cap = div()
                .h(KEYCAP_HEIGHT)
                .flex()
                .items_center()
                .justify_center()
                .rounded(KEYCAP_RADIUS)
                .bg(chrome.keycap)
                .border_1()
                .border_color(chrome.border)
                .text_size(px(11.))
                .text_color(chrome.muted);
            cap = if wide {
                cap.min_w(KEYCAP_WIDTH).px(px(4.))
            } else {
                cap.w(KEYCAP_WIDTH)
            };
            cap.child(key)
        }))
}

/// Reduced motion keeps a spring's end states and drops the travel between them.
pub(in crate::app) fn playback(reduce_motion: bool) -> SpringPlayback {
    if reduce_motion {
        SpringPlayback::Completed
    } else {
        SpringPlayback::Running
    }
}

/// The right padding of a list that scrolls `handle` and pads its rows by `padding`:
/// room for the thumb while the list overflows, so the thumb covers no row.
pub(super) fn thumb_lane(padding: Pixels, handle: &ScrollHandle) -> Pixels {
    padding.max(Scrollbar::lane(handle))
}

impl WorkspaceView {
    /// The one shadow a floating surface casts, so a menu and a panel sit at the same
    /// height above the note.
    pub(super) fn popover_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: self.look.chrome.shadow,
            offset: point(px(0.), px(6.)),
            blur_radius: px(24.),
            spread_radius: px(0.),
            inset: false,
        }]
    }

    /// Fill the rest of a panel with `contents`, which scrolls `handle`, and show how
    /// much of it is on screen.
    pub(super) fn scroll_area(
        &self,
        id: &'static str,
        contents: Stateful<Div>,
        handle: &ScrollHandle,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(contents.flex_1().min_h_0())
            .child(self.scrollbar(id, handle))
    }

    /// The scrollbar of a scroller that tracks `handle`. It goes after that scroller,
    /// in the same parent.
    pub(super) fn scrollbar(&self, id: &'static str, handle: &ScrollHandle) -> Scrollbar {
        Scrollbar::new(id, handle, self.look.chrome.scrollbar)
    }
}
