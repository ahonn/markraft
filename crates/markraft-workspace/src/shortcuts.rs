//! Every shortcut the user can change, and how a change reaches the keymap.
//!
//! The defaults are not written here: they are read from the bindings the editor and
//! the app declare, so a binding is still one edit and the Shortcuts page cannot
//! disagree with it. The settings file holds only the commands whose keys differ.
//!
//! Vim's keys are commands of their own language rather than shortcuts, and a bare key
//! types or moves the caret, so neither is in the [`catalogue`]. Neither are the keys that
//! move, select and delete, which every text field shares.

use crate::{app, platform::Shortcut, settings::Preferences};
use gpui::{Action, App, AsKeystroke, KeyBinding, KeyBindingContextPredicate, Keystroke};
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
};

/// The commands whose shortcuts the user changed: command ID to its chords, as GPUI
/// spells them (`cmd-shift-k`). No chords means no shortcut.
pub type ShortcutOverrides = BTreeMap<String, Vec<String>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Notes,
    View,
    Formatting,
    Blocks,
    Editing,
    /// What every app has, or Markraft always does. The page leaves these out; they are
    /// here for the hints that show their keys.
    Fixed,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Notes,
        Group::View,
        Group::Formatting,
        Group::Blocks,
        Group::Editing,
    ];

    /// The message ID of the group's heading.
    pub fn label(self) -> &'static str {
        match self {
            Group::Notes => "shortcuts.group-notes",
            Group::View => "shortcuts.group-view",
            Group::Formatting => "shortcuts.group-formatting",
            Group::Blocks => "shortcuts.group-blocks",
            Group::Editing => "shortcuts.group-editing",
            Group::Fixed => "",
        }
    }
}

/// One command with a shortcut to change.
pub struct Entry {
    /// What the settings file calls it, so it never changes.
    pub id: &'static str,
    /// Message ID.
    pub label: &'static str,
    pub group: Group,
    action: fn() -> Box<dyn Action>,
}

macro_rules! catalogue { ($($group:ident { $($id:literal, $label:literal => $action:expr;)* })*) => {
    static CATALOGUE: &[Entry] = &[$($(Entry {
        id: $id,
        label: $label,
        group: Group::$group,
        action: || Box::new($action),
    }),*),*];
}; }

catalogue! {
    Notes {
        "new-note", "command.new-note" => app::NewNote;
        "duplicate-note", "command.duplicate-note" => app::DuplicateNote;
        "pin-note", "command.pin-note" => app::PinNote;
        "browse-notes", "command.browse-notes" => app::Browse;
        "export-markdown", "command.export-markdown" => app::Export;
        "export-html", "command.export-html" => app::ExportHtml;
        "export-pdf", "command.export-pdf" => app::ExportPdf;
        "print", "command.print" => app::Print;
    }
    View {
        "actions", "shortcuts.all-actions" => app::Actions;
        "increase-text-size", "shortcuts.increase-text-size" => app::IncreaseTextSize;
        "decrease-text-size", "shortcuts.decrease-text-size" => app::DecreaseTextSize;
        "reset-text-size", "shortcuts.reset-text-size" => app::ResetTextSize;
    }
    Formatting {
        "bold", "command.bold" => markraft_gpui::Bold;
        "italic", "command.italic" => markraft_gpui::Italic;
        "strikethrough", "command.strikethrough" => markraft_gpui::Strikethrough;
        "inline-code", "command.inline-code" => markraft_gpui::Code;
        "link", "command.link" => app::Link;
    }
    Blocks {
        "paragraph", "command.paragraph" => markraft_gpui::Paragraph;
        "heading-1", "command.heading-1" => markraft_gpui::Heading;
        "heading-2", "command.heading-2" => markraft_gpui::Heading2;
        "heading-3", "command.heading-3" => markraft_gpui::Heading3;
        "heading-4", "command.heading-4" => markraft_gpui::Heading4;
        "heading-5", "command.heading-5" => markraft_gpui::Heading5;
        "heading-6", "command.heading-6" => markraft_gpui::Heading6;
        "quote", "command.quote" => markraft_gpui::Quote;
        "code-block", "command.code-block" => markraft_gpui::CodeBlock;
        "ordered-list", "command.ordered-list" => markraft_gpui::Ordered;
        "bullet-list", "command.bullet-list" => markraft_gpui::Bullet;
        "task-list", "command.task-list" => markraft_gpui::Task;
        "toggle-task", "command.toggle-task" => markraft_gpui::ToggleTask;
        "move-block-up", "command.move-block-up" => markraft_gpui::MoveBlockUp;
        "move-block-down", "command.move-block-down" => markraft_gpui::MoveBlockDown;
        "choose-code-language", "command.choose-code-language" => markraft_gpui::ChooseCodeLanguage;
        "copy-code-block", "command.copy-code-block" => markraft_gpui::CopyCodeBlock;
    }
    Editing {
        "copy-markdown", "command.copy-as-markdown" => app::CopyMarkdown;
        "paste-plain", "command.paste-as-plain-text" => markraft_gpui::PastePlain;
        "paste-markdown", "command.paste-as-markdown" => markraft_gpui::PasteMarkdown;
    }
    Fixed {
        "previous-note", "command.previous-note" => app::PreviousNote;
        "next-note", "command.next-note" => app::NextNote;
        "save-now", "command.save-now" => app::Save;
        "open-markdown", "command.open-markdown" => app::OpenMarkdown;
        "find", "menu.find" => app::Find;
        "find-and-replace", "menu.find-and-replace" => app::FindAndReplace;
        "find-next", "menu.find-next" => app::FindNext;
        "find-previous", "menu.find-previous" => app::FindPrevious;
        "settings", "menu.settings" => app::Settings;
        "hide-window", "command.hide-window" => app::HideWindow;
        "quit", "command.quit-markraft" => app::Quit;
        "undo", "command.undo" => markraft_gpui::Undo;
        "redo", "command.redo" => markraft_gpui::Redo;
        "cut", "menu.cut" => markraft_gpui::Cut;
        "copy", "menu.copy" => markraft_gpui::Copy;
        "paste", "menu.paste" => markraft_gpui::Paste;
        "select-all", "menu.select-all" => markraft_gpui::SelectAll;
    }
}

/// Every command by its ID. The Shortcuts page lists all but the [`Group::Fixed`] ones, in
/// this order.
pub fn catalogue() -> &'static [Entry] {
    CATALOGUE
}

/// One key with the modifiers held. Two chords are equal when they are the same keys on
/// the keyboard: GPUI reports ⇧⌘7 as `cmd-&`, which `cmd-shift-7` also spells.
#[derive(Clone, Debug)]
pub struct Chord {
    control: bool,
    alt: bool,
    shift: bool,
    platform: bool,
    key: String,
}

/// The printed key of a shifted symbol, on the US layout that shortcuts are named by.
fn printed(key: &str) -> Option<&'static str> {
    Some(match key {
        "!" => "1",
        "@" => "2",
        "#" => "3",
        "$" => "4",
        "%" => "5",
        "^" => "6",
        "&" => "7",
        "*" => "8",
        "(" => "9",
        ")" => "0",
        "~" => "`",
        "_" => "-",
        "+" => "=",
        "{" => "[",
        "}" => "]",
        "|" => "\\",
        ":" => ";",
        "\"" => "'",
        "<" => ",",
        ">" => ".",
        "?" => "/",
        _ => return None,
    })
}

/// Whether the keyboard prints symbols where the US layout does, so ⇧⌘7 may stand for
/// the `cmd-&` that GPUI reports.
static US_SYMBOLS: AtomicBool = AtomicBool::new(true);

/// Take the layout that labels are written for, by the ID the system gives it.
pub fn follow_keyboard_layout(id: &str) {
    US_SYMBOLS.store(has_us_symbols(id), Ordering::Relaxed);
}

/// Only layouts known to match count: on any other, a symbol is shown as it is typed,
/// which is right on all of them.
fn has_us_symbols(id: &str) -> bool {
    matches!(
        id.strip_prefix("com.apple.keylayout.").unwrap_or(id),
        "US" | "ABC" | "USExtended" | "USInternational-PC" | "Australian" | "Canadian"
            // Windows names a layout by its number.
            | "00000409"
    )
}

/// A key in lower case, and whether that took the ⇧ out of it. GPUI folds ⇧ into every
/// key but the letters a to z: it reports ⇧⌘Ö as `cmd-Ö`.
fn unshifted(key: &str) -> (String, bool) {
    let lower = key.to_lowercase();
    let shifted = key.chars().count() == 1 && lower != key;
    (lower, shifted)
}

impl PartialEq for Chord {
    fn eq(&self, other: &Self) -> bool {
        self.parts() == other.parts()
    }
}
impl Eq for Chord {}

impl Chord {
    /// The modifiers and the printed key, which is what two chords are compared by.
    fn parts(&self) -> (bool, bool, bool, bool, &str) {
        let printed = printed(&self.key);
        (
            self.control,
            self.alt,
            self.shift || printed.is_some(),
            self.platform,
            printed.unwrap_or(&self.key),
        )
    }

    pub fn of(keystroke: &Keystroke) -> Self {
        let held = &keystroke.modifiers;
        let (key, shifted) = unshifted(&keystroke.key);
        Self {
            control: held.control,
            alt: held.alt,
            shift: held.shift || shifted,
            platform: held.platform,
            key,
        }
    }

    /// A chord as GPUI spells it, `cmd-shift-k`. None for one with no key, or one that
    /// is a sequence.
    pub fn parse(source: &str) -> Option<Self> {
        let mut chord = Self {
            control: false,
            alt: false,
            shift: false,
            platform: false,
            key: String::new(),
        };
        let mut rest = source.trim();
        while let Some((name, after)) = rest.split_once('-') {
            match name.to_ascii_lowercase().as_str() {
                "ctrl" => chord.control = true,
                "alt" => chord.alt = true,
                "shift" => chord.shift = true,
                "cmd" | "win" | "super" => chord.platform = true,
                _ => break,
            }
            rest = after;
        }
        let one_symbol = rest.chars().count() == 1;
        let named = rest.len() > 1 && rest.chars().all(|c| c.is_ascii_alphanumeric());
        (one_symbol && !rest.contains(char::is_whitespace) || named).then(|| {
            let (key, shifted) = unshifted(rest);
            chord.key = key;
            chord.shift |= shifted;
            chord
        })
    }

    /// A chord as the global shortcuts are kept, `Alt+Shift+Slash`.
    pub fn parse_global(source: &str) -> Option<Self> {
        let mut chord = Self::parse("a")?;
        chord.key.clear();
        for part in source.split('+').map(|part| part.trim().to_uppercase()) {
            match part.as_str() {
                "CTRL" | "CONTROL" => chord.control = true,
                "ALT" | "OPTION" => chord.alt = true,
                "SHIFT" => chord.shift = true,
                "CMD" | "COMMAND" | "SUPER" => chord.platform = true,
                "CMDORCTRL" | "CMDORCONTROL" | "COMMANDORCTRL" | "COMMANDORCONTROL" => {
                    if cfg!(target_os = "macos") {
                        chord.platform = true
                    } else {
                        chord.control = true
                    }
                }
                key => {
                    let key = key
                        .strip_prefix("KEY")
                        .or_else(|| key.strip_prefix("DIGIT"))
                        .or_else(|| key.strip_prefix("ARROW"))
                        .filter(|key| !key.is_empty())
                        .unwrap_or(key);
                    chord.key = match key {
                        "BACKQUOTE" => "`",
                        "MINUS" => "-",
                        "EQUAL" => "=",
                        "BRACKETLEFT" => "[",
                        "BRACKETRIGHT" => "]",
                        "BACKSLASH" => "\\",
                        "SEMICOLON" => ";",
                        "QUOTE" => "'",
                        "COMMA" => ",",
                        "PERIOD" => ".",
                        "SLASH" => "/",
                        "ESC" => "escape",
                        other => other,
                    }
                    .to_lowercase();
                }
            }
        }
        (!chord.key.is_empty()).then_some(chord)
    }

    /// The chord as GPUI parses it and the settings file holds it.
    pub fn spelled(&self) -> String {
        // The form GPUI reports, and so matches: see [`unshifted`].
        let upper = self.key.to_uppercase();
        let folded =
            self.shift && !self.key.is_ascii() && upper != self.key && upper.chars().count() == 1;
        let mut spelled = String::new();
        for (held, name) in [
            (self.control, "ctrl-"),
            (self.alt, "alt-"),
            (self.shift && !folded, "shift-"),
            (self.platform, "cmd-"),
        ] {
            if held {
                spelled.push_str(name);
            }
        }
        spelled + if folded { &upper } else { &self.key }
    }

    /// Whether ⇧ is held, on its own or folded into the symbol it gives.
    pub fn is_shifted(&self) -> bool {
        self.parts().2
    }

    /// Whether the key is left to typing, to moving the caret, or to the control that
    /// has the keyboard: one with neither ⌃, ⌥ nor ⌘. A function key is free, and so is
    /// ⇧ with a key that types nothing.
    pub fn is_fixed(&self) -> bool {
        if self.control || self.alt || self.platform {
            return false;
        }
        let function = self
            .key
            .strip_prefix('f')
            .is_some_and(|number| number.parse::<u8>().is_ok());
        let shifted = self.shift
            && matches!(
                self.key.as_str(),
                "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown" | "enter"
            );
        !(function || shifted)
    }

    /// The keys as they are read: `⇧⌘7`, or `Ctrl+Shift+7` on Windows.
    pub fn label(&self) -> String {
        self.label_on(US_SYMBOLS.load(Ordering::Relaxed))
    }

    fn label_on(&self, us_symbols: bool) -> String {
        let (control, alt, mut shift, platform, mut key) = self.parts();
        if !us_symbols {
            (shift, key) = (self.shift, &self.key);
        }
        let windows = cfg!(windows);
        let mut keys = Vec::new();
        for (held, mac, other) in [
            (control, "⌃", "Ctrl"),
            (alt, "⌥", "Alt"),
            (shift, "⇧", "Shift"),
            (platform, "⌘", "Win"),
        ] {
            if held {
                keys.push(if windows { other } else { mac }.to_owned());
            }
        }
        let named = match key {
            "up" => "↑",
            "down" => "↓",
            "left" => "←",
            "right" => "→",
            "space" => "Space",
            "home" if windows => "Home",
            "end" if windows => "End",
            "pageup" if windows => "PgUp",
            "pagedown" if windows => "PgDn",
            "enter" if windows => "Enter",
            "backspace" if windows => "Backspace",
            "delete" if windows => "Delete",
            "escape" if windows => "Esc",
            "tab" if windows => "Tab",
            "home" => "↖",
            "end" => "↘",
            "pageup" => "⇞",
            "pagedown" => "⇟",
            "enter" => "↩",
            "backspace" => "⌫",
            "delete" => "⌦",
            "escape" => "⎋",
            "tab" => "⇥",
            _ => "",
        };
        keys.push(if named.is_empty() {
            key.to_uppercase()
        } else {
            named.to_owned()
        });
        keys.join(if windows { "+" } else { "" })
    }
}

/// The one chord of `binding`, unless it is a sequence.
fn chord_of(binding: &KeyBinding) -> Option<Chord> {
    match binding.keystrokes() {
        [key] => Some(Chord::of(key.as_keystroke())),
        _ => None,
    }
}

/// The command a binding is a shortcut of: one in the catalogue, by a key it may give up.
fn command_of(binding: &KeyBinding) -> Option<(&'static Entry, Chord)> {
    static BY_ACTION: LazyLock<HashMap<&'static str, usize>> = LazyLock::new(|| {
        CATALOGUE
            .iter()
            .enumerate()
            .map(|(index, entry)| ((entry.action)().name(), index))
            .collect()
    });
    let chord = chord_of(binding).filter(|chord| !chord.is_fixed())?;
    let index = *BY_ACTION.get(binding.action().name())?;
    Some((&CATALOGUE[index], chord))
}

/// The chords each command has before any change, one for each set of keys.
static DEFAULTS: LazyLock<HashMap<&'static str, Vec<Chord>>> = LazyLock::new(|| {
    let mut owned: Vec<(&'static str, Chord)> = Vec::new();
    // The editor's come last, as the deeper context: where both bind a chord, as Windows
    // does with some of them, the later one is the one that runs.
    for binding in app::app_key_bindings()
        .iter()
        .chain(&markraft_gpui::key_bindings())
    {
        if let Some((entry, chord)) = command_of(binding) {
            owned.retain(|(_, taken)| *taken != chord);
            owned.push((entry.id, chord));
        }
    }
    let mut defaults: HashMap<_, Vec<_>> = HashMap::new();
    for (id, chord) in owned {
        defaults.entry(id).or_default().push(chord);
    }
    defaults
});

pub fn default_chords(id: &str) -> &'static [Chord] {
    DEFAULTS.get(id).map_or(&[], Vec::as_slice)
}

/// Whether the chord always does what it does now: a key left to typing, one bound to a
/// command that is not the user's to change, or one macOS gives every app.
pub fn is_reserved(chord: &Chord) -> bool {
    static RESERVED: LazyLock<Vec<Chord>> = LazyLock::new(|| {
        let editable = |id: &str| {
            CATALOGUE
                .iter()
                .any(|entry| entry.id == id && entry.group != Group::Fixed)
        };
        let free: Vec<_> = DEFAULTS
            .iter()
            .filter(|(id, _)| editable(id))
            .flat_map(|(_, chords)| chords)
            .collect();
        let system: &[&str] = if cfg!(windows) {
            &["alt-f4", "alt-space"]
        } else {
            &[
                "cmd-h",
                "cmd-alt-h",
                "cmd-m",
                "cmd-shift-q",
                "cmd-alt-shift-q",
                "ctrl-cmd-q",
                "cmd-alt-escape",
            ]
        };
        app::app_key_bindings()
            .iter()
            .chain(&markraft_gpui::key_bindings())
            .filter_map(chord_of)
            .chain(system.iter().filter_map(|key| Chord::parse(key)))
            .filter(|chord| !free.contains(&chord))
            .collect()
    });
    chord.is_fixed() || RESERVED.contains(chord)
}

/// The chords `overrides` gives `id`, leaving out what cannot be read or used.
fn changed(overrides: &ShortcutOverrides, id: &str) -> Option<Vec<Chord>> {
    if !CATALOGUE
        .iter()
        .any(|entry| entry.id == id && entry.group != Group::Fixed)
    {
        return None;
    }
    let mut chords: Vec<Chord> = Vec::new();
    for chord in overrides
        .get(id)?
        .iter()
        .filter_map(|key| Chord::parse(key))
    {
        if !is_reserved(&chord) && !chords.contains(&chord) {
            chords.push(chord);
        }
    }
    Some(chords)
}

/// The chords that run `id`. A default steps aside for a command the user gave the same
/// chord, which a later version's new default would otherwise take back.
pub fn chords(overrides: &ShortcutOverrides, id: &str) -> Vec<Chord> {
    if let Some(chords) = changed(overrides, id) {
        return chords;
    }
    default_chords(id)
        .iter()
        .filter(|chord| {
            !CATALOGUE.iter().any(|other| {
                changed(overrides, other.id).is_some_and(|taken| taken.contains(chord))
            })
        })
        .cloned()
        .collect()
}

/// The shortcut shown beside a command, empty for none.
pub fn label(overrides: &ShortcutOverrides, id: &str) -> String {
    chords(overrides, id)
        .first()
        .map(Chord::label)
        .unwrap_or_default()
}

/// Give `id` these chords, keeping nothing where they are the ones it has anyway.
pub fn set(overrides: &mut ShortcutOverrides, id: &str, chords: &[Chord]) {
    let default = default_chords(id);
    if chords.len() == default.len() && default.iter().all(|chord| chords.contains(chord)) {
        overrides.remove(id);
    } else {
        overrides.insert(id.to_owned(), chords.iter().map(Chord::spelled).collect());
    }
}

/// What a chord can belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    Global(Shortcut),
    /// By [`Entry::id`].
    Command(&'static str),
}

impl Owner {
    /// Message ID.
    pub fn label(self) -> &'static str {
        match self {
            Owner::Global(Shortcut::Toggle) => "settings.toggle-shortcut",
            Owner::Global(Shortcut::NewNote) => "settings.new-note-shortcut",
            Owner::Global(Shortcut::DailyNote) => "settings.daily-note-shortcut",
            Owner::Global(Shortcut::Inbox) => "settings.inbox-shortcut",
            Owner::Command(id) => CATALOGUE
                .iter()
                .find(|entry| entry.id == id)
                .map_or("", |entry| entry.label),
        }
    }

    pub fn chords(self, preferences: &Preferences) -> Vec<Chord> {
        match self {
            Owner::Global(which) => Chord::parse_global(global(preferences, which))
                .into_iter()
                .collect(),
            Owner::Command(id) => chords(&preferences.shortcuts, id),
        }
    }

    /// Set the chords in `preferences`. A global shortcut has one at most, and it is
    /// only ever taken away here: the recorder writes its own.
    fn release(self, chord: &Chord, preferences: &mut Preferences) {
        match self {
            Owner::Global(which) => global_mut(preferences, which).clear(),
            Owner::Command(id) => {
                let kept: Vec<_> = chords(&preferences.shortcuts, id)
                    .into_iter()
                    .filter(|held| held != chord)
                    .collect();
                set(&mut preferences.shortcuts, id, &kept);
            }
        }
    }
}

pub fn global(preferences: &Preferences, which: Shortcut) -> &str {
    match which {
        Shortcut::Toggle => &preferences.hotkey,
        Shortcut::NewNote => &preferences.new_note_hotkey,
        Shortcut::DailyNote => &preferences.daily_note_hotkey,
        Shortcut::Inbox => &preferences.inbox_hotkey,
    }
}

pub fn global_mut(preferences: &mut Preferences, which: Shortcut) -> &mut String {
    match which {
        Shortcut::Toggle => &mut preferences.hotkey,
        Shortcut::NewNote => &mut preferences.new_note_hotkey,
        Shortcut::DailyNote => &mut preferences.daily_note_hotkey,
        Shortcut::Inbox => &mut preferences.inbox_hotkey,
    }
}

/// Everything but `except` that `chord` already runs.
pub fn owners(preferences: &Preferences, chord: &Chord, except: Owner) -> Vec<Owner> {
    Shortcut::ALL
        .into_iter()
        .map(Owner::Global)
        .chain(CATALOGUE.iter().map(|entry| Owner::Command(entry.id)))
        .filter(|owner| *owner != except && owner.chords(preferences).contains(chord))
        .collect()
}

/// A change to one shortcut, as the Shortcuts page asks for it.
#[derive(Clone, Debug, PartialEq)]
pub enum Assignment {
    /// As the settings file keeps it; empty for none.
    Global(Shortcut, String),
    Command(&'static str, Vec<Chord>),
}

impl Assignment {
    pub fn owner(&self) -> Owner {
        match self {
            Assignment::Global(which, _) => Owner::Global(*which),
            Assignment::Command(id, _) => Owner::Command(id),
        }
    }

    fn wanted(&self) -> Vec<Chord> {
        match self {
            Assignment::Global(_, shortcut) => Chord::parse_global(shortcut).into_iter().collect(),
            Assignment::Command(_, chords) => chords.clone(),
        }
    }

    /// Each chord it asks for that something else has, and what has it.
    pub fn conflicts(&self, preferences: &Preferences) -> Vec<(Chord, Owner)> {
        self.wanted()
            .into_iter()
            .flat_map(|chord| {
                owners(preferences, &chord, self.owner())
                    .into_iter()
                    .map(move |owner| (chord.clone(), owner))
            })
            .collect()
    }

    /// Take the chords it asks for from whatever else has them.
    pub fn release_others(&self, preferences: &mut Preferences) {
        for (chord, owner) in self.conflicts(preferences) {
            owner.release(&chord, preferences);
        }
    }

    pub fn apply(self, preferences: &mut Preferences) {
        match self {
            Assignment::Global(which, shortcut) => *global_mut(preferences, which) = shortcut,
            Assignment::Command(id, chords) => set(&mut preferences.shortcuts, id, &chords),
        }
    }
}

/// The keymap as it was before the first change, which each change starts from.
struct Unchanged(Vec<KeyBinding>);
impl gpui::Global for Unchanged {}

/// Make the keymap what `overrides` asks for. Only the application calls it, once every
/// default binding is registered: it replaces the whole keymap, which in a host's window
/// is the host's.
pub fn apply(overrides: &ShortcutOverrides, cx: &mut App) {
    if !cx.has_global::<Unchanged>() {
        if overrides.is_empty() {
            return;
        }
        let bindings = cx.key_bindings().borrow().bindings().cloned().collect();
        cx.set_global(Unchanged(bindings));
    }
    let unchanged = cx.global::<Unchanged>().0.clone();
    let mut bindings = Vec::with_capacity(unchanged.len());
    let mut placed: Vec<&'static str> = Vec::new();
    for binding in &unchanged {
        let Some((entry, _)) = command_of(binding) else {
            bindings.push(binding.clone());
            continue;
        };
        let wanted = chords(overrides, entry.id);
        if wanted == default_chords(entry.id) {
            placed.push(entry.id);
            bindings.push(binding.clone());
            continue;
        }
        // New chords go where the command's own were, so what is registered later and
        // wins, such as vim, still does. They apply everywhere the old ones did, and stand
        // in the order the page lists them: the menu bar shows the first.
        if !placed.contains(&entry.id) {
            placed.push(entry.id);
            let defaults: Vec<_> = unchanged
                .iter()
                .filter_map(|binding| {
                    command_of(binding)
                        .filter(|(other, _)| other.id == entry.id)
                        .map(|(_, chord)| (chord, binding))
                })
                .collect();
            let mut contexts: Vec<Option<Rc<KeyBindingContextPredicate>>> = Vec::new();
            for (_, binding) in &defaults {
                let context = binding.predicate();
                if !contexts.contains(&context) {
                    contexts.push(context);
                }
            }
            for chord in &wanted {
                let held = bindings.len();
                bindings.extend(
                    defaults
                        .iter()
                        .filter(|(default, _)| default == chord)
                        .map(|(_, binding)| (*binding).clone()),
                );
                if bindings.len() == held {
                    for context in &contexts {
                        bindings.extend(load(chord, entry, context.clone(), cx));
                    }
                }
            }
        }
    }
    let window = KeyBindingContextPredicate::parse("WorkspaceView")
        .ok()
        .map(Rc::new);
    for entry in CATALOGUE.iter().filter(|entry| !placed.contains(&entry.id)) {
        for chord in chords(overrides, entry.id) {
            bindings.extend(load(&chord, entry, window.clone(), cx));
        }
    }
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
}

fn load(
    chord: &Chord,
    entry: &Entry,
    context: Option<Rc<KeyBindingContextPredicate>>,
    cx: &App,
) -> Option<KeyBinding> {
    let keys = chord.spelled();
    KeyBinding::load(&keys, (entry.action)(), context, false, None, cx)
        .inspect_err(|error| log::warn!("the shortcut {keys} was skipped: {error}"))
        .ok()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn chord(source: &str) -> Chord {
        Chord::parse(source).unwrap_or_else(|| panic!("{source} is a chord"))
    }

    #[gpui::test]
    fn the_menu_bar_is_given_the_shortcut_shown_first(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            cx.bind_keys(app::app_key_bindings());
            let changed = ["f5", "cmd-p", "cmd-j"].map(str::to_owned).to_vec();
            apply(&[("browse-notes".to_owned(), changed)].into(), cx);
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            let bound: Vec<_> = keymap
                .bindings_for_action(&app::Browse)
                .filter_map(chord_of)
                .collect();
            assert_eq!(bound, ["f5", "cmd-p", "cmd-j"].map(chord));
        });
    }

    #[test]
    fn standard_shortcuts_are_reserved_and_the_apps_own_are_not() {
        for fixed in [
            "cmd-c",
            "cmd-v",
            "cmd-z",
            "cmd-a",
            "cmd-s",
            "cmd-w",
            "cmd-o",
            "cmd-f",
            "cmd-g",
            "cmd-shift-g",
            "cmd-[",
            "cmd-]",
            "shift-enter",
            "cmd-left",
            "alt-shift-right",
            "alt-backspace",
        ] {
            let chord = chord(markraft_gpui::shortcut_key(fixed));
            assert!(is_reserved(&chord), "{fixed}");
        }
        #[cfg(not(windows))]
        for fixed in ["cmd-q", "cmd-,", "cmd-h", "cmd-m", "ctrl-a", "ctrl-k"] {
            assert!(is_reserved(&chord(fixed)), "{fixed}");
        }
        for entry in CATALOGUE {
            for chord in default_chords(entry.id) {
                assert_eq!(
                    is_reserved(chord),
                    entry.group == Group::Fixed,
                    "{}",
                    entry.id
                );
            }
        }
        assert!(!is_reserved(&chord("ctrl-alt-j")));
    }

    #[test]
    fn a_settings_file_cannot_move_a_fixed_shortcut_or_take_its_keys() {
        let copy = default_chords("copy")[0].clone();
        let overrides = ShortcutOverrides::from([
            ("copy".to_owned(), vec!["cmd-j".to_owned()]),
            ("bold".to_owned(), vec![copy.spelled()]),
        ]);
        assert_eq!(chords(&overrides, "copy"), [copy]);
        assert_eq!(chords(&overrides, "bold"), []);
    }

    #[test]
    fn commands_have_ids_and_labels_of_their_own() {
        let english = crate::locale::I18n::english();
        for (index, entry) in CATALOGUE.iter().enumerate() {
            for other in &CATALOGUE[index + 1..] {
                assert_ne!(entry.id, other.id);
                assert_ne!((entry.action)().name(), (other.action)().name());
            }
            assert_ne!(english.text(entry.label), entry.label, "{}", entry.id);
        }
    }

    #[test]
    fn the_defaults_do_not_conflict() {
        let preferences = Preferences::default();
        for entry in CATALOGUE {
            for chord in default_chords(entry.id) {
                assert_eq!(
                    owners(&preferences, chord, Owner::Command(entry.id)),
                    [],
                    "{}",
                    chord.spelled()
                );
            }
        }
    }

    #[test]
    fn a_shifted_symbol_is_the_key_it_is_printed_on() {
        assert_eq!(chord("cmd-&"), chord("cmd-shift-7"));
        assert_ne!(chord("cmd-7"), chord("cmd-shift-7"));
        assert_eq!(chord("cmd--").key, "-");
        assert_eq!(chord("cmd--").spelled(), "cmd--");
        assert_eq!(Chord::parse_global("Alt+Shift+Slash"), Some(chord("alt-?")));
        assert_eq!(Chord::parse_global("Alt+N"), Some(chord("alt-n")));
        assert_eq!(Chord::parse_global(""), None);
        for unusable in ["", "cmd-", "g g", "cmd-k cmd-b", "nonsense-k"] {
            assert_eq!(Chord::parse(unusable), None, "{unusable}");
        }
    }

    // GPUI reports ⇧⌘Ö as `cmd-Ö`, and matches only that spelling.
    #[test]
    fn a_shifted_letter_outside_ascii_keeps_its_shift() {
        let shifted = Chord::of(&Keystroke::parse("cmd-Ö").unwrap());
        assert_ne!(shifted, chord("cmd-ö"));
        assert_eq!(shifted, chord("cmd-shift-ö"));
        assert_eq!(shifted.spelled(), "cmd-Ö");
        assert_eq!(chord(&shifted.spelled()), shifted);
        assert_eq!(chord("cmd-ö").spelled(), "cmd-ö");
        assert_eq!(chord("cmd-K"), chord("cmd-shift-k"));
        assert_eq!(chord("cmd-K").spelled(), "shift-cmd-k");
        #[cfg(not(windows))]
        assert_eq!(shifted.label(), "⇧⌘Ö");
    }

    #[test]
    fn a_symbol_is_shown_as_typed_where_the_layout_moves_it() {
        for (id, us) in [
            ("com.apple.keylayout.US", true),
            ("com.apple.keylayout.ABC", true),
            ("com.apple.keylayout.ABC-AZERTY", false),
            ("com.apple.keylayout.French", false),
            ("00000409", true),
            ("0000040C", false),
        ] {
            assert_eq!(has_us_symbols(id), us, "{id}");
        }
        #[cfg(not(windows))]
        for (key, us, other) in [
            ("cmd-:", "⇧⌘;", "⌘:"),
            ("cmd-&", "⇧⌘7", "⌘&"),
            ("cmd-shift-k", "⇧⌘K", "⇧⌘K"),
        ] {
            assert_eq!(chord(key).label_on(true), us);
            assert_eq!(chord(key).label_on(false), other);
        }
    }

    #[test]
    fn typing_keys_are_fixed() {
        for fixed in [
            "a",
            "shift-a",
            "enter",
            "tab",
            "shift-tab",
            "escape",
            "left",
            "?",
        ] {
            assert!(chord(fixed).is_fixed(), "{fixed}");
        }
        for free in [
            "cmd-a",
            "ctrl-a",
            "alt-up",
            "f5",
            "shift-left",
            "shift-enter",
        ] {
            assert!(!chord(free).is_fixed(), "{free}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn a_label_reads_as_the_menu_bar_writes_it() {
        assert_eq!(chord("cmd-alt-shift-v").label(), "⌥⇧⌘V");
        assert_eq!(chord("cmd-&").label(), "⇧⌘7");
        assert_eq!(chord("cmd-enter").label(), "⌘↩");
        assert_eq!(chord("cmd-f5").label(), "⌘F5");
        let none = ShortcutOverrides::new();
        assert_eq!(label(&none, "reset-text-size"), "⇧⌘0");
        assert_eq!(chords(&none, "reset-text-size").len(), 1);
        assert_eq!(label(&none, "print"), "");
    }

    #[test]
    fn setting_the_defaults_again_keeps_nothing() {
        let mut overrides = ShortcutOverrides::new();
        set(&mut overrides, "bold", &[chord("cmd-j")]);
        assert_eq!(chords(&overrides, "bold"), [chord("cmd-j")]);
        set(&mut overrides, "bold", &[]);
        assert_eq!(chords(&overrides, "bold"), []);
        set(&mut overrides, "bold", default_chords("bold"));
        assert!(overrides.is_empty());
    }

    #[test]
    fn a_hand_edited_file_loses_only_what_cannot_be_read() {
        let overrides = ShortcutOverrides::from([
            (
                "bold".to_owned(),
                ["cmd-", "x", "cmd-j", "cmd-j"].map(str::to_owned).to_vec(),
            ),
            ("gone".to_owned(), vec!["cmd-m".to_owned()]),
        ]);
        assert_eq!(chords(&overrides, "bold"), [chord("cmd-j")]);
    }

    #[test]
    fn a_default_steps_aside_for_the_users_own_shortcut() {
        let italic = default_chords("italic")[0].clone();
        let overrides = ShortcutOverrides::from([("bold".to_owned(), vec![italic.spelled()])]);
        assert_eq!(chords(&overrides, "bold"), [italic]);
        assert_eq!(chords(&overrides, "italic"), []);
    }

    #[test]
    fn a_conflict_names_what_has_the_chord_and_replacing_takes_only_that() {
        let mut preferences = Preferences::default();
        let toggle = Assignment::Command("bold", vec![chord("alt-n")]);
        assert_eq!(
            toggle.conflicts(&preferences),
            [(chord("alt-n"), Owner::Global(Shortcut::Toggle))]
        );
        let new_note = default_chords("new-note")[0].clone();
        let global = Assignment::Global(
            Shortcut::DailyNote,
            if cfg!(windows) { "Ctrl+N" } else { "Cmd+N" }.into(),
        );
        assert_eq!(
            global.conflicts(&preferences),
            [(new_note, Owner::Command("new-note"))]
        );
        global.release_others(&mut preferences);
        global.clone().apply(&mut preferences);
        assert_eq!(global.conflicts(&preferences), []);
        assert_eq!(chords(&preferences.shortcuts, "new-note"), []);
        assert_eq!(preferences.shortcuts.len(), 1);
        // Its own chord is no conflict.
        let same = Assignment::Command("bold", default_chords("bold").to_vec());
        assert_eq!(same.conflicts(&preferences), []);
    }
}
