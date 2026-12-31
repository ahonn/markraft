//! The inbox note: one note that short entries are added to, where it lives, what an
//! entry starts with and where in the note it goes.
//!
//! An entry is written as Markdown with the daily note template's `{{date}}` and
//! `{{time}}` placeholders. [`insert`] adds one to a document and says where the caret
//! goes; [`remove`] takes it out again when nothing was written in it. Neither
//! touches the disk.

use crate::daily::{DailySettings, DateLocale};
use crate::doc;
use chrono::NaiveDateTime;
use markraft_commonmark::schema as md;
use markraft_core::{AttrValue, Change, Fragment, Node, Selection, Slice, TransactionSpec};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

pub const DEFAULT_PATH: &str = "Inbox.md";
pub const DEFAULT_ENTRY: &str = "- {{date:YYYY-MM-DD}} {{time}} ";

/// The logical key of the inbox note in a host backend, which has no file name to tell
/// it by. Every device derives the same one.
pub const RECORD_KEY: &str = "inbox";

/// Stands where the caret goes while an entry is parsed, so that the space before it
/// survives and an entry of nothing but a list marker is still a list. Unicode keeps
/// this character for a program's own use, so no note holds it.
const CARET: char = '\u{FDD0}';

/// Where in the inbox note a new entry goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum InboxPosition {
    /// Above every other entry, below the title when the note opens with one.
    Start,
    #[default]
    End,
    /// After what the section under [`InboxSettings::heading`] already holds.
    Heading,
}

/// Where the inbox note is and how entries are added to it, kept per notes folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct InboxSettings {
    /// Relative to the notes folder.
    pub path: PathBuf,
    /// What an entry starts with, as Markdown with placeholders.
    pub entry: String,
    pub position: InboxPosition,
    /// The heading [`InboxPosition::Heading`] files entries under.
    pub heading: String,
    /// Whether a blank line separates one entry from the next.
    pub blank_line: bool,
}

impl Default for InboxSettings {
    fn default() -> Self {
        Self {
            path: PathBuf::from(DEFAULT_PATH),
            entry: DEFAULT_ENTRY.to_owned(),
            position: InboxPosition::default(),
            heading: String::new(),
            blank_line: false,
        }
    }
}

impl InboxSettings {
    /// What an entry made at `now` starts with. What is typed next is set off by a
    /// space, which an entry format is easily written without.
    pub fn entry_at(&self, now: NaiveDateTime, locale: DateLocale) -> String {
        let format: String = self
            .entry
            .chars()
            .filter(|c| !c.is_control() && *c != CARET)
            .collect();
        let mut entry = DailySettings::default().expand(&format, now.date(), now, locale);
        if !entry.is_empty() && !entry.ends_with(char::is_whitespace) {
            entry.push(' ');
        }
        entry
    }
}

/// Why a path cannot be the inbox note's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathProblem {
    Empty,
    /// It leaves the notes folder, or a name in it is not one a note can have.
    Unsafe,
}

impl PathProblem {
    pub fn message_key(self) -> &'static str {
        match self {
            PathProblem::Empty => "settings.inbox-path-empty",
            PathProblem::Unsafe => "settings.inbox-path-unsafe",
        }
    }
}

/// The note that a typed path names, relative to the notes folder. A name without a
/// Markdown extension gets one.
pub fn parse_path(text: &str) -> Result<PathBuf, PathProblem> {
    let text = text.trim();
    if text.is_empty() {
        return Err(PathProblem::Empty);
    }
    let unsafe_name = |name: &str| {
        name.trim() != name
            || name.starts_with('.')
            || name.ends_with('.')
            || name.chars().any(|c| {
                matches!(
                    c,
                    ':' | '\\' | '[' | ']' | '#' | '^' | '|' | '*' | '?' | '"' | '<' | '>'
                ) || c.is_control()
            })
    };
    let path = Path::new(text);
    let inside = text.split('/').all(|name| !name.is_empty())
        && path.components().all(|component| {
            matches!(component, Component::Normal(name) if name.to_str().is_some_and(|name| !unsafe_name(name)))
        });
    if !inside {
        return Err(PathProblem::Unsafe);
    }
    let markdown = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
        });
    Ok(if markdown {
        path.to_owned()
    } else {
        PathBuf::from(format!("{text}.md"))
    })
}

/// What [`insert`] added, as the document holds it.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Block(Node),
    /// An item of a list that may hold others.
    Item(Node),
    /// A line of a paragraph that holds others.
    Line(Vec<Node>),
}

/// A document with an entry started in it.
#[derive(Clone, Debug)]
pub struct Entry {
    before: Node,
    after: Node,
    piece: Piece,
    caret: Option<usize>,
}

impl Entry {
    pub fn document(&self) -> &Node {
        &self.after
    }

    /// The edit that starts the entry and puts the caret in it.
    pub fn edit(&self) -> TransactionSpec {
        let selection = self.caret.map_or_else(
            || Selection::at_end(doc::schema(), &self.after),
            Selection::cursor,
        );
        edit(&self.before, &self.after)
            .selection(selection)
            .scroll_into_view()
    }

    /// The edit that takes the entry out of `now`, when it is still as it was started.
    /// The rest of the note may have changed meanwhile. One that looks the same but was
    /// there before is the user's, so nothing goes once the note holds no more of them
    /// than it did: the entry was written in, or undone.
    pub fn removal(&self, now: &Node) -> Option<TransactionSpec> {
        let without = if *now == self.after {
            self.before.clone()
        } else if count(now, &self.piece) > count(&self.before, &self.piece) {
            remove(now, &self.piece)?
        } else {
            return None;
        };
        Some(edit(now, &without))
    }
}

/// Start `entry`, as [`InboxSettings::entry_at`] wrote it, where `settings` puts it.
pub fn insert(document: &Node, settings: &InboxSettings, entry: &str) -> Option<Entry> {
    let schema = doc::schema();
    let mut parsed = markraft_commonmark::from_markdown(schema, &format!("{entry}{CARET}")).ok()?;
    // An entry that opens a code block takes the mark for its language, where it would
    // stay in the note.
    if !holds_caret(&parsed) {
        parsed = markraft_commonmark::from_markdown(schema, entry).ok()?;
    }
    let added: Vec<Node> = parsed.children().cloned().collect();
    let mut blocks: Vec<Node> = if doc::is_blank(document) {
        Vec::new()
    } else {
        document.children().cloned().collect()
    };

    let heading = settings.heading.trim().trim_start_matches('#').trim();
    // Where the entry goes, and the block it may join.
    let (mut at, prepend) = match settings.position {
        InboxPosition::Start => {
            let titled = blocks
                .first()
                .is_some_and(|block| heading_level(block) == Some(1));
            (usize::from(titled), true)
        }
        InboxPosition::Heading if !heading.is_empty() => {
            let found = blocks.iter().position(|block| {
                heading_level(block).is_some()
                    && doc::plain_text(block).trim().to_lowercase() == heading.to_lowercase()
            });
            let start = match found {
                Some(index) => index,
                None => {
                    trim_blank(&mut blocks);
                    let made = markraft_commonmark::from_markdown(schema, &format!("## {heading}"))
                        .ok()?;
                    blocks.extend(made.children().cloned());
                    blocks.len() - 1
                }
            };
            let end = blocks[start + 1..]
                .iter()
                .position(|block| heading_level(block).is_some())
                .map_or(blocks.len(), |offset| start + 1 + offset);
            (end, false)
        }
        InboxPosition::End | InboxPosition::Heading => (blocks.len(), false),
    };
    // Empty paragraphs at the end are where someone last typed, not content.
    if !prepend {
        while at > 0 && is_blank_paragraph(&blocks[at - 1]) {
            at -= 1;
            blocks.remove(at);
        }
    }

    let neighbour = if prepend {
        (at < blocks.len()).then_some(at)
    } else {
        at.checked_sub(1)
    };
    let mut piece = Piece::Block(added.first()?.clone());
    let single = added.len() == 1;
    let first = &added[0];
    if single && is_list(first) {
        piece = Piece::Item(first.first_child()?.clone());
        let joined = neighbour.filter(|&index| blocks[index].type_id() == first.type_id());
        let list = |list: &Node, content: Vec<Node>| {
            with_tight(
                &list.copy(Fragment::from_nodes(content)),
                !settings.blank_line,
            )
        };
        match joined {
            Some(index) => {
                let mut items: Vec<Node> = blocks[index].children().cloned().collect();
                let place = if prepend { 0 } else { items.len() };
                items.splice(place..place, first.children().cloned());
                blocks[index] = list(&blocks[index], items);
            }
            None => blocks.insert(at, list(first, first.children().cloned().collect())),
        }
    } else if single
        && !settings.blank_line
        && is_paragraph(first)
        && let Some(index) = neighbour
            .filter(|&index| is_paragraph(&blocks[index]) && !is_blank_paragraph(&blocks[index]))
    {
        let line: Vec<Node> = first.children().cloned().collect();
        let line_break = schema.node(md::LINE_BREAK, []).ok()?;
        let others = blocks[index].children().cloned();
        let content: Vec<Node> = if prepend {
            line.iter()
                .cloned()
                .chain([line_break])
                .chain(others)
                .collect()
        } else {
            others
                .chain([line_break])
                .chain(line.iter().cloned())
                .collect()
        };
        blocks[index] = blocks[index].copy(Fragment::from_nodes(content));
        piece = Piece::Line(line);
    } else {
        blocks.splice(at..at, added.iter().cloned());
    }

    let marked = schema.doc(blocks).ok()?;
    let mut caret = None;
    marked.descendants(&mut |node, pos, _, _| {
        if let Some(offset) = node.text().and_then(|text| text.find(CARET)) {
            let before = &node.text().unwrap_or_default()[..offset];
            caret = Some(
                pos + if before.is_empty() {
                    0
                } else {
                    schema.text(before).node_size()
                },
            );
        }
        caret.is_none()
    });
    let piece = match piece {
        Piece::Block(node) => Piece::Block(without_caret(&node)?),
        Piece::Item(node) => Piece::Item(without_caret(&node)?),
        Piece::Line(nodes) => Piece::Line(nodes.iter().filter_map(without_caret).collect()),
    };
    Some(Entry {
        before: document.clone(),
        after: without_caret(&marked)?,
        piece,
        caret,
    })
}

/// How many times `document` holds `piece`.
fn count(document: &Node, piece: &Piece) -> usize {
    match piece {
        Piece::Block(block) => document.children().filter(|held| *held == block).count(),
        Piece::Item(item) => document
            .children()
            .filter(|block| is_list(block))
            .flat_map(Node::children)
            .filter(|held| *held == item)
            .count(),
        Piece::Line(line) => document
            .children()
            .filter(|block| without_line(block, line).is_some())
            .count(),
    }
}

/// What a paragraph holds besides `line` at its end or its start.
fn without_line<'a>(block: &'a Node, line: &[Node]) -> Option<&'a [Node]> {
    if !is_paragraph(block) {
        return None;
    }
    let is_break = |node: &Node| name(node) == md::LINE_BREAK;
    let content = block.content().as_slice();
    if let Some((last, rest)) = content.strip_suffix(line).and_then(<[Node]>::split_last)
        && is_break(last)
    {
        return Some(rest);
    }
    let (next, rest) = content.strip_prefix(line)?.split_first()?;
    is_break(next).then_some(rest)
}

/// `document` without `piece`, or `None` where it is no longer as it was added.
fn remove(document: &Node, piece: &Piece) -> Option<Node> {
    let mut blocks: Vec<Node> = document.children().cloned().collect();
    match piece {
        Piece::Block(block) => {
            let index = blocks.iter().rposition(|held| held == block)?;
            blocks.remove(index);
        }
        Piece::Item(item) => {
            let (index, place) = blocks.iter().enumerate().rev().find_map(|(index, block)| {
                let place = is_list(block)
                    .then(|| block.children().rposition(|held| held == item))
                    .flatten()?;
                Some((index, place))
            })?;
            let mut items: Vec<Node> = blocks[index].children().cloned().collect();
            items.remove(place);
            if items.is_empty() {
                blocks.remove(index);
            } else {
                blocks[index] = blocks[index].copy(Fragment::from_nodes(items));
            }
        }
        Piece::Line(line) => {
            let (index, kept) =
                blocks.iter().enumerate().rev().find_map(|(index, block)| {
                    Some((index, without_line(block, line)?.to_vec()))
                })?;
            blocks[index] = blocks[index].copy(Fragment::from_nodes(kept));
        }
    }
    if blocks.is_empty() {
        return Some(doc::empty());
    }
    doc::schema().doc(blocks).ok()
}

/// What differs, replaced as one change and as deep in the tree as it can be: the
/// caret, folds and undo in the rest of the note keep their places, and the rest of a
/// list keeps the spelling it has in the file.
fn edit(before: &Node, after: &Node) -> TransactionSpec {
    let size = |nodes: &[Node]| nodes.iter().map(Node::node_size).sum::<usize>();
    let (mut before, mut after, mut start) = (before, after, 0);
    let (old, new, from) = loop {
        let old = before.content().as_slice();
        let new = after.content().as_slice();
        let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let tail = old[head..]
            .iter()
            .rev()
            .zip(new[head..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let from = start + size(&old[..head]);
        let (old, new) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
        match (old, new) {
            ([a], [b]) if a.is_container() && a.markup() == b.markup() => {
                (before, after, start) = (a, b, from + 1);
            }
            _ => break (old, new, from),
        }
    };
    let to = from + size(old);
    TransactionSpec::new()
        .changes([Change::replace(
            from,
            to,
            Slice::from_fragment(Fragment::from_nodes(new.iter().cloned())),
        )])
        .user_event("input.inbox")
        .annotate(
            markraft_core::protocol::isolate_history()
                .of(markraft_core::protocol::IsolateHistory::Both),
        )
}

fn holds_caret(node: &Node) -> bool {
    node.text().is_some_and(|text| text.contains(CARET)) || node.children().any(holds_caret)
}

fn without_caret(node: &Node) -> Option<Node> {
    if let Some(text) = node.text() {
        if !text.contains(CARET) {
            return Some(node.clone());
        }
        let text = text.replace(CARET, "");
        return (!text.is_empty()).then(|| node.with_text(&text));
    }
    if !node.is_container() {
        return Some(node.clone());
    }
    Some(node.copy(Fragment::from_nodes(
        node.children().filter_map(without_caret),
    )))
}

fn trim_blank(blocks: &mut Vec<Node>) {
    while blocks.last().is_some_and(is_blank_paragraph) {
        blocks.pop();
    }
}

fn name(node: &Node) -> &str {
    doc::schema().node_type(node.type_id()).name()
}

fn is_paragraph(node: &Node) -> bool {
    name(node) == md::PARAGRAPH
}

fn is_blank_paragraph(node: &Node) -> bool {
    is_paragraph(node) && node.child_count() == 0
}

fn is_list(node: &Node) -> bool {
    matches!(name(node), md::BULLET_LIST | md::ORDERED_LIST)
}

fn heading_level(node: &Node) -> Option<i64> {
    if name(node) != md::HEADING {
        return None;
    }
    match node.attrs().get("level") {
        Some(AttrValue::Int(level)) => Some(*level),
        _ => None,
    }
}

fn with_tight(list: &Node, tight: bool) -> Node {
    list.with_attrs(list.attrs().with("tight", tight))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::doc::{from_markdown, to_markdown};
    use chrono::NaiveDate;

    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 9, 24)
            .unwrap()
            .and_hms_opt(10, 21, 5)
            .unwrap()
    }

    fn settings(entry: &str) -> InboxSettings {
        InboxSettings {
            entry: entry.to_owned(),
            ..InboxSettings::default()
        }
    }

    /// `source` with an entry started and `typed` at the caret.
    fn add(source: &str, settings: &InboxSettings, typed: &str) -> String {
        let document = from_markdown(source);
        let text = settings.entry_at(now(), DateLocale::English);
        let entry = insert(&document, settings, &text).expect("an entry");
        let caret = entry.caret.expect("a caret");
        let state = markraft_core::EditorState::create(markraft_core::EditorStateConfig {
            doc: Some(document.clone()),
            ..markraft_core::EditorStateConfig::new(doc::schema().clone())
        })
        .unwrap();
        let state = state.update([entry.edit()]).unwrap().state().clone();
        assert_eq!(state.doc(), entry.document());
        let undone = state.update([entry.removal(state.doc()).unwrap()]).unwrap();
        assert_eq!(undone.state().doc(), &document, "left empty, it comes out");
        assert!(remove(state.doc(), &entry.piece).is_some());
        let state = state
            .update([TransactionSpec::new().changes([Change::insert(
                caret,
                Slice::from_fragment(Fragment::from_node(doc::schema().text(typed))),
            )])])
            .unwrap()
            .state()
            .clone();
        to_markdown(state.doc())
    }

    #[test]
    fn an_entry_starts_with_the_format_and_a_space() {
        let at = |format: &str| settings(format).entry_at(now(), DateLocale::English);
        assert_eq!(at(DEFAULT_ENTRY), "- 2026-09-24 10:21 ");
        assert_eq!(at("- [ ] {{date:D MMM}}"), "- [ ] 24 Sep ");
        assert_eq!(at("{{time:HH:mm:ss}}:"), "10:21:05: ");
        assert_eq!(at("- {{other}}"), "- {{other}} ");
        assert_eq!(at(""), "");
    }

    #[test]
    fn entries_join_the_list_they_belong_to() {
        let bullets = settings(DEFAULT_ENTRY);
        assert_eq!(add("", &bullets, "milk"), "- 2026-09-24 10:21 milk");
        assert_eq!(
            add("# Inbox\n\n* one", &bullets, "two"),
            "# Inbox\n\n* one\n* 2026-09-24 10:21 two"
        );
        assert_eq!(add("- one", &settings("- [ ] "), "two"), "- one\n- [ ] two");
        assert_eq!(add("- one", &settings("-"), "two"), "- one\n- two");
        assert_eq!(add("1. one", &settings("1. "), "two"), "1. one\n2. two");
        assert_eq!(add("one", &settings("- "), "two"), "one\n\n- two");
    }

    #[test]
    fn an_entry_goes_where_the_settings_put_it() {
        let start = InboxSettings {
            position: InboxPosition::Start,
            ..settings("- ")
        };
        assert_eq!(add("- one", &start, "two"), "- two\n- one");
        assert_eq!(
            add("# Inbox\n\n- one", &start, "two"),
            "# Inbox\n\n- two\n- one"
        );
        assert_eq!(add("one\n\n- a", &start, "two"), "- two\n\none\n\n- a");

        let under = |heading: &str| InboxSettings {
            position: InboxPosition::Heading,
            heading: heading.to_owned(),
            ..settings("- ")
        };
        let source = "# Note\n\n## Later\n\n- one\n\n## Done\n\n- old";
        assert_eq!(
            add(source, &under("later"), "two"),
            "# Note\n\n## Later\n\n- one\n- two\n\n## Done\n\n- old"
        );
        assert_eq!(
            add("one", &under("## New"), "two"),
            "one\n\n## New\n\n- two"
        );
        assert_eq!(add("", &under("New"), "two"), "## New\n\n- two");
        assert_eq!(add("one", &under(" "), "two"), "one\n\n- two");
    }

    #[test]
    fn a_blank_line_separates_entries_only_when_asked_for() {
        let mut lines = settings("{{time}}");
        assert_eq!(add("one", &lines, "two"), "one\n10:21 two");
        assert_eq!(add("- one", &lines, "two"), "- one\n\n10:21 two");
        lines.position = InboxPosition::Start;
        assert_eq!(add("one", &lines, "two"), "10:21 two\none");
        lines.blank_line = true;
        assert_eq!(add("one", &lines, "two"), "10:21 two\n\none");
        let loose = InboxSettings {
            blank_line: true,
            ..settings("- ")
        };
        assert_eq!(add("- one", &loose, "two"), "- one\n\n- two");
        assert_eq!(
            add("one", &settings("**{{time}}**"), "two"),
            "one\n**10:21** two"
        );
        assert_eq!(add("one", &settings(""), "two"), "one\ntwo");
    }

    #[test]
    fn an_empty_entry_is_found_after_the_rest_changed() {
        let settings = settings(DEFAULT_ENTRY);
        let text = settings.entry_at(now(), DateLocale::English);
        let entry = insert(&from_markdown("- [ ] one"), &settings, &text).unwrap();
        let items: Vec<Node> = entry.document().child(0).children().cloned().collect();
        let changed = from_markdown("- [x] one");
        let mut now: Vec<Node> = changed.child(0).children().cloned().collect();
        now.push(items[1].clone());
        let changed = doc::schema()
            .doc([changed.child(0).copy(Fragment::from_nodes(now))])
            .unwrap();
        assert!(entry.removal(&changed).is_some());
        assert_eq!(
            to_markdown(&remove(&changed, &entry.piece).unwrap()),
            "- [x] one"
        );
        // Once something is written in it, it stays.
        assert!(
            entry
                .removal(&from_markdown("- [ ] one\n- 2026-09-24 10:21 milk"))
                .is_none()
        );
    }

    #[test]
    fn an_empty_entry_that_was_there_before_stays() {
        let settings = settings("- [ ] ");
        let before = from_markdown("- [ ] \n- [ ] one");
        let entry = insert(&before, &settings, "- [ ] ").unwrap();
        assert!(entry.removal(&before).is_none(), "it was undone");
        let written = from_markdown("- [ ] \n- [ ] one\n- [ ] milk");
        assert!(entry.removal(&written).is_none(), "it was written in");
        let elsewhere = from_markdown("- [ ] \n- [x] one\n- [ ] ");
        assert!(entry.removal(&elsewhere).is_some());
    }

    #[test]
    fn an_entry_that_opens_a_code_block_leaves_no_mark() {
        let entry = insert(&from_markdown("one"), &settings("```"), "```").unwrap();
        assert_eq!(to_markdown(entry.document()), "one\n\n```\n```");
    }

    #[test]
    fn a_path_stays_inside_the_notes_folder() {
        let path = |text: &str| parse_path(text).map(|path| path.display().to_string());
        assert_eq!(path("Inbox.md").unwrap(), "Inbox.md");
        assert_eq!(path(" Notes/In box ").unwrap(), "Notes/In box.md");
        assert_eq!(path("v1.2").unwrap(), "v1.2.md");
        assert_eq!(path("a.Markdown").unwrap(), "a.Markdown");
        assert_eq!(path(" "), Err(PathProblem::Empty));
        for text in [
            "/etc/x", "../x", "a/../x", "a//b", "a/", ".hidden", "a:b", "a\\b", "./a",
        ] {
            assert_eq!(path(text), Err(PathProblem::Unsafe), "{text}");
        }
    }

    #[test]
    fn settings_from_before_there_was_an_inbox_get_the_defaults() {
        let workspace: crate::storage::WorkspaceSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(workspace.inbox, InboxSettings::default());
    }
}
