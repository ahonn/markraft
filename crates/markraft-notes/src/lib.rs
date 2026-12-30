//! Headless Markdown notes and persistence, independent of GPUI and application windows.
//! [`NotesLibrary`] is the integration API. The store and the storage worker
//! behind it are the Markraft workspace's and application's to drive.
//! What they use of those is named in `internals`, only with the
//! `unstable-internals` feature, and carries no compatibility promise.

pub mod backend;
#[cfg(any(test, feature = "conformance"))]
pub mod conformance;
mod directory;
mod engine;
pub use backend::*;
pub use engine::{NewRecord, NoteSaveOutcome, NotesSession};
pub mod daily;
pub mod doc;
pub mod inbox;
mod library;
pub mod locale;
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod memory;
mod platform;
// These four modules are private in every build. The workspace and the
// application reach what they need of them through `internals`, which names
// each item. With the feature on, the compiler therefore reports an item that
// nothing uses. Without it, what only they call reads as unused.
#[cfg_attr(not(feature = "unstable-internals"), allow(dead_code))]
mod fs;
#[cfg(feature = "unstable-internals")]
#[doc(hidden)]
pub mod internals;
#[cfg_attr(not(feature = "unstable-internals"), allow(dead_code))]
mod persistence;
#[cfg_attr(not(feature = "unstable-internals"), allow(dead_code))]
mod storage;
#[cfg_attr(not(feature = "unstable-internals"), allow(dead_code))]
mod vault;
pub use fs::StoreError;
pub use library::*;
pub use storage::{
    AttachmentPolicy, BulletMarker, CodeFence, EditorFont, EditorPreferences, EmphasisMarker,
    HardBreakStyle, ImageNaming, LineHeight, LineWidth, NoteNaming, OrderedDelimiter,
    ParagraphSpacing, TabKey, TextCheckingPreferences, TextCheckingSetting, WorkspaceSettings,
};
