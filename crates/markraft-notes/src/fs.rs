//! The filesystem primitives the store and the settings file share: atomic and
//! no-replace writes, the Trash, metadata copying, and the sentence an
//! `io::Error` becomes for the person reading it.
//!
//! Nothing here knows what a note or a setting is; both `vault` and `storage`
//! are built on it, and neither on the other. [`StoreError`] is what every
//! failure below the application is reported as.

use crate::locale::Message;
use std::{
    fmt,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Why the store, the settings file or the instance lock could not do what
/// was asked. The application renders [`Self::message`] in its current language;
/// [`fmt::Display`] keeps diagnostics and logs in English. A caller that needs
/// to distinguish a lock from a full disk, or several failures from one, reads
/// the variant.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StoreError {
    /// A host-owned backend rejected or could not persist an operation.
    Backend(crate::BackendError),
    /// The operating system refused something at `path`. `detail` is its own
    /// report, kept for the log and for the last-resort sentence.
    Io {
        path: PathBuf,
        kind: io::ErrorKind,
        detail: String,
    },
    /// Another Markraft holds what this one needs: the folder's lock, or the
    /// running instance that should have answered.
    Locked(Message),
    /// A state file the store keeps could not be read as what it should hold.
    Json { path: PathBuf, detail: Message },
    /// A refusal the store made itself: a name it cannot file under, a path
    /// outside the folder, a library or preferences it will not write.
    Invalid(Message),
    /// The save worker is gone or did not answer in time.
    Worker(Message),
    /// Disk won: these notes, by title, kept the disk version and their local
    /// edits were written beside the file as conflicted copies. Not a failure
    /// of the store, but not a save of what the caller handed it either, so a
    /// caller must not take the note as saved.
    Conflict(Vec<Message>),
    /// Several failures from one save, reported together.
    Several(Vec<StoreError>),
}

impl StoreError {
    /// One error from a save's worth of them: the error itself when there was
    /// one, all of them otherwise.
    pub fn several(mut errors: Vec<StoreError>) -> StoreError {
        if errors.len() == 1 {
            errors.remove(0)
        } else {
            StoreError::Several(errors)
        }
    }
}

impl StoreError {
    pub fn message(&self) -> Message {
        match self {
            Self::Backend(error) => Message::from(error.to_string()),
            Self::Io { path, kind, detail } => message(path, *kind, detail),
            Self::Locked(text) | Self::Invalid(text) | Self::Worker(text) => text.clone(),
            Self::Json { detail, .. } => {
                Message::new("error.saved-state").arg("detail", detail.clone())
            }
            Self::Conflict(titles) => Message::join(
                titles
                    .iter()
                    .map(|title| Message::new("error.conflict-note").arg("title", title.clone()))
                    .collect(),
                "\n",
            ),
            Self::Several(errors) => {
                Message::join(errors.iter().map(Self::message).collect(), "\n")
            }
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message().fmt(f)
    }
}

impl From<Message> for StoreError {
    fn from(message: Message) -> Self {
        Self::Invalid(message)
    }
}

impl From<&StoreError> for Message {
    fn from(error: &StoreError) -> Self {
        error.message()
    }
}

impl From<StoreError> for Message {
    fn from(error: StoreError) -> Self {
        error.message()
    }
}

impl std::error::Error for StoreError {}

/// External diagnostic text. Application-owned sentences use [`Message`] keys.
impl From<String> for StoreError {
    fn from(text: String) -> StoreError {
        StoreError::Invalid(text.into())
    }
}

impl From<&str> for StoreError {
    fn from(text: &str) -> StoreError {
        StoreError::Invalid(text.into())
    }
}

#[doc(hidden)]
pub fn same_regular_file(left: &Path, right: &Path) -> bool {
    match (file_identity(left), file_identity(right)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Device and inode, or the Windows volume and file index, for a regular file
/// that is not a hard link. `None` when the path is missing or is not that file.
fn file_identity(path: &Path) -> Option<(u64, u64)> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.file_type().is_file() || link_count(path)? != 1 {
        return None;
    }
    file_index(path)
}

#[cfg(unix)]
fn link_count(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    fs::symlink_metadata(path)
        .ok()
        .map(|metadata| metadata.nlink())
}

#[cfg(unix)]
fn file_index(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::symlink_metadata(path).ok()?;
    Some((metadata.dev(), metadata.ino()))
}

#[cfg(windows)]
fn open_for_identity(path: &Path) -> Option<File> {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()
}

#[cfg(windows)]
fn link_count(path: &Path) -> Option<u64> {
    windows_file_info(path).map(|info| u64::from(info.nNumberOfLinks))
}

#[cfg(windows)]
fn file_index(path: &Path) -> Option<(u64, u64)> {
    let info = windows_file_info(path)?;
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Some((u64::from(info.dwVolumeSerialNumber), index))
}

#[cfg(windows)]
fn windows_file_info(
    path: &Path,
) -> Option<windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::GetFileInformationByHandle;
    let file = open_for_identity(path)?;
    let mut info = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    (ok != 0).then_some(info)
}

#[cfg(not(any(unix, windows)))]
fn link_count(_path: &Path) -> Option<u64> {
    Some(1)
}

#[cfg(not(any(unix, windows)))]
fn file_index(_path: &Path) -> Option<(u64, u64)> {
    None
}

/// How many names refer to this file. A note with more than one is left read-only.
#[doc(hidden)]
pub fn hard_link_count(path: &Path) -> Option<u64> {
    link_count(path)
}
/// Rename `from` to `to` without ever replacing a file already there. Checking first
/// and renaming after would leave a moment for another program to put a file at `to`,
/// and that file would be lost, so the refusal is the file system's own.
#[doc(hidden)]
pub fn move_without_replacing(from: &Path, to: &Path) -> Result<(), StoreError> {
    let occupied = || {
        Message::new("error.rename-exists")
            .arg(
                "name",
                to.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            )
            .into()
    };
    // A name that differs only in case is the same file on a file system that does
    // not keep case, and renaming a file over itself replaces nothing.
    if same_regular_file(from, to) {
        return fs::rename(from, to).map_err(|e| describe(from, &e));
    }
    #[cfg(target_os = "macos")]
    {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let path = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|e| e.to_string());
        let (source, target) = (path(from)?, path(to)?);
        // SAFETY: both arguments are NUL-terminated strings that outlive the call.
        if unsafe { libc::renamex_np(source.as_ptr(), target.as_ptr(), libc::RENAME_EXCL) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::EEXIST) => return Err(occupied()),
            // A volume that cannot promise exclusivity falls through to the check below.
            Some(libc::ENOTSUP) => {}
            _ => return Err(describe(from, &error)),
        }
    }
    #[cfg(windows)]
    {
        windows_rename_exclusive(from, to).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                occupied()
            } else {
                describe(from, &error)
            }
        })
    }
    #[cfg(not(windows))]
    {
        if fs::symlink_metadata(to).is_ok() {
            return Err(occupied());
        }
        fs::rename(from, to).map_err(|e| describe(from, &e))
    }
}

#[cfg(windows)]
fn windows_rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let source = wide(from);
    let target = wide(to);
    // Without MOVEFILE_REPLACE_EXISTING, an occupied name fails instead of replacing it.
    let moved = unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), MOVEFILE_WRITE_THROUGH) };
    if moved != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
/// Moves a file into the system Trash. Returns the Trash location when the platform
/// reports one; callers do not restore from it.
///
/// A test build moves the file to a folder of its own instead. A test run then leaves
/// nothing in the developer's Trash, and does not wait for the system.
#[doc(hidden)]
pub fn move_to_trash(path: &Path) -> Result<Option<PathBuf>, StoreError> {
    #[cfg(any(test, feature = "test-support"))]
    return stand_in_trash::receive(path);
    #[cfg(not(any(test, feature = "test-support")))]
    system_trash(path)
}
#[cfg(target_os = "macos")]
#[cfg_attr(feature = "test-support", allow(dead_code))]
fn system_trash(path: &Path) -> Result<Option<PathBuf>, StoreError> {
    use objc2::rc::Retained;
    use objc2_foundation::{NSFileManager, NSURL};
    let url = NSURL::fileURLWithPath(&objc2_foundation::NSString::from_str(
        &path.to_string_lossy(),
    ));
    let manager = NSFileManager::defaultManager();
    let mut result: Option<Retained<NSURL>> = None;
    manager
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut result))
        .map_err(|e| e.to_string())?;
    // Where it landed, for the window to reveal. The platform does not always say,
    // and a file that went without an address went all the same.
    Ok(result
        .and_then(|url| url.path())
        .map(|path| PathBuf::from(path.to_string())))
}
#[cfg(windows)]
#[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
fn system_trash(path: &Path) -> Result<Option<PathBuf>, StoreError> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW,
    };
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: wide.as_mut_ptr(),
        pTo: std::ptr::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let status = unsafe { SHFileOperationW(&mut operation) };
    if status != 0 || operation.fAnyOperationsAborted != 0 {
        return Err(describe(
            path,
            &io::Error::other(format!("recycle failed ({status})")),
        ));
    }
    // The shell does not report the recycled path.
    Ok(None)
}

#[cfg(not(any(target_os = "macos", windows)))]
#[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
fn system_trash(_path: &Path) -> Result<Option<PathBuf>, StoreError> {
    Err(Message::new("error.trash-unavailable").into())
}
/// The Trash of a test build: one folder for the process, outside every notes folder.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(coverage_nightly, coverage(off))]
mod stand_in_trash {
    use super::{StoreError, describe};
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::{
            OnceLock,
            atomic::{AtomicUsize, Ordering},
        },
    };

    static FOLDER: OnceLock<tempfile::TempDir> = OnceLock::new();
    static RECEIVED: AtomicUsize = AtomicUsize::new(0);

    pub(super) fn receive(path: &Path) -> Result<Option<PathBuf>, StoreError> {
        let folder = FOLDER.get_or_init(|| tempfile::tempdir().expect("a stand-in Trash"));
        // Two files of one name can lie in a Trash, so each gets a name of its own.
        let name = format!(
            "{}-{}",
            RECEIVED.fetch_add(1, Ordering::Relaxed),
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        let landed = folder.path().join(name);
        fs::rename(path, &landed).map_err(|e| describe(path, &e))?;
        Ok(Some(landed))
    }
}
/// The permissions a new file in `folder` should have: the folder's own, without the
/// execute bits a Markdown file has no use for.
#[cfg(unix)]
#[doc(hidden)]
pub fn inherit_folder_mode(folder: &Path, file: &Path) -> Result<(), StoreError> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(folder)
        .map_err(|e| describe(folder, &e))?
        .permissions()
        .mode()
        & 0o666;
    fs::set_permissions(file, fs::Permissions::from_mode(mode)).map_err(|e| describe(file, &e))
}
#[cfg(not(unix))]
#[doc(hidden)]
pub fn inherit_folder_mode(_folder: &Path, _file: &Path) -> Result<(), StoreError> {
    Ok(())
}
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub fn copy_metadata(from: &Path, to: &Path) -> Result<(), StoreError> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    unsafe extern "C" {
        fn copyfile(
            from: *const std::ffi::c_char,
            to: *const std::ffi::c_char,
            state: *mut std::ffi::c_void,
            flags: u32,
        ) -> i32;
    }
    let source = CString::new(from.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let target = CString::new(to.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // COPYFILE_ACL | COPYFILE_STAT | COPYFILE_XATTR, without copying file data.
    if unsafe { copyfile(source.as_ptr(), target.as_ptr(), std::ptr::null_mut(), 7) } != 0 {
        return Err(describe(from, &io::Error::last_os_error()));
    }
    Ok(())
}
#[cfg(not(target_os = "macos"))]
#[doc(hidden)]
pub fn copy_metadata(from: &Path, to: &Path) -> Result<(), StoreError> {
    fs::set_permissions(
        to,
        fs::metadata(from)
            .map_err(|e| describe(from, &e))?
            .permissions(),
    )
    .map_err(|e| describe(to, &e))
}
/// The one place where a file-system failure becomes something a person can act
/// on. An `io::Error` reads as the operating system's own report of a system
/// call — the kind of sentence that belongs in a log, not in a window — so the
/// raw text is printed for a bug report and reaches the interface only inside
/// the parentheses of the last resort, through [`StoreError::Io`]'s `Display`.
#[doc(hidden)]
pub fn describe(path: &Path, error: &io::Error) -> StoreError {
    log::warn!("{}: {error} ({:?})", path.display(), error.kind());
    StoreError::Io {
        path: path.to_owned(),
        kind: error.kind(),
        detail: error.to_string(),
    }
}

/// The sentence a person reads for an [`StoreError::Io`], separated so it can
/// be tested without the log.
fn message(path: &Path, kind: io::ErrorKind, detail: &str) -> Message {
    let message = match kind {
        io::ErrorKind::NotFound => Message::new("error.file-missing"),
        io::ErrorKind::PermissionDenied => Message::new("error.file-permission"),
        io::ErrorKind::AlreadyExists => Message::new("error.file-exists"),
        io::ErrorKind::InvalidFilename => Message::new("error.file-invalid-name"),
        io::ErrorKind::StorageFull => Message::new("error.disk-full"),
        io::ErrorKind::ReadOnlyFilesystem => Message::new("error.disk-read-only"),
        io::ErrorKind::TimedOut => Message::new("error.file-timeout"),
        _ => Message::new("error.file-unavailable").arg("detail", detail.to_owned()),
    };
    message.arg("name", file_label(path))
}

/// A file or folder as the user knows it. The whole path belongs in the log; in
/// a message it would bury the sentence.
#[doc(hidden)]
pub fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[doc(hidden)]
pub fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[doc(hidden)]
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    write_through_temporary(path, bytes, &tempfile::Builder::new())
}

/// [`atomic_write`] for a file that is the person's own rather than the
/// store's, such as an export: a file it replaces keeps its permissions, and a
/// new one gets the ones any app's new file gets (the process umask applied
/// to read-write for all), where a temporary file is private to its owner.
///
/// A symbolic link is followed, so the file it points at is replaced and the
/// link kept. A file with other hard links is replaced by a new one under its
/// name, and the others keep the old contents; extended attributes and ACLs
/// are not carried over.
#[doc(hidden)]
pub fn atomic_write_shared(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let linked = fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink());
    let resolved = if linked {
        fs::canonicalize(path).map_err(|error| describe(path, &error))?
    } else {
        path.to_owned()
    };
    let path = resolved.as_path();
    let replaced = fs::metadata(path)
        .ok()
        .map(|metadata| metadata.permissions());
    let temporary = tempfile::Builder::new();
    #[cfg(unix)]
    let mut temporary = temporary;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temporary.permissions(fs::Permissions::from_mode(0o666));
    }
    write_through_temporary(path, bytes, &temporary)?;
    match replaced {
        Some(permissions) => {
            fs::set_permissions(path, permissions).map_err(|error| describe(path, &error))
        }
        None => Ok(()),
    }
}

/// Write `bytes` to a temporary file `temporary` makes beside `path`, then
/// rename it over `path`, so a reader sees the old file or the new one whole.
fn write_through_temporary(
    path: &Path,
    bytes: &[u8],
    temporary: &tempfile::Builder<'_, '_>,
) -> Result<(), StoreError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| describe(parent, &error))?;
    faults::check(path, faults::Stage::Create).map_err(|error| describe(parent, &error))?;
    let mut output = temporary
        .tempfile_in(parent)
        .map_err(|error| describe(parent, &error))?;
    faults::check(path, faults::Stage::Write)
        .and_then(|_| output.write_all(bytes))
        .and_then(|_| output.as_file().sync_all())
        .map_err(|error| describe(path, &error))?;
    faults::check(path, faults::Stage::Persist).map_err(|error| describe(path, &error))?;
    output
        .persist(path)
        .map_err(|error| describe(path, &error.error))?;
    sync_directory(parent)?;
    Ok(())
}

/// Persist a directory entry after a rename. Windows does not open a directory
/// as a file, and the rename itself is the durable step there.
#[doc(hidden)]
pub fn sync_directory(parent: &Path) -> Result<(), StoreError> {
    #[cfg(windows)]
    {
        let _ = parent;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|error| describe(parent, &error))
    }
}

/// Where a write can be made to fail in tests: the disk filling up or a rename
/// being refused cannot be staged on a real disk on demand. Outside tests every
/// check passes.
#[doc(hidden)]
pub mod faults {
    /// A step of a write through a temporary file.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[doc(hidden)]
    pub enum Stage {
        /// Creating the temporary file beside the target.
        Create,
        /// Writing and syncing its bytes.
        Write,
        /// Renaming it over the target.
        Persist,
    }

    #[cfg(not(any(test, feature = "test-support")))]
    #[inline(always)]
    #[doc(hidden)]
    pub fn check(_path: &std::path::Path, _stage: Stage) -> std::io::Result<()> {
        Ok(())
    }

    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub use injected::{check, inject};

    /// Faults are kept by folder rather than by thread: the vault writes from a
    /// thread of its own, and tests over other folders run beside each other.
    #[cfg(any(test, feature = "test-support"))]
    #[cfg_attr(coverage_nightly, coverage(off))]
    mod injected {
        use super::Stage;
        use std::{
            io,
            path::{Path, PathBuf},
            sync::Mutex,
        };

        static FAULTS: Mutex<Vec<(PathBuf, Stage, io::ErrorKind)>> = Mutex::new(Vec::new());

        /// Make every write under `folder` fail at `stage` with `kind` until the
        /// returned value is dropped.
        #[must_use]
        #[doc(hidden)]
        pub fn inject(folder: &Path, stage: Stage, kind: io::ErrorKind) -> Fault {
            let folder = folder.canonicalize().expect("an existing folder");
            faults().push((folder.clone(), stage, kind));
            Fault(folder)
        }

        #[doc(hidden)]
        pub struct Fault(PathBuf);

        impl Drop for Fault {
            fn drop(&mut self) {
                faults().retain(|(folder, ..)| *folder != self.0);
            }
        }

        #[doc(hidden)]
        pub fn check(path: &Path, stage: Stage) -> io::Result<()> {
            let Some(parent) = path.parent().and_then(|parent| parent.canonicalize().ok()) else {
                return Ok(());
            };
            match faults()
                .iter()
                .find(|(folder, at, _)| *at == stage && parent.starts_with(folder))
            {
                Some((.., kind)) => Err(io::Error::from(*kind)),
                None => Ok(()),
            }
        }

        fn faults() -> std::sync::MutexGuard<'static, Vec<(PathBuf, Stage, io::ErrorKind)>> {
            FAULTS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_shared_write_through_a_link_replaces_what_it_points_at() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("real.html");
        fs::write(&target, b"old").unwrap();
        let link = dir.path().join("link.html");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        atomic_write_shared(&link, b"new").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&target).unwrap(), b"new");
    }

    #[test]
    fn a_test_build_trashes_into_a_folder_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two) = (dir.path().join("a/note.md"), dir.path().join("b/note.md"));
        for (file, text) in [(&one, "one"), (&two, "two")] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let first = move_to_trash(&one).unwrap().expect("where it landed");
        let second = move_to_trash(&two).unwrap().expect("where it landed");
        assert!(!one.exists() && !two.exists());
        assert!(!first.starts_with(dir.path()));
        // Two files of one name both stay.
        assert_eq!(fs::read_to_string(first).unwrap(), "one");
        assert_eq!(fs::read_to_string(second).unwrap(), "two");
        assert!(move_to_trash(&one).is_err(), "a file that is gone");
    }

    // The one test that reaches the real Trash. It calls the system directly, so
    // it has no deadline to miss when the system is slow to answer.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_system_trash_takes_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("markraft-trash-probe.md");
        fs::write(&file, b"probe").unwrap();
        let landed = system_trash(&file).unwrap();
        assert!(!file.exists());
        let landed = landed.expect("macOS says where the file went");
        assert!(!landed.starts_with(dir.path()));
        // Tidy up where the system allows it: the Trash is not always readable.
        let _ = fs::remove_file(landed);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_shared_write_is_readable_like_any_new_file_and_keeps_a_replaced_file_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let new = dir.path().join("new.html");
        atomic_write_shared(&new, b"one").unwrap();
        // A file any program creates here gets the umask applied to rw for all.
        let reference = dir.path().join("reference");
        fs::write(&reference, b"").unwrap();
        assert_eq!(mode(&new), mode(&reference));
        assert_ne!(mode(&new), 0o600, "a temporary file's private mode leaked");
        let kept = dir.path().join("kept.html");
        fs::write(&kept, b"old").unwrap();
        fs::set_permissions(&kept, fs::Permissions::from_mode(0o640)).unwrap();
        atomic_write_shared(&kept, b"two").unwrap();
        assert_eq!(mode(&kept), 0o640);
        assert_eq!(fs::read(&kept).unwrap(), b"two");
    }

    #[test]
    fn a_failure_is_worded_by_its_kind_and_names_only_the_file() {
        let path = Path::new("/somewhere/deep/Notes/todo.md");
        let gone = describe(path, &io::Error::from(io::ErrorKind::NotFound)).to_string();
        assert!(gone.starts_with("“todo.md” is no longer there"), "{gone}");
        assert!(!gone.contains("/somewhere"), "{gone}");
        let other = describe(path, &io::Error::other("boom")).to_string();
        assert_eq!(other, "Markraft could not use “todo.md” (boom).");
        let several = StoreError::several(vec!["one".into(), "two".into()]);
        assert_eq!(several.to_string(), "one\ntwo");
        assert_eq!(StoreError::several(vec!["one".into()]), "one".into());
    }

    #[test]
    fn store_errors_keep_nested_messages_localizable_and_diagnostics_literal() {
        let language = crate::locale::LanguagePreference::Locale("zh-Hant".into());
        let i18n = crate::locale::I18n::for_preference(&language);
        let error = StoreError::several(vec![
            describe(
                Path::new("/notes/草稿%{name}.md"),
                &io::Error::other("EIO: %{detail}"),
            ),
            Message::new("error.recovery-cleanup")
                .arg("detail", Message::new("error.worker-stopped"))
                .into(),
        ]);
        assert_eq!(
            error.message().render(&i18n),
            "Markraft 無法使用「草稿%{name}.md」（EIO: %{detail}）。\n無法清除舊的復原草稿：儲存工作已停止"
        );
        assert!(
            error
                .to_string()
                .contains("Old recovery drafts could not be cleared: The save worker stopped")
        );
    }

    #[test]
    fn an_atomic_write_creates_the_folder_and_replaces_the_file_whole() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested").join("a.txt");
        atomic_write(&path, b"one").unwrap();
        atomic_write(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some(&b"two"[..]));
        assert_eq!(
            read_optional(&path.with_extension("missing")).unwrap(),
            None
        );
    }
}
