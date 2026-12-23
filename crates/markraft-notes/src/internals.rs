//! What the Markraft workspace and application use of this crate beyond its
//! public interface. Nothing named here carries a compatibility promise.
//!
//! Each item is named, so an item that neither of them uses any more is one the
//! compiler reports.
pub use crate::platform::local_utc_offset;

pub mod fs {
    pub use crate::fs::{
        StoreError, atomic_write, atomic_write_shared, describe, faults, file_label,
        same_regular_file,
    };
}

pub mod persistence {
    pub use crate::persistence::{Event, NewNote, Pending, Persistence, Saved};
}

pub mod storage {
    pub use crate::storage::{
        AttachmentPolicy, BulletMarker, CodeFence, EditorFont, EditorPreferences, EmphasisMarker,
        HardBreakStyle, ImageNaming, Library, LineHeight, LineWidth, Note, NoteNaming,
        OrderedDelimiter, ParagraphSpacing, TabKey, TextCheckingPreferences, TextCheckingSetting,
        conflict_kept, conflicts_kept, default_notes_folder, ensure_notes_folder,
        notes_folder_matches, resolve_notes_folder, timestamp, user_home,
    };
}

pub mod vault {
    pub use crate::vault::{External, Store, civil, safe_relative, safe_stem};
}
