//! Image insertion policy. Existing images are never moved or garbage-collected.
use crate::locale::Message;
use crate::storage::{AttachmentPolicy, ImageNaming};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone)]
pub(super) enum Asset {
    File(PathBuf),
    Copy(PathBuf),
    Image(gpui::Image),
}

pub(super) fn from_clipboard(item: gpui::ClipboardItem) -> Vec<Asset> {
    item.into_entries()
        .flat_map(|entry| match entry {
            gpui::ClipboardEntry::Image(image) => vec![Asset::Image(image)],
            gpui::ClipboardEntry::ExternalPaths(paths) => {
                paths.0.into_iter().map(Asset::Copy).collect()
            }
            _ => Vec::new(),
        })
        .collect()
}

pub(super) fn is_image(path: &Path) -> bool {
    markraft_media::ImageType::of_path(path).is_some()
}

fn subdirectory(base: &Path, relative: &Path) -> Result<PathBuf, Message> {
    if relative
        .components()
        .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
    {
        return Err(Message::new("asset.inside-folder"));
    }
    let destination = base.join(relative);
    let mut ancestor = destination.as_path();
    while !ancestor.exists() {
        ancestor = ancestor
            .parent()
            .ok_or(Message::new("asset.folder-unavailable"))?;
    }
    if !ancestor
        .canonicalize()
        .map_err(|error| Message::new("asset.operation-failed").arg("detail", error.to_string()))?
        .starts_with(base.canonicalize().map_err(|error| {
            Message::new("asset.operation-failed").arg("detail", error.to_string())
        })?)
    {
        return Err(Message::new("asset.outside-folder"));
    }
    Ok(destination)
}

fn destination(
    document: &Path,
    root: &Path,
    policy: &AttachmentPolicy,
) -> Result<PathBuf, Message> {
    let parent = document.parent().ok_or(Message::new("asset.save-first"))?;
    match policy.folder() {
        None => subdirectory(parent, Path::new("assets")),
        Some(relative) => subdirectory(root, relative),
    }
}

/// Produce a URL path, escaping spaces, delimiters and non-ASCII bytes once.
fn relative_url(parent: &Path, path: &Path) -> Result<String, Message> {
    path.to_str().ok_or(Message::new("asset.invalid-name"))?;
    Ok(markraft_media::relative_url(parent, path))
}

/// The Markdown to insert, and where each image ended up relative to the note. A
/// caller that can no longer insert the Markdown still has to be able to say what
/// is now on disk.
pub(super) struct Inserted {
    pub markdown: String,
    pub urls: Vec<String>,
    /// Where each image is on disk, in the order of `urls`.
    pub paths: Vec<PathBuf>,
}

/// Where a copied image goes in `folder`, under a name no file there has yet.
fn image_path(folder: &Path, document: &Path, naming: ImageNaming, extension: &str) -> PathBuf {
    let stem = match naming {
        ImageNaming::NoteAndDate => {
            let note = document
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "image".to_owned());
            let local = crate::storage::timestamp()
                .saturating_add_signed(markraft_notes::internals::local_utc_offset() * 1000);
            let stamp = time_stamp(local);
            // A note named for the day it was made already says the date.
            let (date, time) = stamp.split_once(' ').unwrap_or((&stamp, ""));
            if note.contains(date) {
                format!("{note} {time}")
            } else {
                format!("{note} {stamp}")
            }
        }
        // `RandomId`, and any naming added to the enum later until this learns it.
        _ => return folder.join(format!("image-{}.{extension}", uuid::Uuid::new_v4())),
    };
    // Two images pasted within a second take the same stamp; the later one is numbered.
    (1..)
        .map(|n| {
            folder.join(if n == 1 {
                format!("{stem}.{extension}")
            } else {
                format!("{stem} {n}.{extension}")
            })
        })
        .find(|path| !path.exists())
        .expect("some number is free")
}

/// A local time as a file name can hold it, `2026-09-24 10.21.05`.
fn time_stamp(local_milliseconds: u64) -> String {
    let (year, month, day, hour, minute, second, _) = crate::vault::civil(local_milliseconds);
    format!("{year:04}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}")
}

/// Write assets before returning their references. A partial failure leaves files
/// intact: another application may already have discovered or referenced them.
pub(super) fn insert(
    assets: Vec<Asset>,
    document: &Path,
    root: &Path,
    policy: &AttachmentPolicy,
    naming: ImageNaming,
    journal: &Path,
) -> Result<Inserted, Message> {
    let parent = document
        .parent()
        .ok_or(Message::new("asset.save-first"))?
        .canonicalize()
        .map_err(|error| Message::new("asset.operation-failed").arg("detail", error.to_string()))?;
    let root = root
        .canonicalize()
        .map_err(|error| Message::new("asset.operation-failed").arg("detail", error.to_string()))?;
    let mut references = Vec::new();
    let mut urls = Vec::new();
    let mut paths = Vec::new();
    for asset in assets {
        let copy = matches!(asset, Asset::Copy(_));
        let (existing, bytes, extension) = match asset {
            Asset::File(path) | Asset::Copy(path) => {
                if !is_image(&path) {
                    return Err(Message::new("asset.images-only"));
                }
                // The name handed over says what the image is: a symbolic
                // link's target may have no extension at all.
                let extension = path
                    .extension()
                    .map(|extension| extension.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let path = path.canonicalize().map_err(|error| {
                    Message::new("asset.operation-failed").arg("detail", error.to_string())
                })?;
                if !copy && path.starts_with(&root) {
                    (Some(path), Vec::new(), String::new())
                } else {
                    let metadata = path.metadata().map_err(|error| {
                        Message::new("asset.operation-failed").arg("detail", error.to_string())
                    })?;
                    if metadata.len() > MAX_BYTES {
                        return Err(Message::new("asset.too-large"));
                    }
                    let bytes = fs::read(&path).map_err(|error| {
                        Message::new("asset.operation-failed").arg("detail", error.to_string())
                    })?;
                    (None, bytes, extension)
                }
            }
            Asset::Image(image) => (
                None,
                image.bytes().to_vec(),
                image.format().extension().to_owned(),
            ),
        };
        let path = if let Some(path) = existing {
            path
        } else {
            if bytes.len() as u64 > MAX_BYTES {
                return Err(Message::new("asset.too-large"));
            }
            let folder = destination(document, &root, policy)?;
            fs::create_dir_all(&folder).map_err(|error| {
                Message::new("asset.operation-failed").arg("detail", error.to_string())
            })?;
            let path = image_path(&folder, document, naming, &extension);
            // Record the destination before writing. If copying, insertion or
            // document saving is interrupted, the retained image stays traceable
            // without assuming it is safe to delete a shared attachment.
            let record = journal.join(format!("{}.json", uuid::Uuid::new_v4()));
            let entry = serde_json::json!({
                "version": 1,
                "document": document,
                "image": path,
                "bytes": bytes.len(),
                "markdown": format!("![image]({})", relative_url(&parent, &path)?),
            });
            crate::fs::atomic_write(
                &record,
                &serde_json::to_vec(&entry).map_err(|e| e.to_string())?,
            )
            .map_err(|error| {
                Message::new("asset.operation-failed").arg("detail", error.message())
            })?;
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|error| {
                    Message::new("asset.operation-failed").arg("detail", error.to_string())
                })?;
            file.write_all(&bytes)
                .and_then(|_| file.sync_all())
                .map_err(|error| {
                    Message::new("asset.operation-failed").arg("detail", error.to_string())
                })?;
            path.canonicalize().map_err(|error| {
                Message::new("asset.operation-failed").arg("detail", error.to_string())
            })?
        };
        let url = relative_url(&parent, &path)?;
        references.push(format!("![image]({url})"));
        urls.push(url);
        paths.push(path);
    }
    Ok(Inserted {
        markdown: references.join("\n\n"),
        urls,
        paths,
    })
}

/// Validate imported bytes before the host commits them to its attachment store.
/// File names do not determine database asset types.
pub(super) fn prepare_backend(assets: Vec<Asset>) -> Result<Vec<markraft_notes::Asset>, Message> {
    use std::io::Read;
    assets
        .into_iter()
        .map(|asset| {
            let bytes = match asset {
                Asset::File(path) | Asset::Copy(path) => {
                    if !is_image(&path) {
                        return Err(Message::new("asset.images-only"));
                    }
                    let file = fs::File::open(path).map_err(|error| {
                        Message::new("asset.operation-failed").arg("detail", error.to_string())
                    })?;
                    let mut bytes = Vec::new();
                    file.take(MAX_BYTES + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|error| {
                            Message::new("asset.operation-failed").arg("detail", error.to_string())
                        })?;
                    bytes
                }
                Asset::Image(image) => image.bytes().to_vec(),
            };
            if bytes.len() as u64 > MAX_BYTES {
                return Err(Message::new("asset.too-large"));
            }
            let image_type = markraft_media::ImageType::sniff(&bytes)
                .ok_or(Message::new("asset.images-only"))?;
            Ok(markraft_notes::Asset::new(image_type.mime(), bytes))
        })
        .collect()
}

/// Read the supported scalar form of the `typora-root-url` image-preview root
/// from actual front matter. Never use body text or nested metadata as
/// application settings.
/// This intentionally is not a general YAML parser: unsupported values are
/// explicit diagnostics, so the caller can disable ambiguous image previews.
pub(super) fn image_root(source: &str, document: &Path) -> Result<Option<PathBuf>, Message> {
    let normalized = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let lines: Vec<_> = normalized.lines().collect();
    if lines.first() != Some(&"---") {
        return Ok(None);
    }
    let Some(end) = lines
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(index, line)| matches!(*line, "---" | "...").then_some(index))
    else {
        return Ok(None);
    };
    let mut value = None;
    let mut merged = false;
    for (index, line) in lines[1..end].iter().enumerate() {
        if line.starts_with(char::is_whitespace) || line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with('{') && line.contains("typora-root-url") {
            return Err(Message::new("asset.root-mapping"));
        }
        let Some((key, scalar)) = line.split_once(':') else {
            continue;
        };
        merged |= key.trim() == "<<";
        if !matches!(
            key.trim(),
            "typora-root-url" | "'typora-root-url'" | "\"typora-root-url\""
        ) {
            continue;
        }
        if value.is_some() {
            return Err(Message::new("asset.duplicate-root"));
        }
        // A plain YAML scalar may continue on an indented line. Using only
        // its first line would silently select the wrong image directory.
        for next in &lines[index + 2..end] {
            if next.trim().is_empty() || next.trim_start().starts_with('#') {
                continue;
            }
            if next.starts_with(char::is_whitespace) {
                return Err(Message::new("asset.multiline-root"));
            }
            break;
        }
        value = Some(root_scalar(scalar.trim())?);
    }
    let Some(value) = value else {
        return if merged {
            Err(Message::new("asset.merged-root"))
        } else {
            Ok(None)
        };
    };
    if value.is_empty() || value.chars().any(char::is_control) || value.starts_with('~') {
        return Err(Message::new("asset.root-path"));
    }
    if let Ok(url) = url::Url::parse(&value) {
        if url.scheme() != "file" {
            return Err(Message::new("asset.remote-root"));
        }
        return url
            .to_file_path()
            .map(Some)
            .map_err(|_| Message::new("asset.invalid-root"));
    }
    let path = PathBuf::from(value);
    let path = if path.is_absolute() {
        path
    } else {
        document
            .parent()
            .ok_or(Message::new("asset.save-relative"))?
            .join(path)
    };
    std::path::absolute(path)
        .map(Some)
        .map_err(|error| Message::new("asset.operation-failed").arg("detail", error.to_string()))
}

fn root_scalar(value: &str) -> Result<String, Message> {
    let unsupported = || Message::new("asset.unsupported-value");
    let tail_is_comment = |tail: &str| tail.trim().is_empty() || tail.trim_start().starts_with('#');
    if value.starts_with('\"') {
        let mut values = serde_json::Deserializer::from_str(value).into_iter::<String>();
        let decoded = values
            .next()
            .ok_or_else(unsupported)?
            .map_err(|_| unsupported())?;
        if !tail_is_comment(&value[values.byte_offset()..]) {
            return Err(unsupported());
        }
        return Ok(decoded);
    }
    if let Some(value) = value.strip_prefix('\'') {
        let mut decoded = String::new();
        let mut chars = value.char_indices().peekable();
        while let Some((offset, ch)) = chars.next() {
            if ch == '\'' {
                if chars.peek().is_some_and(|(_, next)| *next == '\'') {
                    chars.next();
                    decoded.push('\'');
                } else {
                    if !tail_is_comment(&value[offset + ch.len_utf8()..]) {
                        return Err(unsupported());
                    }
                    return Ok(decoded);
                }
            } else {
                decoded.push(ch);
            }
        }
        return Err(unsupported());
    }
    let value = value
        .char_indices()
        .find_map(|(offset, ch)| {
            (ch == '#' && (offset == 0 || value[..offset].ends_with(char::is_whitespace)))
                .then_some(&value[..offset])
        })
        .unwrap_or(value)
        .trim();
    if value.is_empty()
        || value.starts_with(['[', '{', '&', '*', '!', '|', '>', '@', '`', ']', '}', ','])
        || value.contains(": ")
        || matches!(
            value,
            "~" | "null" | "Null" | "NULL" | "true" | "True" | "TRUE" | "false" | "False" | "FALSE"
        )
        || value.parse::<f64>().is_ok()
    {
        return Err(unsupported());
    }
    Ok(value.to_owned())
}

/// Backend references use stable IDs, independent of the note's location.
pub(super) fn backend_sources(document: &markraft_core::Node) -> std::collections::HashSet<String> {
    let mut found = std::collections::HashSet::new();
    fn visit(document: &markraft_core::Node, found: &mut std::collections::HashSet<String>) {
        if let Some(source) = document.attrs().get("src").and_then(|value| value.as_str())
            && source.starts_with(markraft_notes::ASSET_SCHEME)
        {
            found.insert(source.to_owned());
        }
        for child in document.children() {
            visit(child, found);
        }
    }
    visit(document, &mut found);
    found
}

pub(super) fn relink_backend_sources(
    document: &markraft_core::Node,
    references: &std::collections::HashMap<String, String>,
) -> markraft_core::Node {
    let document = match document
        .attrs()
        .get("src")
        .and_then(|value| value.as_str())
        .and_then(|source| references.get(source))
    {
        Some(source) => document.with_attrs(document.attrs().with("src", source.clone())),
        None => document.clone(),
    };
    if document.child_count() == 0 {
        return document;
    }
    document.copy(markraft_core::Fragment::from_nodes(
        document
            .children()
            .map(|child| relink_backend_sources(child, references)),
    ))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn typora_root_reads_only_top_level_frontmatter_scalars() {
        let document = Path::new("/notes/posts/note.md");
        for (value, expected) in [
            ("/website", PathBuf::from("/website")),
            (
                "../images # comment",
                PathBuf::from("/notes/posts/../images"),
            ),
            ("'../my images'", PathBuf::from("/notes/posts/../my images")),
            ("\"/my images\" # comment", PathBuf::from("/my images")),
            (
                "'/my ''quoted'' images'",
                PathBuf::from("/my 'quoted' images"),
            ),
            ("file:///my%20images", PathBuf::from("/my images")),
        ] {
            let source = format!("\u{feff}---\r\ntypora-root-url: {value}\r\n---\r\nbody");
            assert_eq!(image_root(&source, document).unwrap(), Some(expected));
        }
        for source in [
            "typora-root-url: /body",
            "---\nother: value\n---\ntypora-root-url: /body",
            "---\nother:\n  typora-root-url: /nested\n---\nbody",
            "---\ndescription: |\n  typora-root-url: /body\n---\nbody",
            "---\ntypora-root-url: /not-closed",
        ] {
            assert_eq!(image_root(source, document).unwrap(), None);
        }
    }

    #[test]
    fn unsupported_typora_root_values_are_diagnosed_without_guessing() {
        for value in [
            "",
            "[]",
            "{}",
            "*alias",
            "&anchor /path",
            "!tag /path",
            "|",
            ">",
            "null",
            "true",
            "42",
            "\"unterminated",
            "'unterminated",
            "https://example.com",
            "~/images",
        ] {
            let source = format!("---\ntypora-root-url: {value}\n---\nbody");
            assert!(
                image_root(&source, Path::new("/notes/note.md")).is_err(),
                "{value}"
            );
        }
        assert!(
            image_root(
                "---\ntypora-root-url: /one\ntypora-root-url: /two\n---",
                Path::new("/note.md")
            )
            .is_err()
        );
    }

    #[test]
    fn multiline_and_merged_roots_never_select_a_guessed_directory() {
        for source in [
            "---\ntypora-root-url: /first\n  second\n---",
            "---\ndefaults: &defaults\n  typora-root-url: /nested\n<<: *defaults\n---",
            "---\n{\"typora-root-url\": \"/nested\"}\n---",
        ] {
            assert!(image_root(source, Path::new("/note.md")).is_err());
        }
    }

    #[test]
    fn existing_images_are_referenced_without_copying() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        fs::create_dir(root.join("notes")).unwrap();
        fs::write(root.join("a 中文.png"), b"image").unwrap();
        let markdown = insert(
            vec![Asset::File(root.join("a 中文.png"))],
            &root.join("notes/note.md"),
            &root,
            &AttachmentPolicy::Default,
            ImageNaming::RandomId,
            &root.join("unused-journal"),
        )
        .unwrap();
        assert_eq!(markdown.markdown, "![image](../a%20%E4%B8%AD%E6%96%87.png)");
        assert_eq!(markdown.urls, ["../a%20%E4%B8%AD%E6%96%87.png"]);
        assert_eq!(fs::read_dir(root.join("notes")).unwrap().count(), 0);
    }

    #[test]
    fn pasted_files_always_copy_even_when_already_inside_the_workspace() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("notes");
        let journal = directory.path().join("private/image-imports");
        fs::create_dir(&root).unwrap();
        for source in [
            root.join("inside.png"),
            directory.path().join("outside.png"),
        ] {
            fs::write(&source, b"original image").unwrap();
            let clipboard = gpui::ClipboardItem {
                entries: vec![gpui::ClipboardEntry::ExternalPaths(gpui::ExternalPaths(
                    vec![source.clone()].into(),
                ))],
            };
            let mut previous = None;
            for policy in [
                AttachmentPolicy::Default,
                AttachmentPolicy::WorkspaceFolder("assets".into()),
            ] {
                let assets = from_clipboard(clipboard.clone());
                let inserted = insert(
                    assets,
                    &root.join("note.md"),
                    &root,
                    &policy,
                    ImageNaming::RandomId,
                    &journal,
                )
                .unwrap();
                let markdown = inserted.markdown;
                assert!(markdown.starts_with("![image](assets/image-"));
                assert_ne!(previous.as_ref(), Some(&markdown));
                let [relative] = inserted.urls.as_slice() else {
                    panic!("one image, one url");
                };
                assert!(markdown.contains(relative));
                assert_eq!(fs::read(root.join(relative)).unwrap(), b"original image");
                previous = Some(markdown);
            }
            assert_eq!(fs::read(source).unwrap(), b"original image");
        }
        assert_eq!(fs::read_dir(root.join("assets")).unwrap().count(), 4);
    }

    #[test]
    fn a_linked_image_takes_the_link_s_extension_not_its_target_s() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("notes");
        fs::create_dir(&root).unwrap();
        let target = directory.path().join("blob");
        fs::write(&target, b"linked image").unwrap();
        let link = directory.path().join("linked.png");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let inserted = insert(
            vec![Asset::File(link)],
            &root.join("note.md"),
            &root,
            &AttachmentPolicy::Default,
            ImageNaming::RandomId,
            &directory.path().join("journal"),
        )
        .unwrap();
        let [relative] = inserted.urls.as_slice() else {
            panic!("one image, one url");
        };
        assert!(relative.ends_with(".png"), "{relative}");
        assert_eq!(fs::read(root.join(relative)).unwrap(), b"linked image");
    }

    #[test]
    fn copied_images_use_selected_folder_and_never_replace_existing_images() {
        let root = tempfile::tempdir().unwrap();
        let journal = tempfile::tempdir().unwrap();
        let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, b"test image".to_vec());
        let policy = AttachmentPolicy::WorkspaceFolder("assets".into());
        let first = insert(
            vec![Asset::Image(image.clone())],
            &root.path().join("note.md"),
            root.path(),
            &policy,
            ImageNaming::RandomId,
            journal.path(),
        )
        .unwrap();
        let second = insert(
            vec![Asset::Image(image)],
            &root.path().join("note.md"),
            root.path(),
            &policy,
            ImageNaming::RandomId,
            journal.path(),
        )
        .unwrap();
        assert_ne!(first.markdown, second.markdown);
        assert_eq!(fs::read_dir(root.path().join("assets")).unwrap().count(), 2);
        let records: Vec<_> = fs::read_dir(journal.path()).unwrap().collect();
        assert_eq!(records.len(), 2);
        for record in records {
            let entry: serde_json::Value =
                serde_json::from_slice(&fs::read(record.unwrap().path()).unwrap()).unwrap();
            assert_eq!(
                entry["document"],
                root.path().join("note.md").to_str().unwrap()
            );
            assert!(Path::new(entry["image"].as_str().unwrap()).is_file());
            assert_eq!(entry["bytes"], 10);
        }
        assert!(
            destination(
                &root.path().join("note.md"),
                root.path(),
                &AttachmentPolicy::WorkspaceFolder("../outside".into())
            )
            .is_err()
        );
    }

    #[test]
    fn an_empty_folder_puts_images_in_the_workspace_itself() {
        let root = tempfile::tempdir().unwrap();
        let journal = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("Work")).unwrap();
        let inserted = insert(
            vec![Asset::Image(gpui::Image::from_bytes(
                gpui::ImageFormat::Png,
                b"test image".to_vec(),
            ))],
            &root.path().join("Work/note.md"),
            root.path(),
            &AttachmentPolicy::WorkspaceFolder(PathBuf::new()),
            ImageNaming::RandomId,
            journal.path(),
        )
        .unwrap();
        let name = inserted.urls[0].strip_prefix("../").expect("one level up");
        assert_eq!(fs::read(root.path().join(name)).unwrap(), b"test image");
    }

    #[test]
    fn an_image_can_be_named_for_its_note_and_when_it_came() {
        assert_eq!(time_stamp(1_790_165_105_000), "2026-09-23 12.05.05");
        let folder = tempfile::tempdir().unwrap();
        let note = Path::new("/notes/Meeting notes.md");
        let first = image_path(folder.path(), note, ImageNaming::NoteAndDate, "png");
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with("Meeting notes 20") && name.ends_with(".png"),
            "{name}"
        );
        // The same second again: the second copy is numbered, not written over.
        fs::write(&first, b"one").unwrap();
        let second = image_path(folder.path(), note, ImageNaming::NoteAndDate, "png");
        assert_ne!(first, second);
        assert!(
            second.to_string_lossy().ends_with(" 2.png") || second.file_name() != first.file_name()
        );
        // A note named for today keeps the date once: the image adds only the time.
        let local = crate::storage::timestamp()
            .saturating_add_signed(markraft_notes::internals::local_utc_offset() * 1000);
        let today = time_stamp(local)[..10].to_owned();
        let dated = folder.path().join(format!("{today} 09.53.md"));
        let image = image_path(folder.path(), &dated, ImageNaming::NoteAndDate, "png");
        let image = image.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(image.matches(&today).count(), 1, "{image}");
        let random = image_path(folder.path(), note, ImageNaming::RandomId, "png");
        assert!(
            random
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("image-")
        );
    }
    #[test]
    fn database_assets_validate_content_and_keep_stable_source_references() {
        let root = tempfile::tempdir().unwrap();
        let image = root.path().join("valid.svg");
        fs::write(
            &image,
            b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"/>",
        )
        .unwrap();
        let prepared = prepare_backend(vec![Asset::Copy(image)]).unwrap();
        assert_eq!(prepared[0].media_type, "image/svg+xml");
        assert_eq!(
            prepared[0].id,
            markraft_notes::AssetId::for_content(&prepared[0].bytes)
        );
        // The editor recognizes exactly the references that storage produces.
        assert_eq!(markraft_gpui::ASSET_SCHEME, markraft_notes::ASSET_SCHEME);
        let bad = root.path().join("bad.png");
        fs::write(&bad, b"not an image").unwrap();
        assert!(prepare_backend(vec![Asset::File(bad)]).is_err());
        let large = root.path().join("large.png");
        fs::File::create(&large)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert!(prepare_backend(vec![Asset::File(large)]).is_err());
        let source = "# Keep text\n\n![image](markraft-asset:one)\n";
        let document = crate::doc::from_markdown(source);
        assert_eq!(
            backend_sources(&document),
            ["markraft-asset:one".to_owned()].into()
        );
        let rewritten = relink_backend_sources(
            &document,
            &[("markraft-asset:one".into(), "assets/one.svg".into())].into(),
        );
        let markdown = crate::doc::to_markdown(&rewritten);
        assert!(markdown.contains("Keep text"));
        assert!(markdown.contains("assets/one.svg"));
        assert!(!markdown.contains("markraft-asset:"));
    }
}
