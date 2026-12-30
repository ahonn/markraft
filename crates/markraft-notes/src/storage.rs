//! Local note-library persistence owned by the application, never by the editor.
use crate::doc;
use crate::fs::StoreError;
use crate::locale::LanguagePreference;
use crate::locale::Message;
use markraft_core::Node;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

/// Native prose services are shared across notes; code remains literal.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct TextCheckingPreferences {
    pub spelling: bool,
    pub grammar: bool,
    pub correction: bool,
    pub quotes: bool,
    pub dashes: bool,
    pub replacements: bool,
    pub links: bool,
    pub data_detectors: bool,
    pub smart_insert_delete: bool,
}

impl Default for TextCheckingPreferences {
    fn default() -> Self {
        Self {
            spelling: true,
            grammar: false,
            correction: false,
            quotes: false,
            dashes: false,
            replacements: true,
            links: true,
            data_detectors: true,
            smart_insert_delete: true,
        }
    }
}

/// One switch of [`TextCheckingPreferences`], as a menu item or a native
/// panel names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextCheckingSetting {
    SmartInsertDelete,
    Spelling,
    Grammar,
    Correction,
    Quotes,
    Dashes,
    Replacements,
    Links,
    DataDetectors,
}

impl TextCheckingPreferences {
    pub fn get(&self, setting: TextCheckingSetting) -> bool {
        let mut settings = *self;
        *settings.slot(setting)
    }

    pub fn set(&mut self, setting: TextCheckingSetting, value: bool) {
        *self.slot(setting) = value;
    }

    fn slot(&mut self, setting: TextCheckingSetting) -> &mut bool {
        match setting {
            TextCheckingSetting::SmartInsertDelete => &mut self.smart_insert_delete,
            TextCheckingSetting::Spelling => &mut self.spelling,
            TextCheckingSetting::Grammar => &mut self.grammar,
            TextCheckingSetting::Correction => &mut self.correction,
            TextCheckingSetting::Quotes => &mut self.quotes,
            TextCheckingSetting::Dashes => &mut self.dashes,
            TextCheckingSetting::Replacements => &mut self.replacements,
            TextCheckingSetting::Links => &mut self.links,
            TextCheckingSetting::DataDetectors => &mut self.data_detectors,
        }
    }
}

/// Folder name under `Documents` used when Settings has no notes folder yet.
pub const DEFAULT_NOTES_FOLDER_NAME: &str = "Markraft";

/// The user's home directory: `HOME`, or `USERPROFILE` on Windows.
pub fn user_home() -> Option<PathBuf> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// `~/Documents/Markraft` for the current user, when a home directory is available.
pub fn default_notes_folder() -> Option<PathBuf> {
    Some(default_notes_folder_in(&user_home()?))
}

/// Notes folder used for a fresh install under `home`.
pub fn default_notes_folder_in(home: &Path) -> PathBuf {
    home.join("Documents").join(DEFAULT_NOTES_FOLDER_NAME)
}

/// Create `directory` if needed and return its canonical path.
pub fn ensure_notes_folder(directory: &Path) -> Result<PathBuf, StoreError> {
    fs::create_dir_all(directory).map_err(|error| crate::fs::describe(directory, &error))?;
    fs::canonicalize(directory).map_err(|error| crate::fs::describe(directory, &error))
}

/// Pick the notes folder for this launch: `--dir`, then Settings, then the default.
///
/// `--dir` and the default are created when missing. A path already stored in
/// Settings is left alone so a missing vault surfaces as an error instead of
/// silently falling back to Documents/Markraft.
pub fn resolve_notes_folder(
    override_dir: Option<PathBuf>,
    settings_folder: Option<PathBuf>,
    home: Option<&Path>,
) -> Result<PathBuf, StoreError> {
    if let Some(path) = override_dir {
        return ensure_notes_folder(&path);
    }
    if let Some(path) = settings_folder {
        return Ok(path);
    }
    let home = home.ok_or_else(|| Message::new("error.home-missing"))?;
    ensure_notes_folder(&default_notes_folder_in(home))
}

/// Whether `settings` already records `folder` (same path, allowing non-canonical forms).
pub fn notes_folder_matches(settings: Option<&Path>, folder: &Path) -> bool {
    let Some(settings) = settings else {
        return false;
    };
    if settings == folder {
        return true;
    }
    match (fs::canonicalize(settings), fs::canonicalize(folder)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

const LIBRARY_VERSION: u32 = 2;

/// The preferences of a workspace in a host's window: how notes read, how
/// Markdown is written and what the editor does as the person types. The host
/// sets them, and keeps them when the workspace reports a change. What belongs to
/// the standalone application's own window, such as its shortcuts and its place
/// on the screen, is not here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct EditorPreferences {
    pub text_checking: TextCheckingPreferences,
    /// Requested display language; old settings continue to follow the system.
    pub language: LanguagePreference,
    pub dark_mode: Option<bool>,
    pub show_word_count: bool,
    /// Modal editing in the note editors. Settings written before it existed
    /// deserialize to `false`.
    pub vim_mode: bool,
    /// Whether notes fetch the remote images they show. Settings written before
    /// it existed deserialize to the default, on.
    pub remote_images: bool,
    /// Whether an animated image plays while the pointer rests on it. Settings
    /// written before it existed deserialize to the default, on.
    pub animate_images: bool,
    /// The note's body text size in points; headings and spacing scale with it.
    pub text_size: f32,
    /// Whether the emoji menu and `:name:` write the emoji character rather than its
    /// shortcode. Off by default: shortcodes are written.
    pub emoji_characters: bool,
    /// What Tab inserts in a code block.
    pub tab_key: TabKey,
    /// Whether typing `# `, `- `, `> ` and the like at the start of a line turns it
    /// into that block.
    pub markdown_shortcuts: bool,
    /// Number display formulas in document order; manual tags work in either mode.
    pub auto_number_equations: bool,
    /// The typeface of the note's prose; code keeps its monospaced one.
    pub font: EditorFont,
    pub line_height: LineHeight,
    /// The space between blocks. Settings written before it existed deserialize
    /// to the default, Normal.
    pub paragraph_spacing: ParagraphSpacing,
    /// The marker a list made from the toolbar or the `/` menu is written with. One
    /// typed at the start of a line keeps the marker typed.
    pub bullet_marker: BulletMarker,
    /// The fence a code block made from the toolbar or the `/` menu is written with.
    pub code_fence: CodeFence,
    /// The delimiter ⌘I and ⌘B write: `*` or `_`, doubled for strong.
    pub emphasis_marker: EmphasisMarker,
    /// How wide a line of the note may run before it wraps.
    pub line_width: LineWidth,
    /// Typing an opening bracket or quote writes its closing one too.
    pub auto_pair: bool,
    /// Moving a note to the Trash asks first.
    pub confirm_delete: bool,
    /// The delimiter a numbered list made from the toolbar or the `/` menu takes.
    pub ordered_delimiter: OrderedDelimiter,
    /// How a line break inside a paragraph is written.
    pub hard_break: HardBreakStyle,
}
impl Default for EditorPreferences {
    fn default() -> Self {
        Self {
            text_checking: TextCheckingPreferences::default(),
            language: LanguagePreference::default(),
            dark_mode: None,
            show_word_count: true,
            vim_mode: false,
            remote_images: true,
            animate_images: true,
            text_size: Self::DEFAULT_TEXT_SIZE,
            emoji_characters: false,
            tab_key: TabKey::default(),
            markdown_shortcuts: true,
            auto_number_equations: false,
            font: EditorFont::default(),
            line_height: LineHeight::default(),
            paragraph_spacing: ParagraphSpacing::default(),
            bullet_marker: BulletMarker::default(),
            code_fence: CodeFence::default(),
            emphasis_marker: EmphasisMarker::default(),
            line_width: LineWidth::default(),
            auto_pair: true,
            confirm_delete: true,
            ordered_delimiter: OrderedDelimiter::default(),
            hard_break: HardBreakStyle::default(),
        }
    }
}
impl EditorPreferences {
    pub const DEFAULT_TEXT_SIZE: f32 = 14.;
    pub const TEXT_SIZES: std::ops::RangeInclusive<f32> = 11.0..=24.0;

    /// The markers that new lists and code blocks are written with.
    pub fn markers(&self) -> crate::doc::Markers {
        crate::doc::Markers {
            bullet: self.bullet_marker.char(),
            ordered: self.ordered_delimiter.char(),
            fence: self.code_fence.char(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum LineWidth {
    Narrow,
    #[default]
    Normal,
    /// As wide as the window.
    Full,
}

impl LineWidth {
    /// The longest a line may run, in multiples of the text size: 36 and 50 em are
    /// about 504 and 700 points at 14 pt, the latter a common readable length.
    pub fn ems(self) -> Option<f32> {
        match self {
            LineWidth::Narrow => Some(36.),
            LineWidth::Normal => Some(50.),
            LineWidth::Full => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum OrderedDelimiter {
    #[default]
    Period,
    Parenthesis,
}

impl OrderedDelimiter {
    pub fn char(self) -> char {
        match self {
            OrderedDelimiter::Period => '.',
            OrderedDelimiter::Parenthesis => ')',
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HardBreakStyle {
    /// `\` at the end of the line, which shows.
    #[default]
    Backslash,
    /// Two trailing spaces, which do not.
    Spaces,
}

impl HardBreakStyle {
    /// The break the Markdown writer spells for this style.
    pub fn markdown(self) -> markraft_commonmark::HardBreak {
        match self {
            HardBreakStyle::Backslash => markraft_commonmark::HardBreak::Backslash,
            HardBreakStyle::Spaces => markraft_commonmark::HardBreak::Spaces,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum TabKey {
    #[default]
    Tab,
    TwoSpaces,
    FourSpaces,
}

impl TabKey {
    pub fn text(self) -> &'static str {
        match self {
            TabKey::Tab => "\t",
            TabKey::TwoSpaces => "  ",
            TabKey::FourSpaces => "    ",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum EditorFont {
    #[default]
    System,
    Serif,
    Rounded,
    Mono,
}

impl EditorFont {
    /// The family GPUI shapes it with: each is one of the system's own designs, so
    /// every Mac has it.
    pub fn family(self) -> &'static str {
        match self {
            EditorFont::System => system_ui_font(),
            EditorFont::Serif => serif_font(),
            EditorFont::Rounded => rounded_font(),
            EditorFont::Mono => mono_font(),
        }
    }
}

#[cfg(not(windows))]
fn system_ui_font() -> &'static str {
    ".SystemUIFont"
}
#[cfg(windows)]
fn system_ui_font() -> &'static str {
    "Segoe UI"
}
#[cfg(not(windows))]
fn serif_font() -> &'static str {
    ".AppleSystemUIFontSerif"
}
#[cfg(windows)]
fn serif_font() -> &'static str {
    "Georgia"
}
#[cfg(not(windows))]
fn rounded_font() -> &'static str {
    ".AppleSystemUIFontRounded"
}
#[cfg(windows)]
fn rounded_font() -> &'static str {
    "Segoe UI"
}
#[cfg(not(windows))]
fn mono_font() -> &'static str {
    ".AppleSystemUIFontMonospaced"
}
#[cfg(windows)]
fn mono_font() -> &'static str {
    "Consolas"
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum LineHeight {
    Tight,
    #[default]
    Normal,
    Relaxed,
    Loose,
}

impl LineHeight {
    /// Line height as a multiple of the text size.
    pub fn ratio(self) -> f32 {
        match self {
            LineHeight::Tight => 1.35,
            LineHeight::Normal => 1.5,
            LineHeight::Relaxed => 1.7,
            LineHeight::Loose => 1.9,
        }
    }
}

/// How far apart the note's blocks stand: paragraphs, code blocks, tables, quotes,
/// and a list from what comes before and after it. The space under a heading keeps
/// its size, and the space above a heading is added to this one. The lines of one
/// list keep theirs, closed up only so far as never to stand further apart than
/// the blocks around them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ParagraphSpacing {
    Tight,
    #[default]
    Normal,
    Relaxed,
    Loose,
}

impl ParagraphSpacing {
    /// The space between blocks as a multiple of the theme's, at the same text size.
    pub fn factor(self) -> f32 {
        match self {
            ParagraphSpacing::Tight => 0.5,
            ParagraphSpacing::Normal => 1.,
            ParagraphSpacing::Relaxed => 1.6,
            ParagraphSpacing::Loose => 2.2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum BulletMarker {
    #[default]
    Dash,
    Star,
    Plus,
}

impl BulletMarker {
    pub fn char(self) -> char {
        match self {
            BulletMarker::Dash => '-',
            BulletMarker::Star => '*',
            BulletMarker::Plus => '+',
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum CodeFence {
    #[default]
    Backticks,
    Tildes,
}

impl CodeFence {
    pub fn char(self) -> char {
        match self {
            CodeFence::Backticks => '`',
            CodeFence::Tildes => '~',
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum EmphasisMarker {
    #[default]
    Star,
    Underscore,
}

impl EmphasisMarker {
    pub fn char(self) -> char {
        match self {
            EmphasisMarker::Star => '*',
            EmphasisMarker::Underscore => '_',
        }
    }
}

/// A document and its local UI state. Paths never depend on the displayed title.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: String,
    pub document: Node,
    /// Host-defined display name, independent of Markdown headings.
    pub title_override: Option<String>,
    /// Backend-defined unique identity, for example `daily:2026-10-08`.
    pub logical_key: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub deleted_at: Option<u64>,
    pub pinned: bool,
    /// Absolute location, independent of the displayed title.
    pub path: Option<PathBuf>,
    pub read_only: Option<Message>,
    pub conflicted: bool,
}

impl Note {
    /// The target of a wiki link to a record with this ID. A record has no file
    /// name to be linked by, and its title is not unique.
    pub fn record_link(id: &str) -> String {
        format!("{RECORD_LINK}{id}")
    }
    /// The ID that a wiki link target names, when it links a record by ID.
    pub fn linked_record(target: &str) -> Option<&str> {
        target.strip_prefix(RECORD_LINK)
    }
    /// Whether this version says what `other` says: the same text, given title and
    /// logical key. A pin is where a note sits in a list, not what it says.
    pub fn says_the_same(&self, other: &Note) -> bool {
        self.document == other.document
            && self.title_override == other.title_override
            && self.logical_key == other.logical_key
    }
    /// Whether storage would keep this version exactly as it keeps `other`:
    /// what [`Self::says_the_same`] compares, and the pin.
    pub fn same_record(&self, other: &Note) -> bool {
        self.says_the_same(other) && self.pinned == other.pinned
    }
    /// Whether the note holds nothing at all. A file Markraft could not read comes
    /// back like this: it has a name and a reason, but never became a document.
    pub fn document_is_empty(&self) -> bool {
        crate::doc::is_blank(&self.document)
    }
    pub fn title(&self) -> String {
        title_of(self.title_override.as_deref(), &self.document)
    }

    /// The note's file name without its extension, which copies of the note
    /// are named after. A note without a file goes by its title.
    pub fn file_stem(&self) -> String {
        match self.path.as_deref().and_then(Path::file_stem) {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => self.title().replace(['/', ':'], "-"),
        }
    }

    /// The note's file name with `extension` in place of its own, for a copy of
    /// it in another format.
    pub fn file_name(&self, extension: &str) -> String {
        format!("{}.{extension}", self.file_stem())
    }

    /// User-visible fallback titles are localized without changing file names. A
    /// note with nothing to title it but a file, such as a daily note made from no
    /// template, goes by the file's name, as the title bar names it.
    pub fn title_message(&self) -> Message {
        if self.title_override.is_some() || doc::title_line(&self.document).is_some() {
            return self.title().into();
        }
        match self.path.as_deref().and_then(Path::file_stem) {
            Some(stem) => stem.to_string_lossy().into_owned().into(),
            None => Message::new("error.untitled-note"),
        }
    }

    pub fn display_title(&self, i18n: &crate::locale::I18n) -> String {
        self.title_message().render(i18n)
    }

    /// Where the file is, as a search matches it: the path under the notes folder
    /// when it is inside one, and otherwise the file's own name.
    pub fn location(&self, root: Option<&Path>) -> Option<String> {
        let path = self.path.as_ref()?;
        match root.and_then(|root| path.strip_prefix(root).ok()) {
            Some(relative) => Some(relative.display().to_string()),
            None => Some(path.file_name()?.to_string_lossy().into_owned()),
        }
    }
}

/// What a note is called: the name its host gave it, or the first line it says.
pub(crate) fn title_of(title_override: Option<&str>, document: &Node) -> String {
    if let Some(title) = title_override {
        return title.to_owned();
    }
    doc::title_line(document)
        .as_deref()
        .unwrap_or("Untitled")
        .graphemes(true)
        .take(64)
        .collect()
}

/// What begins the target of a wiki link that names a record by ID.
const RECORD_LINK: &str = "note:";

#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    pub version: u32,
    pub active_id: String,
    pub notes: Vec<Note>,
    pub workspace: WorkspaceSettings,
    /// Explicit user deletion intent. Absence from a snapshot never means deletion.
    pub deletions: HashMap<String, Note>,
    /// Per-note generations allow receipts to clear only the snapshot they saved.
    pub changes: HashMap<String, u64>,
    pub(crate) generation: u64,
    pub(crate) search_index: SearchIndex,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SearchIndex(Arc<Mutex<HashMap<String, SearchEntry>>>);
impl PartialEq for SearchIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
#[derive(Clone, Debug)]
struct SearchEntry {
    document: Node,
    /// What the note says, as a reader sees it.
    plain: String,
    /// `plain` in lower case, which is what a query is matched against.
    text: String,
    title: String,
    /// The title a host gave the note, which neither its text nor its path says.
    given_title: Option<String>,
}
impl SearchEntry {
    fn of(note: &Note) -> Self {
        let plain = doc::plain_text(&note.document);
        Self {
            document: note.document.clone(),
            text: plain.to_lowercase(),
            plain,
            title: note.title().to_lowercase(),
            given_title: note.title_override.clone(),
        }
    }
}

impl SearchEntry {
    /// The entry for `note`, made again when the note has changed since.
    fn current<'a>(index: &'a mut HashMap<String, SearchEntry>, note: &Note) -> &'a SearchEntry {
        let entry = index
            .entry(note.id.clone())
            .or_insert_with(|| SearchEntry::of(note));
        if entry.document != note.document || entry.given_title != note.title_override {
            *entry = SearchEntry::of(note);
        }
        entry
    }
}

/// The bytes of `text` that its lower-case form holds at `lowered`. Lower case
/// can be longer or shorter than the character it came from, so the offsets of
/// the two differ.
fn original_range(text: &str, lowered: Range<usize>) -> Option<Range<usize>> {
    let (mut at, mut start, mut end) = (0, None, None);
    for (offset, character) in text.char_indices() {
        if start.is_none() && at >= lowered.start {
            start = Some(offset);
        }
        if at >= lowered.end {
            end = Some(offset);
            break;
        }
        at += character.to_lowercase().map(char::len_utf8).sum::<usize>();
    }
    Some(start?..end.unwrap_or(text.len()))
}

/// How wide a character is beside a Latin letter: 2 for the ideographs,
/// syllables and pictographs that fill a square, and 1 for the rest.
fn columns_of(grapheme: &str) -> usize {
    match grapheme.chars().next() {
        Some(first) if first >= '\u{2E80}' || ('\u{1100}'..='\u{11FF}').contains(&first) => 2,
        _ => 1,
    }
}

/// One line of a note with the part of it a search matched.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Excerpt {
    /// The line, shortened at both ends where it is long. A shortened end
    /// carries an ellipsis.
    pub text: String,
    /// The bytes of `text` that matched.
    pub matched: Range<usize>,
}

impl Excerpt {
    /// How much of the line is kept before the match, in the columns a
    /// terminal would give it: a row is narrow, and the match has to be in
    /// the part of it that shows.
    const LEAD: usize = 16;
    /// How many characters are kept from the start of the match on. A row cuts
    /// what does not fit, so this only bounds what is handed over.
    const TAIL: usize = 160;

    /// The line of `text` holding `matched`, cut between whole characters as a
    /// reader counts them.
    fn around(text: &str, matched: Range<usize>) -> Excerpt {
        let line_start = text[..matched.start].rfind('\n').map_or(0, |at| at + 1);
        let line_end = text[matched.start..]
            .find('\n')
            .map_or(text.len(), |at| matched.start + at);
        let matched = matched.start..matched.end.min(line_end);
        let before = text[line_start..matched.start].trim_start();
        let mut columns = 0;
        let lead = before
            .grapheme_indices(true)
            .rev()
            .find(|(_, grapheme)| {
                columns += columns_of(grapheme);
                columns > Self::LEAD
            })
            .map_or(0, |(at, grapheme)| at + grapheme.len());
        let after = &text[matched.start..line_end];
        let tail = after
            .grapheme_indices(true)
            .nth(Self::TAIL)
            .map_or(after.len(), |(at, _)| at)
            .max(matched.len());
        let mut excerpt = String::new();
        if lead > 0 {
            excerpt.push('…');
        }
        // A cut inside a word drops what is left of the word, where the kept
        // part has a space to start again from.
        let kept = &before[lead..];
        let inside_word = before[..lead]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace());
        let kept = match kept.find(char::is_whitespace) {
            Some(space) if inside_word => &kept[space..],
            _ => kept,
        };
        excerpt.push_str(kept.trim_start());
        let start = excerpt.len();
        excerpt.push_str(&after[..tail]);
        if tail < after.len() {
            excerpt.push('…');
        }
        Excerpt {
            text: excerpt,
            matched: start..start + matched.len(),
        }
    }
}

impl Default for Library {
    fn default() -> Self {
        let mut library = Self {
            version: LIBRARY_VERSION,
            active_id: String::new(),
            notes: Vec::new(),
            workspace: WorkspaceSettings::default(),
            deletions: HashMap::new(),
            changes: HashMap::new(),
            generation: 0,
            search_index: SearchIndex::default(),
        };
        library.new_note(doc::empty());
        library
    }
}

impl Library {
    /// Current committed library generation, for immutable export snapshots.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn active_note(&self) -> &Note {
        self.note(&self.active_id)
            .expect("the library always has an active note")
    }

    pub fn note(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    pub fn new_note(&mut self, document: Node) -> String {
        let id = Uuid::new_v4().to_string();
        let now = timestamp();
        self.notes.push(Note {
            id: id.clone(),
            document,
            title_override: None,
            logical_key: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            pinned: false,
            path: None,
            read_only: None,
            conflicted: false,
        });
        self.active_id.clone_from(&id);
        self.mark_changed(&id);
        id
    }

    /// Take a note as another program left it on disk, replacing any note with its id.
    pub fn adopt(&mut self, note: Note) {
        self.changes.remove(&note.id);
        self.deletions.remove(&note.id);
        match self
            .notes
            .iter_mut()
            .find(|existing| existing.id == note.id)
        {
            Some(existing) => *existing = note,
            None => self.notes.push(note),
        }
        self.ensure_active();
    }

    pub fn remove(&mut self, id: &str) {
        self.changes.remove(id);
        self.deletions.remove(id);
        self.notes.retain(|note| note.id != id);
        self.ensure_active();
    }

    /// The active note must exist; otherwise open the most recent one, or a new one
    /// when none is left.
    fn ensure_active(&mut self) {
        if self.note(&self.active_id).is_some() {
            return;
        }
        match self.search("", None).first().map(|note| note.id.clone()) {
            Some(id) => self.active_id = id,
            None => {
                self.new_note(doc::empty());
            }
        }
    }

    pub fn select(&mut self, id: &str) -> bool {
        if self.note(id).is_some() {
            self.active_id = id.to_owned();
            true
        } else {
            false
        }
    }

    /// Remove the note from the library. The file is trashed by the store on save.
    pub fn delete(&mut self, id: &str) -> bool {
        let Some(index) = self.notes.iter().position(|note| note.id == id) else {
            return false;
        };
        let note = self.notes.remove(index);
        self.deletions.insert(id.to_owned(), note);
        self.mark_changed(id);
        self.ensure_active();
        true
    }

    /// Put back a note whose deletion the store refused. Its file was never
    /// touched, so there is nothing left to save for it.
    pub fn restore_deleted(&mut self, id: &str) -> bool {
        let Some(note) = self.deletions.remove(id) else {
            return false;
        };
        self.changes.remove(id);
        self.notes.push(note);
        self.ensure_active();
        true
    }

    pub fn mark_changed(&mut self, id: &str) {
        self.generation += 1;
        self.changes.insert(id.to_owned(), self.generation);
    }

    pub fn acknowledge_saved(&mut self, changes: &[(String, u64)]) {
        for (id, generation) in changes {
            if self.changes.get(id) == Some(generation) {
                self.changes.remove(id);
                self.deletions.remove(id);
            }
        }
    }

    /// A permissions notification changes editability, not the local document or
    /// the generation of an outstanding save.
    pub fn update_read_only(&mut self, id: &str, value: Option<Message>) {
        if let Some(note) = self.notes.iter_mut().find(|note| note.id == id) {
            note.read_only = value;
        }
    }

    pub fn set_document(&mut self, id: &str, document: Node) -> bool {
        let Some(note) = self.notes.iter_mut().find(|note| note.id == id) else {
            return false;
        };
        if note.read_only.is_some() || note.document == document {
            return false;
        }
        note.document = document;
        note.updated_at = timestamp();
        self.mark_changed(id);
        true
    }

    /// Notes matching `query`, by what they say, by a title their host gave them or by
    /// where their file is. A file's name can differ from its note's title, so a search has
    /// to reach both; `root` is the notes folder, which is what makes a match read like the
    /// path the Browse row shows.
    pub fn search(&self, query: &str, root: Option<&Path>) -> Vec<&Note> {
        let query = query.trim().to_lowercase();
        let mut index = self
            .search_index
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // Keep only live entries; snapshots share the cache, but each entry verifies
        // its document before use, so an older snapshot cannot produce stale results.
        let live: HashSet<_> = self.notes.iter().map(|note| note.id.as_str()).collect();
        index.retain(|id, _| live.contains(id.as_str()));
        let mut matches = Vec::new();
        for note in &self.notes {
            let rank = if query.is_empty() {
                0
            } else {
                let entry = SearchEntry::current(&mut index, note);
                // A title taken from the text is matched there, and a placeholder
                // title is not something the note says.
                let titled = entry.given_title.is_some() && entry.title.contains(&query);
                let found = titled
                    || entry.text.contains(&query)
                    || note
                        .location(root)
                        .is_some_and(|path| path.to_lowercase().contains(&query));
                if !found {
                    continue;
                }
                if entry.title == query {
                    0
                } else if entry.title.starts_with(&query) {
                    1
                } else if entry.title.contains(&query) {
                    2
                } else {
                    3
                }
            };
            matches.push((rank, note));
        }
        drop(index);
        matches.sort_by(|(a_rank, a), (b_rank, b)| {
            a_rank
                .cmp(b_rank)
                .then(b.pinned.cmp(&a.pinned))
                .then(b.updated_at.cmp(&a.updated_at))
                .then(a.id.cmp(&b.id))
        });
        matches.into_iter().map(|(_, note)| note).collect()
    }

    /// The line of the note `id` that first says `query`, for a search result
    /// whose row would not otherwise show why the note is listed. `None` when
    /// the note's title or its file's location already holds the query, and
    /// when the note does not say it at all.
    pub fn excerpt(&self, id: &str, query: &str, root: Option<&Path>) -> Option<Excerpt> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return None;
        }
        let note = self.note(id)?;
        let mut index = self
            .search_index
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let entry = SearchEntry::current(&mut index, note);
        let shown = entry.title.contains(&query)
            || note
                .location(root)
                .is_some_and(|path| path.to_lowercase().contains(&query));
        if shown {
            return None;
        }
        let lowered = entry.text.find(&query)?;
        let matched = original_range(&entry.plain, lowered..lowered + query.len())?;
        Some(Excerpt::around(&entry.plain, matched))
    }

    pub fn validate(&self) -> Result<(), StoreError> {
        if self.version != LIBRARY_VERSION {
            return Err(Message::new("error.library-version").into());
        }
        let mut ids = HashSet::new();
        if self
            .notes
            .iter()
            .any(|note| note.id.is_empty() || !ids.insert(&note.id))
        {
            return Err(Message::new("error.duplicate-notes").into());
        }
        if self.note(&self.active_id).is_none() {
            return Err(Message::new("error.active-note-missing").into());
        }
        Ok(())
    }
}

#[doc(hidden)]
pub fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

/// The default is assets beside the note, created only on insertion.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AttachmentPolicy {
    #[default]
    Default,
    WorkspaceFolder(PathBuf),
}

impl AttachmentPolicy {
    /// The folder, relative to the workspace, that holds every note's images; none
    /// when each note keeps its own `assets` folder beside it.
    pub fn folder(&self) -> Option<&Path> {
        match self {
            AttachmentPolicy::Default => None,
            AttachmentPolicy::WorkspaceFolder(relative) => Some(relative),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct WorkspaceSettings {
    pub new_note_directory: PathBuf,
    pub attachments: AttachmentPolicy,
    /// What a new note's file is called when it is first written.
    pub new_note_name: NoteNaming,
    /// What a pasted or dropped image's copy is called.
    pub image_name: ImageNaming,
    /// Where daily notes go, what they are called and what they start as.
    pub daily: crate::daily::DailySettings,
    /// Where the inbox note is and how entries are added to it.
    pub inbox: crate::inbox::InboxSettings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ImageNaming {
    /// `image-<uuid>`: never the same twice, and saying nothing.
    #[default]
    RandomId,
    /// The note's name and the local time, `Meeting notes 2026-09-24 10.21.05`.
    NoteAndDate,
}

/// How a new note's file is named. Either way the name is given once, when the note
/// is first written, and never follows later edits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum NoteNaming {
    /// Its first line, as a title.
    #[default]
    FirstLine,
    /// The local date and time it was created, `2026-09-23 14.05`.
    DateTime,
}

/// Said when disk won over edits that were then kept as a conflicted copy.
pub fn conflict_kept() -> Message {
    Message::new("error.conflict-kept")
}

/// Conflict notices distinguish one note from several without embedding a count.
pub fn conflicts_kept(count: usize) -> Message {
    if count == 1 {
        conflict_kept()
    } else {
        Message::new("error.conflicts-kept").arg("count", count.to_string())
    }
}

/// Things the user should be told once, noticed where there is no interface to
/// show them in: on the way to the first window, or on the save worker's thread.
/// Whoever can show them drains them.
#[derive(Clone, Debug, Default)]
pub struct Notices(Arc<Mutex<Vec<Message>>>);

impl Notices {
    /// Repeats are dropped: the same file is read again on every refresh.
    pub fn raise(&self, text: Message) {
        if let Ok(mut pending) = self.0.lock()
            && !pending.contains(&text)
        {
            pending.push(text);
        }
    }

    /// Everything raised since the last call.
    pub fn take(&self) -> Vec<Message> {
        self.0
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn permissions_updates_preserve_unsaved_document_generation() {
        let mut library = Library::default();
        let id = library.active_id.clone();
        library.set_document(&id, doc::from_markdown("Unsaved local text"));
        let generation = library.changes[&id];
        library.update_read_only(&id, Some("Read only".into()));
        assert_eq!(library.changes[&id], generation);
        assert_eq!(
            doc::plain_text(&library.note(&id).unwrap().document),
            "Unsaved local text"
        );
        library.update_read_only(&id, None);
        assert_eq!(library.changes[&id], generation);
    }

    #[test]
    fn receipts_clear_only_the_generation_they_saved() {
        let mut library = Library::default();
        let id = library.active_id.clone();
        library.set_document(&id, doc::from_markdown("First"));
        let receipt = vec![(id.clone(), library.changes[&id])];
        library.set_document(&id, doc::from_markdown("Second"));
        library.acknowledge_saved(&receipt);
        assert!(library.changes.contains_key(&id));
        let receipt = vec![(id.clone(), library.changes[&id])];
        library.acknowledge_saved(&receipt);
        assert!(!library.changes.contains_key(&id));
        library.delete(&id);
        assert!(library.deletions.contains_key(&id));
        library.acknowledge_saved(&receipt);
        assert!(library.deletions.contains_key(&id));
    }

    #[test]
    fn cached_search_recomputes_changed_documents_and_keeps_ranking() {
        let mut library = Library::default();
        let first = library.active_id.clone();
        library.set_document(&first, doc::from_markdown("# Alpha\n\nBody"));
        let second = library.new_note(doc::from_markdown("# Alphabet"));
        assert_eq!(library.search("alpha", None)[0].id, first);
        library.set_document(&first, doc::from_markdown("# Renamed\n\nOmega"));
        assert_eq!(library.search("alpha", None)[0].id, second);
        assert_eq!(library.search("omega", None)[0].id, first);
        let older = library.clone();
        library.set_document(&first, doc::from_markdown("# Later"));
        assert!(library.search("omega", None).is_empty());
        assert_eq!(older.search("omega", None)[0].id, first);
        assert!(library.search("omega", None).is_empty());
    }

    #[test]
    fn notes_can_be_created_searched_and_deleted_without_losing_unicode() {
        let mut library = Library::default();
        let initial = library.active_id.clone();
        let document = doc::from_markdown("# 中文 👩🏽‍💻\n\n- [x] **Idea** é");
        let id = library.new_note(document.clone());
        assert_eq!(library.active_note().title(), "中文 👩🏽‍💻");
        assert_eq!(library.search("IDEA", None)[0].document, document);
        assert!(library.delete(&id));
        assert!(!library.select(&id));
        assert_eq!(library.active_id, initial);
        assert!(library.search("👩🏽‍💻", None).is_empty());
        assert!(library.delete(&initial));
        assert_eq!(library.search("", None).len(), 1);
        assert_eq!(library.active_note().document, doc::empty());
    }

    // A note with nothing to title it goes by a placeholder, which is not something
    // it says. A title that a host gave is in neither its text nor its path.
    #[test]
    fn a_search_reaches_a_given_title_but_not_the_placeholder() {
        let mut library = Library::default();
        let blank = library.active_id.clone();
        assert_eq!(library.active_note().title(), "Untitled");
        assert!(library.search("untitled", None).is_empty());
        library.notes[0].title_override = Some("Quarterly plan".into());
        assert_eq!(library.search("quarterly", None)[0].id, blank);
        library.notes[0].title_override = Some("Renamed".into());
        assert!(library.search("quarterly", None).is_empty());
        library.notes[0].title_override = None;
        assert!(library.search("renamed", None).is_empty());
    }

    #[test]
    fn a_search_puts_the_note_titled_by_it_first() {
        let mut library = Library::default();
        let titled = library.new_note(doc::from_markdown("hello world"));
        let starts = library.new_note(doc::from_markdown("hello world tour"));
        // Written last, so recency alone would put it first.
        let mentions = library.new_note(doc::from_markdown("links\n\nsee [[hello world]]"));
        for note in &mut library.notes {
            note.updated_at = if note.id == mentions {
                3
            } else if note.id == starts {
                2
            } else {
                1
            };
        }
        let order: Vec<_> = library
            .search("Hello World", None)
            .iter()
            .map(|note| note.id.clone())
            .collect();
        assert_eq!(order, [titled, starts, mentions]);
    }

    #[test]
    fn notes_are_found_by_where_their_file_is_as_well_as_by_what_they_say() {
        let root = PathBuf::from("/Users/someone/Notes");
        let mut library = Library::default();
        let filed = library.new_note(doc::from_markdown("# Standup\n\nagenda"));
        library
            .notes
            .iter_mut()
            .find(|n| n.id == filed)
            .unwrap()
            .path = Some(root.join("Work/Clients/quarterly-review.md"));
        let loose = library.new_note(doc::from_markdown("# Elsewhere"));
        library
            .notes
            .iter_mut()
            .find(|n| n.id == loose)
            .unwrap()
            .path = Some(PathBuf::from("/tmp/scratch-pad.md"));

        fn live(library: &Library, root: &Path, query: &str) -> Vec<String> {
            library
                .search(query, Some(root))
                .iter()
                .map(|note| note.id.clone())
                .collect()
        }
        // By file name, by a directory on the way to it, and case-insensitively.
        assert_eq!(
            live(&library, &root, "quarterly"),
            std::slice::from_ref(&filed)
        );
        assert_eq!(
            live(&library, &root, "CLIENTS"),
            std::slice::from_ref(&filed)
        );
        assert_eq!(
            live(&library, &root, "work/clients"),
            std::slice::from_ref(&filed)
        );
        // Outside the folder only the file's own name is matched, not its folders.
        assert_eq!(
            live(&library, &root, "scratch-pad"),
            std::slice::from_ref(&loose)
        );
        assert!(live(&library, &root, "tmp").is_empty());
        assert_eq!(
            live(&library, &root, "agenda"),
            std::slice::from_ref(&filed)
        );
        assert!(library.delete(&filed));
        assert!(live(&library, &root, "quarterly").is_empty());
    }

    #[test]
    fn fallback_titles_translate_without_changing_persistent_names_or_user_titles() {
        let i18n =
            crate::locale::I18n::for_preference(&LanguagePreference::Locale("zh-Hant".into()));
        let mut library = Library::default();
        let id = library.active_id.clone();
        let note = library.note(&id).unwrap();
        assert_eq!(note.title(), "Untitled");
        assert_eq!(note.display_title(&i18n), "未命名");
        library.set_document(&id, doc::from_markdown("Untitled"));
        assert_eq!(library.note(&id).unwrap().display_title(&i18n), "Untitled");
    }

    #[test]
    fn a_title_skips_leading_markup_and_falls_back_to_untitled() {
        let mut library = Library::default();
        let html = library.new_note(doc::from_markdown("<div class=\"card\">\n\nReal title\n"));
        assert_eq!(library.note(&html).unwrap().title(), "Real title");
        let markup = library.new_note(doc::from_markdown("<hr/>"));
        assert_eq!(library.note(&markup).unwrap().title(), "Untitled");
    }

    #[test]
    fn a_copy_is_named_after_the_file_and_otherwise_the_title() {
        let mut library = Library::default();
        let id = library.new_note(doc::from_markdown("# Trip: day 1/2\n"));
        let note = library.note(&id).unwrap();
        assert_eq!(note.file_name("pdf"), "Trip- day 1-2.pdf");
        let note = library.notes.iter_mut().find(|note| note.id == id).unwrap();
        note.path = Some(PathBuf::from("/notes/2026 plans.v2.md"));
        assert_eq!(note.file_name("html"), "2026 plans.v2.html");
    }

    #[test]
    fn default_notes_folder_lives_under_documents() {
        let home = Path::new("/Users/someone");
        assert_eq!(
            default_notes_folder_in(home),
            PathBuf::from("/Users/someone/Documents/Markraft")
        );
    }

    #[test]
    fn resolve_prefers_override_then_settings_then_default() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let override_dir = root.path().join("override");
        let settings_dir = root.path().join("settings-vault");
        fs::create_dir_all(&settings_dir).unwrap();

        let resolved = resolve_notes_folder(
            Some(override_dir.clone()),
            Some(settings_dir.clone()),
            Some(&home),
        )
        .unwrap();
        assert_eq!(resolved, fs::canonicalize(&override_dir).unwrap());
        assert!(override_dir.is_dir());

        let resolved = resolve_notes_folder(None, Some(settings_dir.clone()), Some(&home)).unwrap();
        assert_eq!(resolved, settings_dir);

        let resolved = resolve_notes_folder(None, None, Some(&home)).unwrap();
        let expected = default_notes_folder_in(&home);
        assert_eq!(resolved, fs::canonicalize(&expected).unwrap());
        assert!(expected.is_dir());
    }

    #[test]
    fn resolve_does_not_create_a_missing_settings_folder() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("gone");
        let resolved = resolve_notes_folder(None, Some(missing.clone()), None).unwrap();
        assert_eq!(resolved, missing);
        assert!(!missing.exists());
    }

    #[test]
    fn resolve_requires_home_when_falling_back_to_the_default() {
        let error = resolve_notes_folder(None, None, None).unwrap_err();
        assert!(error.to_string().contains("HOME"), "{error}");
    }

    #[test]
    fn notes_folder_matches_canonical_and_literal_paths() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("notes");
        fs::create_dir_all(&folder).unwrap();
        let canonical = fs::canonicalize(&folder).unwrap();
        assert!(notes_folder_matches(Some(&folder), &canonical));
        assert!(notes_folder_matches(Some(&canonical), &folder));
        assert!(!notes_folder_matches(None, &folder));
        assert!(!notes_folder_matches(
            Some(&root.path().join("other")),
            &folder
        ));
    }

    #[test]
    fn line_heights_widen_in_the_order_they_are_listed() {
        let listed = [
            LineHeight::Tight,
            LineHeight::Normal,
            LineHeight::Relaxed,
            LineHeight::Loose,
        ];
        assert!(
            listed
                .windows(2)
                .all(|pair| pair[0].ratio() < pair[1].ratio())
        );
        for height in listed {
            let saved = serde_json::to_string(&height).unwrap();
            assert_eq!(serde_json::from_str::<LineHeight>(&saved).unwrap(), height);
        }
    }

    #[test]
    fn paragraph_spacings_widen_in_the_order_they_are_listed() {
        let listed = [
            ParagraphSpacing::Tight,
            ParagraphSpacing::Normal,
            ParagraphSpacing::Relaxed,
            ParagraphSpacing::Loose,
        ];
        assert!(
            listed
                .windows(2)
                .all(|pair| pair[0].factor() < pair[1].factor())
        );
        assert_eq!(ParagraphSpacing::default().factor(), 1.);
        for spacing in listed {
            let saved = serde_json::to_string(&spacing).unwrap();
            assert_eq!(
                serde_json::from_str::<ParagraphSpacing>(&saved).unwrap(),
                spacing
            );
        }
    }

    #[test]
    fn notices_are_taken_once_and_never_repeat_themselves() {
        let notices = Notices::default();
        notices.raise("A note could not be read.".into());
        notices.raise("A note could not be read.".into());
        notices.raise("The settings were reset.".into());
        assert_eq!(
            notices
                .take()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["A note could not be read.", "The settings were reset."]
        );
        assert!(notices.take().is_empty());
    }

    /// A library whose one note says `markdown`.
    fn library_saying(markdown: &str) -> (Library, String) {
        let mut library = Library::default();
        let id = library.active_id.clone();
        library.set_document(&id, doc::from_markdown(markdown));
        (library, id)
    }

    fn excerpt_of(markdown: &str, query: &str) -> Option<(String, String)> {
        let (library, id) = library_saying(markdown);
        let excerpt = library.excerpt(&id, query, None)?;
        let matched = excerpt.text[excerpt.matched.clone()].to_owned();
        Some((excerpt.text, matched))
    }

    #[test]
    fn an_excerpt_is_the_line_that_first_says_the_query() {
        let note = "Title\n\nfirst line\n\nThe **Budget** is due.\n\nbudget again";
        assert_eq!(
            excerpt_of(note, "budget"),
            Some(("The Budget is due.".into(), "Budget".into()))
        );
        // What the row already shows needs no excerpt.
        assert_eq!(excerpt_of(note, "title"), None);
        assert_eq!(excerpt_of(note, "absent"), None);
        assert_eq!(excerpt_of(note, "  "), None);
    }

    #[test]
    fn a_long_line_is_cut_between_whole_characters() {
        let lead = "界".repeat(40);
        let family = "👨‍👩‍👧";
        let note = format!("Title\n\n{lead}{family}needle{}", "x".repeat(400));
        let (text, matched) = excerpt_of(&note, "NEEDLE").expect("an excerpt");
        assert_eq!(matched, "needle");
        assert!(
            text.starts_with(&format!("…{}{family}needle", "界".repeat(7))),
            "{text}"
        );
        assert!(text.ends_with("x…") && text.chars().count() < 200, "{text}");
    }

    #[test]
    fn a_long_line_starts_again_at_a_word() {
        let note = "Title\n\nA long line that reaches the quarterly budget 2026 figure.";
        assert_eq!(
            excerpt_of(note, "2026"),
            Some(("…budget 2026 figure.".into(), "2026".into()))
        );
    }

    #[test]
    fn a_match_is_found_where_lower_case_changes_length() {
        // `İ` is two bytes and its lower case is three.
        let (text, matched) = excerpt_of("Title\n\nİİİ Straße", "straße").expect("an excerpt");
        assert_eq!((text.as_str(), matched.as_str()), ("İİİ Straße", "Straße"));
    }
}
