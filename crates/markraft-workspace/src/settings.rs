//! The standalone application's settings file: where the notes are, which files
//! from outside the notes folder are open, and the preferences. The file is one
//! flat JSON object per section, kept outside the notes folder.
//!
//! [`SettingsFile`] owns the file. Writes go through a thread of its own, so a
//! slow disk never holds the window.
use crate::shortcuts::ShortcutOverrides;
use crate::{
    EditorPreferences,
    fs::StoreError,
    locale::Message,
    persistence::Pending,
    storage::{
        BulletMarker, CodeFence, EditorFont, EmphasisMarker, HardBreakStyle, LineHeight, LineWidth,
        OrderedDelimiter, ParagraphSpacing, TabKey, TextCheckingPreferences,
    },
};
use futures_channel::oneshot;
use markraft_notes::locale::LanguagePreference;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc,
};
use uuid::Uuid;

/// Settings coordinates are local to the display identified by its stable UUID.
/// The last height avoids moving a short page upward before it is measured again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingsWindowPlacement {
    pub origin: [f32; 2],
    pub height: f32,
    pub display_uuid: Option<String>,
}

impl SettingsWindowPlacement {
    pub fn is_valid(&self) -> bool {
        self.origin.iter().all(|value| value.is_finite())
            && self.height.is_finite()
            && self.height > 0.
    }
}

/// Everything the Settings window sets, and what the application's own window
/// remembers. The part that a workspace in a host's window also has is `editor`.
/// In the file its fields sit beside the others, so the file keeps one flat shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Preferences {
    #[serde(flatten)]
    pub editor: EditorPreferences,
    pub auto_height: bool,
    pub hotkey: String,
    pub window_bounds: Option<[f32; 4]>,
    pub settings_window: Option<SettingsWindowPlacement>,
    /// Hide the note when another app becomes active, for quick capture.
    pub hide_on_deactivate: bool,
    /// Keep the note above other apps' windows.
    pub always_on_top: bool,
    /// The global shortcut that opens a new note. Empty turns it off.
    pub new_note_hotkey: String,
    /// The global shortcut that opens today's daily note. Empty turns it off.
    pub daily_note_hotkey: String,
    /// The global shortcut that starts an entry in the inbox note. Empty turns it off.
    pub inbox_hotkey: String,
    /// The Settings page last shown, which the window opens on next time.
    pub settings_page: String,
    /// What the note shows when the shortcut or the menu bar brings it back.
    pub summon: Summon,
    /// The note window is on every Space rather than the one it was opened on.
    pub all_spaces: bool,
    /// The note comes up on the display the pointer is on.
    pub follow_pointer: bool,
    /// Whether the application shows its icon in the menu bar. Hidden, opening the
    /// application again shows the note. Settings files written before it existed
    /// deserialize to the default, shown.
    pub menu_bar_icon: bool,
    /// The note window is left out of screenshots, recordings and shared screens.
    pub hide_from_capture: bool,
    /// What is behind the note window shows through its background, blurred.
    pub translucent: bool,
    /// The commands whose shortcuts differ from the defaults; see [`crate::shortcuts`].
    pub shortcuts: ShortcutOverrides,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            editor: EditorPreferences::default(),
            auto_height: true,
            hotkey: "Alt+N".into(),
            window_bounds: None,
            settings_window: None,
            hide_on_deactivate: false,
            always_on_top: true,
            new_note_hotkey: String::new(),
            daily_note_hotkey: String::new(),
            inbox_hotkey: String::new(),
            settings_page: String::new(),
            summon: Summon::default(),
            all_spaces: false,
            follow_pointer: false,
            menu_bar_icon: true,
            hide_from_capture: false,
            translucent: false,
            shortcuts: ShortcutOverrides::new(),
        }
    }
}

impl Preferences {
    /// Preferences for a workspace in a host's window. Everything that drives the
    /// standalone application's own window is off: its shortcuts, its place and
    /// size, and how it comes and goes.
    pub fn embedded(editor: EditorPreferences) -> Self {
        // Every field is named: a new one has to say what a host's window gets.
        Self {
            editor,
            auto_height: false,
            hotkey: String::new(),
            window_bounds: None,
            settings_window: None,
            hide_on_deactivate: false,
            always_on_top: false,
            new_note_hotkey: String::new(),
            daily_note_hotkey: String::new(),
            inbox_hotkey: String::new(),
            settings_page: String::new(),
            summon: Summon::default(),
            all_spaces: false,
            follow_pointer: false,
            menu_bar_icon: true,
            hide_from_capture: false,
            translucent: false,
            shortcuts: ShortcutOverrides::new(),
        }
    }

    /// Whether these preferences can be written as they stand: a remembered
    /// window size that is not a size refuses the write, since it would refuse
    /// the next launch.
    pub fn validate(&self) -> Result<(), StoreError> {
        if self.window_bounds.is_some_and(|bounds| {
            bounds.iter().any(|value| !value.is_finite()) || bounds[2] <= 0.0 || bounds[3] <= 0.0
        }) {
            return Err(Message::new("error.invalid-bounds").into());
        }
        if self
            .settings_window
            .as_ref()
            .is_some_and(|saved| !saved.is_valid())
        {
            return Err(Message::new("error.invalid-bounds").into());
        }
        Ok(())
    }
}

// The variant names are what the settings file stores, so they keep their shape.
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Summon {
    /// The note that was showing.
    #[default]
    LastNote,
    /// A new note, unless the one showing is still empty.
    NewNote,
    /// Today's daily note, made if it does not exist yet.
    DailyNote,
}

/// One preference as the settings window sets it: the vocabulary the window
/// speaks, with [`Pref::apply`] the one place each word meets its field. The
/// window's bounds are the window's to remember, not the settings window's to
/// set, so they have no word here. Nor have the shortcuts, where one change can
/// take a chord from another: see [`crate::shortcuts::Assignment`].
#[derive(Clone, Debug, PartialEq)]
pub enum Pref {
    TextChecking(TextCheckingPreferences),
    Language(LanguagePreference),
    Theme(Option<bool>),
    AutoHeight(bool),
    ShowWordCount(bool),
    VimMode(bool),
    EmojiCharacters(bool),
    RemoteImages(bool),
    AnimateImages(bool),
    /// Rounded and kept within [`EditorPreferences::TEXT_SIZES`].
    TextSize(f32),
    HideOnDeactivate(bool),
    AlwaysOnTop(bool),
    TabKey(TabKey),
    MarkdownShortcuts(bool),
    AutoNumberEquations(bool),
    Font(EditorFont),
    LineHeight(LineHeight),
    ParagraphSpacing(ParagraphSpacing),
    Bullet(BulletMarker),
    Fence(CodeFence),
    Emphasis(EmphasisMarker),
    Summon(Summon),
    LineWidth(LineWidth),
    AutoPair(bool),
    ConfirmDelete(bool),
    AllSpaces(bool),
    FollowPointer(bool),
    MenuBarIcon(bool),
    HideFromCapture(bool),
    Translucent(bool),
    OrderedDelimiter(OrderedDelimiter),
    HardBreak(HardBreakStyle),
    /// The settings page on screen, remembered for the next time the window opens.
    SettingsPage(String),
}

impl Pref {
    /// Write this setting into `preferences`.
    pub fn apply(self, preferences: &mut Preferences) {
        match self {
            Pref::TextChecking(settings) => preferences.editor.text_checking = settings,
            Pref::Language(language) => preferences.editor.language = language,
            Pref::Theme(mode) => preferences.editor.dark_mode = mode,
            Pref::AutoHeight(on) => preferences.auto_height = on,
            Pref::ShowWordCount(on) => preferences.editor.show_word_count = on,
            Pref::VimMode(on) => preferences.editor.vim_mode = on,
            Pref::EmojiCharacters(on) => preferences.editor.emoji_characters = on,
            Pref::RemoteImages(on) => preferences.editor.remote_images = on,
            Pref::AnimateImages(on) => preferences.editor.animate_images = on,
            Pref::TextSize(size) => {
                let range = EditorPreferences::TEXT_SIZES;
                preferences.editor.text_size = size.round().clamp(*range.start(), *range.end());
            }
            Pref::HideOnDeactivate(on) => preferences.hide_on_deactivate = on,
            Pref::AlwaysOnTop(on) => preferences.always_on_top = on,
            Pref::TabKey(key) => preferences.editor.tab_key = key,
            Pref::MarkdownShortcuts(on) => preferences.editor.markdown_shortcuts = on,
            Pref::AutoNumberEquations(on) => preferences.editor.auto_number_equations = on,
            Pref::Font(font) => preferences.editor.font = font,
            Pref::LineHeight(height) => preferences.editor.line_height = height,
            Pref::ParagraphSpacing(spacing) => preferences.editor.paragraph_spacing = spacing,
            Pref::Bullet(marker) => preferences.editor.bullet_marker = marker,
            Pref::Fence(fence) => preferences.editor.code_fence = fence,
            Pref::Emphasis(marker) => preferences.editor.emphasis_marker = marker,
            Pref::Summon(summon) => preferences.summon = summon,
            Pref::LineWidth(width) => preferences.editor.line_width = width,
            Pref::AutoPair(on) => preferences.editor.auto_pair = on,
            Pref::ConfirmDelete(on) => preferences.editor.confirm_delete = on,
            Pref::AllSpaces(on) => preferences.all_spaces = on,
            Pref::FollowPointer(on) => preferences.follow_pointer = on,
            Pref::MenuBarIcon(on) => preferences.menu_bar_icon = on,
            Pref::HideFromCapture(on) => preferences.hide_from_capture = on,
            Pref::Translucent(on) => preferences.translucent = on,
            Pref::OrderedDelimiter(delimiter) => preferences.editor.ordered_delimiter = delimiter,
            Pref::HardBreak(style) => preferences.editor.hard_break = style,
            Pref::SettingsPage(page) => preferences.settings_page = page,
        }
    }
}

/// How much this copy has been written with. Only the request for a store
/// rating reads it, so a copy that no store distributes leaves it empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// Saves counted, up to [`Usage::SAVES`].
    saves: u32,
    /// Days with a save, up to [`Usage::DAYS`].
    days: u32,
    /// The last day counted, as its number in the local calendar.
    last_day: Option<i32>,
    /// The version that last asked for a rating.
    rating_asked: Option<String>,
}

impl Usage {
    /// The saves and the days with a save after which a rating is asked for.
    const SAVES: u32 = 10;
    const DAYS: u32 = 5;

    /// Count a save made on `day`. Neither count goes past what a rating
    /// needs, so the settings file is not written for every save from then on.
    pub fn record_save(&mut self, day: i32) {
        self.saves = (self.saves + 1).min(Self::SAVES);
        if self.days < Self::DAYS && self.last_day != Some(day) {
            self.days += 1;
            self.last_day = Some(day);
        }
    }

    /// Whether to ask for a rating now: the copy has been written with enough,
    /// and `version` has not asked yet.
    pub fn rating_due(&self, version: &str) -> bool {
        self.saves >= Self::SAVES
            && self.days >= Self::DAYS
            && self.rating_asked.as_deref() != Some(version)
    }

    /// `version` has asked. It does not ask again.
    pub fn rating_asked(&mut self, version: &str) {
        self.rating_asked = Some(version.to_owned());
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Per-machine state kept outside the notes folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The folder holding the notes. Set on a normal launch to the chosen path
    /// or to `~/Documents/Markraft` when none was stored yet.
    pub notes_folder: Option<PathBuf>,
    /// The files from outside the notes folder that are open as notes.
    pub open_files: Vec<PathBuf>,
    pub preferences: Preferences,
    #[serde(skip_serializing_if = "Usage::is_empty")]
    pub usage: Usage,
    /// Where the unreadable settings file was kept when these settings had to
    /// fall back to the defaults. It belongs to this launch, not to the file, so
    /// it is never written back.
    #[serde(skip)]
    pub recovered_from: Option<PathBuf>,
}

impl Settings {
    /// A missing file is a first launch. A damaged one is set aside, not overwritten.
    pub fn read(path: &Path) -> Result<Self, StoreError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(crate::fs::describe(path, &error)),
        };
        serde_json::from_slice(&bytes).or_else(|error| {
            log::warn!("{} is not readable settings: {error}", path.display());
            let mut damaged = path.as_os_str().to_os_string();
            damaged.push(format!(".damaged-{}", Uuid::new_v4()));
            let damaged = PathBuf::from(damaged);
            fs::rename(path, &damaged).map_err(|error| crate::fs::describe(path, &error))?;
            Ok(Self {
                recovered_from: Some(damaged),
                ..Self::default()
            })
        })
    }

    /// What to say about settings that could not be read, and the unreadable
    /// file, kept aside, for the notice to show.
    pub fn recovery_notice(&self) -> Option<(Message, PathBuf)> {
        self.recovered_from
            .clone()
            .map(|damaged| (Message::new("error.settings-reset"), damaged))
    }

    pub fn write(&self, path: &Path) -> Result<(), StoreError> {
        self.preferences.validate()?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|error| {
            log::warn!("settings could not be encoded: {error}");
            Message::new("error.settings-encode")
        })?;
        crate::fs::atomic_write(path, &bytes)
    }
}

enum Job {
    Write(Box<Settings>),
    /// Answered once every write asked for before it has been tried.
    Settle(oneshot::Sender<Result<(), StoreError>>),
}

/// The settings file, and the settings it is to hold.
///
/// A change is written by a thread of this file's own, in the order the changes
/// were made. [`SettingsFile::poll`] says how the writes went, and
/// [`SettingsFile::settled`] waits for them.
pub struct SettingsFile {
    path: PathBuf,
    settings: Settings,
    /// What the newest write asked for holds. `None` while the file is missing
    /// or the newest write failed, so the next change is written whole.
    asked: Option<Settings>,
    jobs: mpsc::Sender<Job>,
    outcomes: mpsc::Receiver<Result<(), StoreError>>,
    failed: bool,
}

impl SettingsFile {
    /// Read the file at `path`. A missing file gives the defaults, and so does a
    /// damaged one, which is set aside: see [`Settings::recovery_notice`]. A file
    /// that cannot be read at all also gives the defaults, and is left as it is.
    pub fn read(path: PathBuf) -> Self {
        let existed = path.exists();
        let read = Settings::read(&path);
        if let Err(error) = &read {
            log::warn!("the settings could not be read: {error}");
        }
        // Nothing is written over a file that was there and could not be read,
        // until the person changes a setting.
        let kept = read.is_ok() && existed;
        let settings = read.unwrap_or_default();
        let asked = (kept && settings.recovered_from.is_none()).then(|| settings.clone());
        let (jobs, queue) = mpsc::channel::<Job>();
        let (report, outcomes) = mpsc::channel();
        let target = path.clone();
        let spawned = std::thread::Builder::new()
            .name("markraft-settings".into())
            .spawn(move || {
                let mut last = Ok(());
                for job in queue {
                    match job {
                        Job::Write(settings) => {
                            last = settings.write(&target);
                            if report.send(last.clone()).is_err() {
                                break;
                            }
                        }
                        Job::Settle(reply) => {
                            let _ = reply.send(last.clone());
                        }
                    }
                }
            });
        if let Err(error) = spawned {
            // Every write then fails as the channel closes, and says so.
            log::error!("the settings writer could not start: {error}");
        }
        Self {
            path,
            settings,
            asked,
            jobs,
            outcomes,
            failed: false,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The folder the file is in, where the application keeps its other state.
    pub fn directory(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }

    /// Change the settings, and write the file when that made a difference to
    /// what it holds.
    pub fn update<T>(&mut self, change: impl FnOnce(&mut Settings) -> T) -> T {
        let changed = change(&mut self.settings);
        if self.asked.as_ref() != Some(&self.settings) {
            self.asked = Some(self.settings.clone());
            if self
                .jobs
                .send(Job::Write(Box::new(self.settings.clone())))
                .is_err()
            {
                self.asked = None;
            }
        }
        changed
    }

    /// How the writes since the last call went: an error when one failed, `Ok`
    /// when one worked after a failure that was reported, and `None` otherwise.
    pub fn poll(&mut self) -> Option<Result<(), StoreError>> {
        let mut report = None;
        for outcome in self.outcomes.try_iter() {
            match outcome {
                Ok(()) if self.failed => {
                    self.failed = false;
                    report = Some(Ok(()));
                }
                Ok(()) => {}
                Err(error) => {
                    self.failed = true;
                    // The next change writes the whole file again.
                    self.asked = None;
                    report = Some(Err(error));
                }
            }
        }
        report
    }

    /// Resolves once every write asked for so far has been tried, with what the
    /// newest of them said.
    pub fn settled(&self) -> Pending<()> {
        let (reply, answer) = oneshot::channel();
        let sent = self.jobs.send(Job::Settle(reply));
        Box::pin(async move {
            let stopped = || StoreError::Worker(Message::new("error.saving-stopped"));
            sent.map_err(|_| stopped())?;
            answer.await.map_err(|_| stopped())?
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn settled(file: &SettingsFile) -> Result<(), StoreError> {
        futures_executor::block_on(file.settled())
    }

    #[test]
    fn damaged_settings_are_set_aside_with_something_to_tell_the_user() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, b"{ not json").unwrap();

        let settings = Settings::read(&path).unwrap();
        assert_eq!(settings.notes_folder, None);
        assert_eq!(settings.preferences, Preferences::default());
        let kept = settings.recovered_from.clone().expect("the file was kept");
        assert!(kept.exists());
        let (notice, shown) = settings.recovery_notice().expect("a notice");
        assert!(notice.to_string().contains("reset"), "{notice}");
        assert_eq!(shown, kept);

        // The recovery belongs to this launch: it is not written back, and the
        // settings that replace the damaged file load without a notice.
        settings.write(&path).unwrap();
        let reread = Settings::read(&path).unwrap();
        assert_eq!(reread.recovered_from, None);
        assert_eq!(reread.recovery_notice(), None);
    }

    /// Every field set to something other than its default, so a field that
    /// serialization drops or renames, or a setting aimed at the wrong field,
    /// shows up as a difference.
    fn every_preference_changed() -> Preferences {
        let mut text_checking = TextCheckingPreferences::default();
        text_checking.spelling = false;
        text_checking.grammar = true;
        text_checking.correction = true;
        text_checking.quotes = true;
        text_checking.dashes = true;
        text_checking.replacements = false;
        text_checking.links = false;
        text_checking.data_detectors = false;
        text_checking.smart_insert_delete = false;
        let mut editor = EditorPreferences::default();
        editor.text_checking = text_checking;
        editor.language = LanguagePreference::Locale("future-Language".into());
        editor.dark_mode = Some(true);
        editor.show_word_count = false;
        editor.vim_mode = true;
        editor.remote_images = false;
        editor.animate_images = false;
        editor.text_size = EditorPreferences::DEFAULT_TEXT_SIZE + 3.;
        editor.emoji_characters = true;
        editor.tab_key = TabKey::FourSpaces;
        editor.markdown_shortcuts = false;
        editor.auto_number_equations = true;
        editor.font = EditorFont::Serif;
        editor.line_height = LineHeight::Relaxed;
        editor.paragraph_spacing = ParagraphSpacing::Loose;
        editor.bullet_marker = BulletMarker::Plus;
        editor.code_fence = CodeFence::Tildes;
        editor.emphasis_marker = EmphasisMarker::Underscore;
        editor.line_width = LineWidth::Full;
        editor.auto_pair = false;
        editor.confirm_delete = false;
        editor.ordered_delimiter = OrderedDelimiter::Parenthesis;
        editor.hard_break = HardBreakStyle::Spaces;
        Preferences {
            editor,
            auto_height: false,
            hotkey: "Ctrl+Shift+M".into(),
            window_bounds: Some([1., 2., 3., 4.]),
            settings_window: Some(SettingsWindowPlacement {
                origin: [120., 80.],
                height: 420.,
                display_uuid: Some("settings-display".into()),
            }),
            hide_on_deactivate: true,
            always_on_top: false,
            new_note_hotkey: "Alt+Shift+N".into(),
            daily_note_hotkey: "Alt+Shift+D".into(),
            inbox_hotkey: "Alt+Shift+I".into(),
            settings_page: "editor".into(),
            summon: Summon::NewNote,
            all_spaces: true,
            follow_pointer: true,
            menu_bar_icon: false,
            hide_from_capture: true,
            translucent: true,
            shortcuts: ShortcutOverrides::from([("bold".into(), vec!["cmd-j".into()])]),
        }
    }

    // The fixture is only as good as its coverage: a preference added later and
    // left at its default here would pass every comparison below unseen.
    #[test]
    fn the_changed_preferences_change_every_preference() {
        let changed = serde_json::to_value(every_preference_changed()).unwrap();
        let defaults = serde_json::to_value(Preferences::default()).unwrap();
        for (key, value) in defaults.as_object().unwrap() {
            assert_ne!(&changed[key], value, "{key} is left at its default");
        }
        let checking = defaults["text_checking"].as_object().unwrap();
        for (key, value) in checking {
            assert_ne!(&changed["text_checking"][key], value, "text_checking.{key}");
        }
    }

    #[test]
    fn older_settings_keep_new_preferences_at_defaults() {
        let preferences: Preferences =
            serde_json::from_str(r#"{"markdown_shortcuts":true}"#).unwrap();
        assert!(!preferences.editor.auto_number_equations);
        assert!(preferences.settings_window.is_none());
        assert!(preferences.editor.show_word_count);
        assert!(preferences.menu_bar_icon);
        assert_eq!(preferences.editor.language, LanguagePreference::System);
        // A settings file written before the widest line height existed, and
        // before the paragraph spacing existed, still loads.
        let preferences: Preferences =
            serde_json::from_str(r#"{"line_height":"Relaxed"}"#).unwrap();
        assert_eq!(preferences.editor.line_height, LineHeight::Relaxed);
        assert_eq!(
            preferences.editor.paragraph_spacing,
            ParagraphSpacing::Normal
        );
    }

    #[test]
    fn invalid_settings_window_geometry_refuses_a_write() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        for (origin, height) in [
            ([f32::NAN, 20.], 300.),
            ([20., f32::INFINITY], 300.),
            ([20., 30.], f32::INFINITY),
            ([20., 30.], 0.),
            ([20., 30.], -1.),
        ] {
            let preferences = Preferences {
                settings_window: Some(SettingsWindowPlacement {
                    origin,
                    height,
                    display_uuid: None,
                }),
                ..Preferences::default()
            };
            assert!(preferences.validate().is_err());
            let settings = Settings {
                preferences,
                ..Settings::default()
            };
            assert!(settings.write(&path).is_err());
            assert!(!path.exists());
        }
    }

    #[test]
    fn a_rating_is_due_after_ten_saves_on_five_days_and_once_for_a_version() {
        let mut usage = Usage::default();
        // Many saves on one day are one day.
        for _ in 0..20 {
            usage.record_save(100);
        }
        assert!(!usage.rating_due("1.0.0"));
        for day in 101..104 {
            usage.record_save(day);
        }
        assert!(!usage.rating_due("1.0.0"), "four days");
        usage.record_save(104);
        assert!(usage.rating_due("1.0.0"));

        usage.rating_asked("1.0.0");
        assert!(!usage.rating_due("1.0.0"));
        assert!(usage.rating_due("1.1.0"), "the next version asks again");

        // Five days with too few saves are not enough either.
        let mut usage = Usage::default();
        for day in 0..5 {
            usage.record_save(day);
        }
        assert!(!usage.rating_due("1.0.0"));
    }

    #[test]
    fn counting_stops_where_a_rating_needs_no_more() {
        let mut usage = Usage::default();
        for day in 0..10 {
            usage.record_save(day);
            usage.record_save(day);
        }
        let full = usage.clone();
        usage.record_save(11);
        assert_eq!(usage, full, "nothing left to write to the settings file");
    }

    #[test]
    fn settings_without_use_do_not_name_it() {
        let text = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!text.contains("usage"), "{text}");
    }

    #[test]
    fn every_preference_survives_the_settings_file() {
        let preferences = every_preference_changed();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        Settings {
            preferences: preferences.clone(),
            ..Settings::default()
        }
        .write(&path)
        .unwrap();
        assert_eq!(Settings::read(&path).unwrap().preferences, preferences);
    }

    /// Every word the settings window speaks lands in its own field: a word
    /// aimed at the wrong field, or a field without a word, fails the comparison.
    #[test]
    fn every_pref_sets_its_own_field() {
        let changed = every_preference_changed();
        let editor = &changed.editor;
        let words = vec![
            Pref::TextChecking(editor.text_checking),
            Pref::Language(editor.language.clone()),
            Pref::Theme(editor.dark_mode),
            Pref::AutoHeight(changed.auto_height),
            Pref::ShowWordCount(editor.show_word_count),
            Pref::VimMode(editor.vim_mode),
            Pref::EmojiCharacters(editor.emoji_characters),
            Pref::RemoteImages(editor.remote_images),
            Pref::AnimateImages(editor.animate_images),
            Pref::TextSize(editor.text_size),
            Pref::HideOnDeactivate(changed.hide_on_deactivate),
            Pref::AlwaysOnTop(changed.always_on_top),
            Pref::TabKey(editor.tab_key),
            Pref::MarkdownShortcuts(editor.markdown_shortcuts),
            Pref::AutoNumberEquations(editor.auto_number_equations),
            Pref::Font(editor.font),
            Pref::LineHeight(editor.line_height),
            Pref::ParagraphSpacing(editor.paragraph_spacing),
            Pref::Bullet(editor.bullet_marker),
            Pref::Fence(editor.code_fence),
            Pref::Emphasis(editor.emphasis_marker),
            Pref::Summon(changed.summon),
            Pref::LineWidth(editor.line_width),
            Pref::AutoPair(editor.auto_pair),
            Pref::ConfirmDelete(editor.confirm_delete),
            Pref::AllSpaces(changed.all_spaces),
            Pref::FollowPointer(changed.follow_pointer),
            Pref::MenuBarIcon(changed.menu_bar_icon),
            Pref::HideFromCapture(changed.hide_from_capture),
            Pref::Translucent(changed.translucent),
            Pref::OrderedDelimiter(editor.ordered_delimiter),
            Pref::HardBreak(editor.hard_break),
            Pref::SettingsPage(changed.settings_page.clone()),
        ];
        let mut applied = Preferences::default();
        for word in words {
            word.apply(&mut applied);
        }
        // The window remembers its own bounds; no setting speaks for them.
        applied.window_bounds = changed.window_bounds;
        applied.settings_window = changed.settings_window.clone();
        // Shortcuts are assigned rather than set.
        applied.hotkey = changed.hotkey.clone();
        applied.new_note_hotkey = changed.new_note_hotkey.clone();
        applied.daily_note_hotkey = changed.daily_note_hotkey.clone();
        applied.inbox_hotkey = changed.inbox_hotkey.clone();
        applied.shortcuts = changed.shortcuts.clone();
        assert_eq!(applied, changed);
    }

    // A host's preferences keep every editor setting, and leave everything of
    // the standalone window off.
    #[test]
    fn a_hosts_preferences_keep_the_editor_and_leave_the_window_off() {
        let editor = every_preference_changed().editor;
        let embedded = Preferences::embedded(editor.clone());
        assert_eq!(embedded.editor, editor);
        assert!(embedded.hotkey.is_empty() && embedded.new_note_hotkey.is_empty());
        assert!(!embedded.auto_height && !embedded.always_on_top && !embedded.hide_on_deactivate);
        assert_eq!(embedded.validate(), Ok(()));
        // The settings file keeps one flat shape, which a host's copy is a part of.
        let stored = serde_json::to_value(&embedded).unwrap();
        let kept = serde_json::to_value(&editor).unwrap();
        assert!(stored.get("editor").is_none());
        for (key, value) in kept.as_object().unwrap() {
            assert_eq!(&stored[key], value, "{key}");
        }
    }

    #[test]
    fn a_text_size_is_rounded_and_kept_within_range() {
        let mut preferences = Preferences::default();
        Pref::TextSize(99.).apply(&mut preferences);
        assert_eq!(
            preferences.editor.text_size,
            *EditorPreferences::TEXT_SIZES.end()
        );
        Pref::TextSize(12.4).apply(&mut preferences);
        assert_eq!(preferences.editor.text_size, 12.);
    }

    #[test]
    fn a_change_is_written_and_an_unchanged_file_is_left_alone() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        let mut file = SettingsFile::read(path.clone());
        assert_eq!(file.directory(), directory.path());
        // A first launch writes the file, so the next one finds the folder.
        file.update(|settings| settings.notes_folder = Some("/notes".into()));
        settled(&file).unwrap();
        assert_eq!(file.poll(), None);
        let written = fs::metadata(&path).unwrap().modified().unwrap();
        drop(file);

        let mut file = SettingsFile::read(path.clone());
        assert_eq!(file.settings().notes_folder, Some("/notes".into()));
        file.update(|settings| settings.notes_folder = Some("/notes".into()));
        settled(&file).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), written);

        file.update(|settings| settings.preferences.editor.vim_mode = true);
        file.update(|settings| settings.open_files = vec!["/elsewhere/a.md".into()]);
        settled(&file).unwrap();
        let read = Settings::read(&path).unwrap();
        assert!(read.preferences.editor.vim_mode);
        assert_eq!(read.open_files, [PathBuf::from("/elsewhere/a.md")]);
    }

    #[test]
    fn a_write_that_failed_is_reported_and_the_next_change_writes_everything() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        let mut file = SettingsFile::read(path.clone());
        file.update(|settings| settings.preferences.window_bounds = Some([0., 0., f32::NAN, 1.]));
        assert!(settled(&file).is_err());
        assert!(matches!(file.poll(), Some(Err(_))));
        assert_eq!(file.poll(), None);
        assert!(!path.exists());

        file.update(|settings| settings.preferences.window_bounds = Some([0., 0., 400., 300.]));
        settled(&file).unwrap();
        assert_eq!(file.poll(), Some(Ok(())));
        assert_eq!(
            Settings::read(&path).unwrap().preferences.window_bounds,
            Some([0., 0., 400., 300.])
        );
    }

    #[test]
    fn a_damaged_file_is_replaced_by_the_first_change() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, b"{ not json").unwrap();
        let mut file = SettingsFile::read(path.clone());
        assert!(file.settings().recovery_notice().is_some());
        assert!(!path.exists());
        file.update(|_| {});
        settled(&file).unwrap();
        assert_eq!(Settings::read(&path).unwrap().recovery_notice(), None);
    }
}
