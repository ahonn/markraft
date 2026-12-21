//! The notes this window has shown, in the order it showed them.
//!
//! Two stacks either side of the note on screen, as a browser keeps its pages:
//! going back moves the note on screen to the forward stack, and opening a note
//! any other way forgets what was ahead. A note that has since gone from the
//! library is stepped over rather than removed when it goes, so nothing has to
//! tell the history about a deletion.

/// Enough to retrace an afternoon of following links, and bounded so that a
/// window left open for weeks does not grow without end.
const LIMIT: usize = 100;

#[derive(Default)]
pub(super) struct History {
    current: Option<String>,
    back: Vec<String>,
    forward: Vec<String>,
}

impl History {
    /// The window now shows `id`. A note opened from anywhere but the history
    /// itself ends what was ahead of the one it replaces.
    pub(super) fn visit(&mut self, id: &str) {
        if self.current.as_deref() == Some(id) {
            return;
        }
        if let Some(previous) = self.current.replace(id.to_owned()) {
            self.back.push(previous);
            if self.back.len() > LIMIT {
                self.back.remove(0);
            }
        }
        self.forward.clear();
    }

    /// Whether a step that way would reach a note that `exists`.
    pub(super) fn can_step(&self, forward: bool, exists: impl Fn(&str) -> bool) -> bool {
        let stack = if forward { &self.forward } else { &self.back };
        stack.iter().any(|id| exists(id))
    }

    /// The nearest note that way that still `exists`, which becomes the note on
    /// screen. The ones stepped over are dropped.
    pub(super) fn step(&mut self, forward: bool, exists: impl Fn(&str) -> bool) -> Option<String> {
        let (from, to) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        while let Some(id) = from.pop() {
            if !exists(&id) {
                continue;
            }
            if let Some(previous) = self.current.replace(id.clone()) {
                to.push(previous);
            }
            return Some(id);
        }
        None
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{History, LIMIT};

    fn visited(ids: &[&str]) -> History {
        let mut history = History::default();
        for id in ids {
            history.visit(id);
        }
        history
    }

    #[test]
    fn back_and_forward_retrace_the_notes_in_order() {
        let mut history = visited(&["a", "b", "c"]);
        assert_eq!(history.step(false, |_| true).as_deref(), Some("b"));
        assert_eq!(history.step(false, |_| true).as_deref(), Some("a"));
        assert_eq!(history.step(false, |_| true), None);
        assert_eq!(history.step(true, |_| true).as_deref(), Some("b"));
        assert_eq!(history.step(true, |_| true).as_deref(), Some("c"));
        assert_eq!(history.step(true, |_| true), None);
    }

    #[test]
    fn opening_a_note_forgets_what_was_ahead() {
        let mut history = visited(&["a", "b", "c"]);
        history.step(false, |_| true);
        history.visit("d");
        assert!(!history.can_step(true, |_| true));
        assert_eq!(history.step(false, |_| true).as_deref(), Some("b"));
    }

    #[test]
    fn showing_the_same_note_again_is_not_a_visit() {
        let mut history = visited(&["a", "b"]);
        history.step(false, |_| true);
        history.visit("a");
        assert_eq!(history.step(true, |_| true).as_deref(), Some("b"));
    }

    #[test]
    fn a_note_that_is_gone_is_stepped_over() {
        let mut history = visited(&["a", "b", "c"]);
        assert!(history.can_step(false, |id| id != "b"));
        assert_eq!(history.step(false, |id| id != "b").as_deref(), Some("a"));
        assert!(!history.can_step(false, |_| true));
        assert!(!visited(&["a", "b"]).can_step(false, |id| id != "a"));
    }

    #[test]
    fn the_oldest_notes_are_forgotten_past_the_limit() {
        let ids: Vec<String> = (0..LIMIT + 5).map(|n| n.to_string()).collect();
        let mut history = History::default();
        for id in &ids {
            history.visit(id);
        }
        let mut steps = 0;
        while history.step(false, |_| true).is_some() {
            steps += 1;
        }
        assert_eq!(steps, LIMIT);
    }
}
