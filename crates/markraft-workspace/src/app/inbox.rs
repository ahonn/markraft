//! The inbox note in the window: opening it with an entry started, and taking that
//! entry out again when it is left with nothing written in it.
//!
//! What an entry looks like and where it goes is [`crate::inbox`]'s to say.

use super::*;
use crate::inbox::{self, Entry};
use crate::persistence::NewNote;
use std::path::Path;

/// The entry last started, until the note is left.
pub(super) struct StartedEntry {
    note: String,
    entry: Entry,
}

impl WorkspaceView {
    /// The inbox note's id, when the library has it.
    fn inbox_note(&self) -> Option<String> {
        let library = &self.notes.library;
        let Some(root) = &self.path else {
            return library
                .notes
                .iter()
                .find(|note| note.logical_key.as_deref() == Some(inbox::RECORD_KEY))
                .map(|note| note.id.clone());
        };
        let path = root.join(&library.workspace.inbox.path);
        let at = |matches: &dyn Fn(&Path) -> bool| {
            library
                .notes
                .iter()
                .find(|note| note.path.as_deref().is_some_and(matches))
                .map(|note| note.id.clone())
        };
        at(&|held| held == path).or_else(|| {
            // On most disks `Inbox.md` also opens `inbox.md`. Asked of the disk, since
            // on others they are two notes.
            let folded = path.to_string_lossy().to_lowercase();
            at(&|held| {
                held.to_string_lossy().to_lowercase() == folded
                    && matches!((held.canonicalize(), path.canonicalize()), (Ok(a), Ok(b)) if a == b)
            })
        })
    }

    /// The inbox shortcut: bring the inbox forward with an entry started, or put the
    /// window away when the inbox is already what it shows, so one key goes both ways.
    pub(super) fn toggle_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self
            .platform
            .as_ref()
            .is_none_or(|platform| platform.is_visible(window));
        if showing
            && window.is_window_active()
            && self.interaction.panel() == Panel::Editor
            && self.inbox_note().as_ref() == Some(&self.notes.library.active_id)
        {
            self.hide(window, cx);
            return;
        }
        self.show(window, cx);
        self.open_inbox(window, cx);
    }

    /// Open the inbox note with an entry started, making the note first when there is
    /// none. As with a daily note, one that another program makes first is the one
    /// opened.
    pub(super) fn open_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_reloading() {
            return;
        }
        if let Some(id) = self.inbox_note() {
            self.show_inbox(&id, window, cx);
            return;
        }
        if self.backing() == Backing::Records {
            let opening = self.settle_before_a_new_note(cx);
            let future = self
                .notes
                .persistence
                .as_ref()
                .unwrap()
                .create_record_async(markraft_notes::NewRecord {
                    markdown: String::new(),
                    title: Some(self.i18n.text("settings.inbox")),
                    logical_key: Some(inbox::RECORD_KEY.to_owned()),
                });
            self.run_io(future, window, cx, move |this, result, window, cx| {
                this.inbox_made(result, opening, window, cx);
            });
            return;
        }
        if self.path.is_none() {
            self.inform(Message::new("notice.folder-inbox"), cx);
            return;
        }
        let opening = self.settle_before_a_new_note(cx);
        let Some(persistence) = &self.notes.persistence else {
            self.inform(Message::new("notice.folder-inbox"), cx);
            return;
        };
        let future = persistence.create_note_async(NewNote {
            relative: self.notes.library.workspace.inbox.path.clone(),
            template: None,
            fill: Box::new(|_| String::new()),
        });
        self.run_io(future, window, cx, move |this, result, window, cx| {
            this.inbox_made(result.map(|created| created.note), opening, window, cx);
        });
    }

    fn inbox_made<E: Into<Message>>(
        &mut self,
        made: Result<crate::storage::Note, E>,
        opening: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match made {
            Ok(note) => {
                let id = self.adopt_created(note);
                if self.io.opening == opening {
                    self.show_inbox(&id, window, cx);
                }
                self.notes_changed(cx);
            }
            Err(error) => {
                self.feedback
                    .queue(Message::new("notice.inbox-failed").arg("error", error));
                cx.notify();
            }
        }
    }

    fn show_inbox(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.select_note(id, window, cx);
        if self.notes.library.active_id != id {
            return;
        }
        let settings = &self.notes.library.workspace.inbox;
        let text = settings.entry_at(
            chrono::Local::now().naive_local(),
            daily_notes::date_locale(),
        );
        let editor = self.editor().clone();
        let entry = inbox::insert(editor.read(cx).state().doc(), settings, &text);
        // A note that cannot be edited refuses the entry, and is shown as it is.
        if let Some(entry) = entry
            && editor.update(cx, |editor, cx| editor.dispatch([entry.edit()], cx))
        {
            self.inbox_entry = Some(StartedEntry {
                note: id.to_owned(),
                entry,
            });
        }
        // Even with the find bar open, which `select_note` leaves the keyboard to:
        // the entry is there to be typed in.
        self.focus_editor(window, cx);
    }

    /// The note is about to be left: an entry nothing was written in goes. Before the
    /// documents are synced, so that the save that follows no longer has it.
    pub(super) fn drop_empty_inbox_entry(&mut self, cx: &mut Context<Self>) {
        let Some(started) = self.inbox_entry.take() else {
            return;
        };
        if self.is_reloading() || started.note != self.notes.library.active_id {
            return;
        }
        self.editor().clone().update(cx, |editor, cx| {
            if let Some(removal) = started.entry.removal(editor.state().doc()) {
                editor.dispatch([removal], cx);
            }
        });
    }

    #[cfg(test)]
    #[cfg_attr(coverage_nightly, coverage(off))]
    pub(crate) fn test_set_inbox(&mut self, change: impl FnOnce(&mut inbox::InboxSettings)) {
        change(&mut self.notes.library.workspace.inbox);
    }

    #[cfg(test)]
    #[cfg_attr(coverage_nightly, coverage(off))]
    pub(crate) fn test_toggle_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_inbox(window, cx);
    }
}
