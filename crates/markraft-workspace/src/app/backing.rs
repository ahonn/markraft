//! What differs between the two kinds of notes a workspace shows: files in a
//! Markdown folder, and records in a host's backend.
//!
//! A command asks one of the questions here, or matches on the kind where the two
//! do different work. A difference then has one name, and a third kind would have
//! to answer every question.
use crate::{storage::Note, vault::External};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Backing {
    /// Markdown files in a folder that the person chose. A window whose folder
    /// could not be opened is of this kind too: it is waiting for a folder.
    Folder,
    /// Records that a host keeps. A record has no file.
    Records,
}

impl Backing {
    /// Whether the person chooses where the notes are, and can change it.
    pub(super) fn has_folder(self) -> bool {
        self == Self::Folder
    }

    /// Whether a note without a path is stored all the same. A record is. A note
    /// in a folder gets its file with its first save.
    pub(super) fn stores_pathless_notes(self) -> bool {
        self == Self::Records
    }

    /// Whether storage keeps a note's title and pin beside its text, so that
    /// another writer can change them. A folder keeps them outside the files.
    pub(super) fn keeps_metadata(self) -> bool {
        self == Self::Records
    }
}

/// Whether taking `change` from storage would lose a title, key or pin that was
/// changed here: the local note differs both from the version the change was
/// made from and from the version it gives.
pub(super) fn metadata_conflict(local: &Note, change: &External) -> bool {
    let metadata = |note: &Note| {
        (
            note.title_override.clone(),
            note.logical_key.clone(),
            note.pinned,
        )
    };
    match change {
        External::Updated { previous, note } => previous.as_ref().is_some_and(|previous| {
            metadata(local) != metadata(previous) && metadata(local) != metadata(note)
        }),
        External::Removed(note) => {
            local.title_override != note.title_override || local.pinned != note.pinned
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::storage::Library;

    fn note() -> Note {
        Library::default().active_note().clone()
    }

    #[test]
    fn a_title_changed_here_is_not_lost_to_a_stored_version() {
        let before = note();
        let mut local = before.clone();
        local.title_override = Some("Mine".into());
        let mut stored = before.clone();
        stored.title_override = Some("Theirs".into());
        let update = |note: &Note| External::Updated {
            previous: Some(before.clone()),
            note: note.clone(),
        };
        assert!(metadata_conflict(&local, &update(&stored)));
        // The stored version would replace the local title even where storage
        // changed only the text.
        assert!(metadata_conflict(&local, &update(&before)));
        // Nothing was changed here: the stored title is taken.
        assert!(!metadata_conflict(&before, &update(&stored)));
        // Both sides made the same change.
        assert!(!metadata_conflict(&local, &update(&local)));
        // Nothing is known of the version the change was made from.
        assert!(!metadata_conflict(
            &local,
            &External::Updated {
                previous: None,
                note: stored,
            }
        ));
    }

    #[test]
    fn a_pin_or_a_title_changed_here_keeps_a_note_that_storage_removed() {
        let before = note();
        let mut pinned = before.clone();
        pinned.pinned = !before.pinned;
        assert!(metadata_conflict(
            &pinned,
            &External::Removed(before.clone())
        ));
        assert!(!metadata_conflict(
            &before,
            &External::Removed(before.clone())
        ));
    }
}
