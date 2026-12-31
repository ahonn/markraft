//! What a workspace is drawn with: the colours a host may give it, and how the
//! note and the controls around it are arranged.

use gpui::{Hsla, Pixels, Rgba, px, rgb, rgba};
use markraft_gpui::EditorStyle;

/// How the title band, the note and the footer share the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum WorkspaceLayout {
    /// The note fills the window. The controls float over its first and last
    /// lines, and the corner buttons fade while the pointer is elsewhere.
    #[default]
    Floating,
    /// The note is a rounded panel in the window. The controls stand above and
    /// below it and stay on screen, and Browse and Actions hang from their buttons.
    Inset,
}

/// The colours of a workspace, for a host whose windows have colours of their own.
///
/// Start from [`WorkspaceTheme::light`] or [`WorkspaceTheme::dark`] and set the
/// fields that the host has a colour for. The workspace draws them as they are: the
/// host answers for the contrast between them. A translucent ground is flattened over
/// the ground under it, because the note's fades need an opaque colour to end in.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct WorkspaceTheme {
    /// Which palette supplies what this theme does not name: the colours of
    /// code, highlights and callouts.
    pub dark: bool,
    /// The window around the note. Only [`WorkspaceLayout::Inset`] shows it.
    pub window: Hsla,
    /// What the note is written on, over `window`.
    pub background: Hsla,
    /// Menus, panels and pills, over `window`.
    pub surface: Hsla,
    /// The corner buttons, over `window`.
    pub raised: Hsla,
    /// Code blocks and inline code, over `background`.
    pub field: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    /// Links.
    pub accent: Hsla,
    /// A ticked check box, the main button and the mark of the current note.
    pub action: Hsla,
    /// What is drawn on `action`.
    pub on_action: Hsla,
    pub danger: Hsla,
    /// A control under the pointer.
    pub hover: Hsla,
    /// The row the keyboard is on.
    pub selected: Hsla,
    pub pressed: Hsla,
    /// The selected text of the note.
    pub selection: Hsla,
    /// Hairlines between controls.
    pub border: Hsla,
    /// The line around a floating surface.
    pub edge: Hsla,
    /// What a shape is seen by: an empty check box, a table's grid, a quote's bar.
    pub outline: Hsla,
    /// The shadow of a floating surface.
    pub shadow: Hsla,
    /// The shadow under the corner buttons.
    pub lift: Hsla,
    /// The light on the upper edge of the corner buttons.
    pub shine: Hsla,
}

impl WorkspaceTheme {
    pub fn light() -> Self {
        Self::preset(false)
    }

    pub fn dark() -> Self {
        Self::preset(true)
    }

    fn preset(dark: bool) -> Self {
        let chrome = Chrome::preset(dark);
        let note = palette(dark);
        Self {
            dark,
            window: chrome.surface,
            background: note.background,
            surface: chrome.surface,
            raised: chrome.surface,
            field: note.code_background,
            text: note.text,
            muted: chrome.muted,
            accent: note.link,
            action: note.marker,
            on_action: chrome.on_accent,
            danger: chrome.danger,
            hover: chrome.hover,
            selected: chrome.selected,
            pressed: chrome.pressed,
            selection: note.selection,
            border: chrome.border,
            edge: chrome.edge,
            outline: note.rule,
            shadow: chrome.shadow,
            lift: gpui::transparent_black(),
            shine: chrome.tint.opacity(0.08),
        }
    }
}

/// The colours of everything around the note. Copied into the views that own no
/// palette, such as a tooltip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Chrome {
    pub(crate) window: Hsla,
    pub(crate) surface: Hsla,
    pub(crate) raised: Hsla,
    pub(crate) text: Hsla,
    /// Secondary text. Dark enough to stay legible on both surface colors, the light
    /// panel included.
    pub(crate) muted: Hsla,
    pub(crate) accent: Hsla,
    /// What is drawn on `accent`.
    pub(crate) on_accent: Hsla,
    /// What a destructive control is written in: deleting a note, taking a table away,
    /// and a file status that needs attention.
    pub(crate) danger: Hsla,
    pub(crate) hover: Hsla,
    pub(crate) selected: Hsla,
    pub(crate) pressed: Hsla,
    /// The hairline between controls.
    pub(crate) border: Hsla,
    /// The line around a surface.
    pub(crate) edge: Hsla,
    pub(crate) shadow: Hsla,
    pub(crate) lift: Hsla,
    pub(crate) shine: Hsla,
    /// What the quieter fills are a trace of.
    pub(crate) tint: Hsla,
    pub(crate) hint: Hsla,
    pub(crate) hint_text: Hsla,
    pub(crate) keycap: Hsla,
    pub(crate) scrollbar: Hsla,
}

impl Chrome {
    pub(crate) fn preset(dark: bool) -> Self {
        let pick =
            |on_dark: u32, on_light: u32| Hsla::from(rgb(if dark { on_dark } else { on_light }));
        let faint =
            |on_dark: u32, on_light: u32| Hsla::from(rgba(if dark { on_dark } else { on_light }));
        let surface = pick(0x2e2f33, 0xf8f8f8);
        let border = pick(0x383a40, 0xdcdcdc);
        let tint = pick(0xffffff, 0x000000);
        Self {
            window: palette(dark).background,
            surface,
            raised: surface,
            text: pick(0xe6e6e8, 0x272727),
            muted: pick(0x93959d, 0x66696f),
            accent: palette(dark).marker,
            on_accent: rgb(0xffffff).into(),
            danger: pick(0xf18a8a, 0xc44d4d),
            hover: pick(0x36373a, 0xeaeaea),
            selected: pick(0x414246, 0xe2e2e2),
            pressed: pick(0x505156, 0xd5d5d5),
            border,
            edge: border,
            shadow: rgba(0x00000030).into(),
            lift: gpui::transparent_black(),
            shine: tint.opacity(0.08),
            tint,
            hint: faint(0x3a3b40f2, 0xf6f6f6f2),
            hint_text: pick(0xf2f2f3, 0x272727),
            keycap: faint(0xffffff05, 0xffffff20),
            scrollbar: faint(0xffffff4d, 0x00000047),
        }
    }

    fn of(theme: &WorkspaceTheme) -> Self {
        let surface = flatten(theme.window, theme.surface);
        Self {
            window: theme.window,
            surface,
            raised: flatten(theme.window, theme.raised),
            text: theme.text,
            muted: theme.muted,
            accent: theme.action,
            on_accent: theme.on_action,
            danger: theme.danger,
            hover: theme.hover,
            selected: theme.selected,
            pressed: theme.pressed,
            border: theme.border,
            edge: theme.edge,
            shadow: theme.shadow,
            lift: theme.lift,
            shine: theme.shine,
            tint: theme.text,
            hint: surface,
            hint_text: theme.text,
            keycap: theme.hover,
            scrollbar: Self::preset(theme.dark).scrollbar,
        }
    }
}

/// How much of the note's own colour lies over the material of a translucent
/// window. Enough that the text keeps its contrast whatever is behind the window.
pub(crate) const TRANSLUCENT_TINT: f32 = 0.7;

/// The sizes the two layouts differ in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    /// The title band and the footer. The note runs under them in the floating
    /// layout and ends at them in the inset one.
    pub(crate) toolbar: Pixels,
    pub(crate) footer: Pixels,
    /// From the window's edge to the note's, on the left and the right.
    pub(crate) margin: Pixels,
    pub(crate) note_radius: Pixels,
    /// Rectangular floating surfaces: the panel card, the two menus and the file
    /// status card. The link pill is a capsule around one line of controls and keeps
    /// the radius its height gives it.
    pub(crate) popover_radius: Pixels,
    /// One list row: the format menu, the language menu. A ⌘K row is taller, a Browse
    /// row can carry a title and a line of metadata, and the Settings window's menus
    /// have their own metrics, so each has a height of its own.
    pub(crate) row_height: Pixels,
    pub(crate) row_radius: Pixels,
    pub(crate) action_row: Pixels,
    /// How far what stands at the left of the footer is from the window's edge.
    pub(crate) footer_left: Pixels,
}

impl Frame {
    pub(crate) fn of(layout: WorkspaceLayout) -> Self {
        match layout {
            WorkspaceLayout::Floating => Self {
                toolbar: px(52.),
                footer: px(48.),
                margin: px(0.),
                note_radius: px(0.),
                popover_radius: px(12.),
                row_height: px(32.),
                row_radius: px(6.),
                action_row: px(36.),
                footer_left: px(12.),
            },
            WorkspaceLayout::Inset => Self {
                toolbar: px(54.),
                footer: px(46.),
                margin: px(8.),
                note_radius: px(18.),
                popover_radius: px(18.),
                row_height: px(34.),
                row_radius: px(11.),
                action_row: px(34.),
                footer_left: px(16.),
            },
        }
    }
}

/// What the workspace draws with now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    dark: bool,
    host: Option<WorkspaceTheme>,
    pub(crate) layout: WorkspaceLayout,
    pub(crate) chrome: Chrome,
    pub(crate) frame: Frame,
}

impl Look {
    /// `dark` is what the window and the preferences ask for. A host's theme
    /// decides that itself.
    pub(crate) fn new(dark: bool, host: Option<WorkspaceTheme>, layout: WorkspaceLayout) -> Self {
        Self {
            dark: host.map_or(dark, |theme| theme.dark),
            host,
            layout,
            chrome: host
                .as_ref()
                .map_or_else(|| Chrome::preset(dark), Chrome::of),
            frame: Frame::of(layout),
        }
    }

    pub(crate) fn host(&self) -> Option<WorkspaceTheme> {
        self.host
    }

    pub(crate) fn is_dark(&self) -> bool {
        self.dark
    }

    pub(crate) fn inset(&self) -> bool {
        self.layout == WorkspaceLayout::Inset
    }

    /// The style of the note, at the size its palette was drawn for.
    pub(crate) fn note(&self) -> EditorStyle {
        let mut style = palette(self.dark);
        if let Some(theme) = &self.host {
            colour(&mut style, theme);
        }
        match self.layout {
            // The whole toolbar height, so a block that runs under it — a code block's
            // header bar, a heading — is scrolled clear of the capsule rather than
            // behind it.
            WorkspaceLayout::Floating => {
                style.top_overlay = self.frame.toolbar;
                style.bottom_overlay = self.frame.footer;
            }
            WorkspaceLayout::Inset => {
                style.side_padding = px(36.);
                style.background_radius = self.frame.note_radius;
                style.task_radius = px(4.);
                style.code_radius = px(12.);
            }
        }
        style
    }

    /// The style of a single-line field on a floating surface.
    pub(crate) fn query(&self) -> EditorStyle {
        EditorStyle {
            background: self.chrome.surface,
            body_size: px(13.),
            padding: px(0.),
            side_padding: px(0.),
            background_radius: px(0.),
            paragraph_gap: px(0.),
            top_overlay: px(0.),
            bottom_overlay: px(0.),
            ..self.note()
        }
    }
}

fn palette(dark: bool) -> EditorStyle {
    if dark {
        EditorStyle::notes_dark()
    } else {
        EditorStyle::notes()
    }
}

/// Everything the note draws that a theme has a colour for.
fn colour(style: &mut EditorStyle, theme: &WorkspaceTheme) {
    let background = flatten(theme.window, theme.background);
    let field = flatten(background, theme.field);
    let chrome = Chrome::of(theme);
    style.background = background;
    style.text = theme.text;
    style.muted_text = theme.muted;
    style.marker = theme.text;
    style.task_fill = theme.action;
    style.task_check = theme.on_action;
    style.task_border = theme.outline;
    style.link = theme.accent;
    style.broken_link = theme.muted;
    style.selection = theme.selection;
    style.selection_inactive = theme.selection.opacity(0.5);
    style.code_background = field;
    style.inline_code_background = field;
    style.inline_code_text = theme.text;
    style.table_header_background = field;
    style.rule = theme.outline;
    style.scrollbar = chrome.scrollbar;
    style.popup_background = chrome.surface;
    style.popup_border = chrome.edge;
    style.popup_selected = chrome.selected;
    style.popup_hover = chrome.hover;
}

fn flatten(ground: Hsla, over: Hsla) -> Hsla {
    Rgba::from(ground).blend(over.into()).into()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn a_translucent_ground_is_opaque_by_the_time_the_note_is_drawn() {
        let mut theme = WorkspaceTheme::dark();
        theme.window = rgb(0x202020).into();
        theme.background = rgba(0x00000080).into();
        theme.field = rgba(0xffffff20).into();
        theme.surface = rgba(0xffffff20).into();
        let look = Look::new(false, Some(theme), WorkspaceLayout::Inset);
        let style = look.note();
        for ground in [
            style.background,
            style.code_background,
            style.popup_background,
            look.query().background,
            look.chrome.raised,
        ] {
            assert_eq!(ground.a, 1.);
        }
        assert!(style.background.l < theme.window.l);
        assert!(style.code_background.l > style.background.l);
    }

    #[test]
    fn a_host_theme_decides_between_light_and_dark() {
        let look = |dark, host| Look::new(dark, host, WorkspaceLayout::Floating).is_dark();
        assert!(look(true, None));
        assert!(!look(true, Some(WorkspaceTheme::light())));
        assert!(look(false, Some(WorkspaceTheme::dark())));
    }

    #[test]
    fn without_a_theme_the_note_keeps_its_own_palette() {
        for dark in [false, true] {
            let look = Look::new(dark, None, WorkspaceLayout::Floating);
            assert_eq!(look.note().background, palette(dark).background);
            assert_eq!(look.note().task_fill, palette(dark).marker);
            assert_eq!(look.chrome.window, palette(dark).background);
        }
    }

    #[test]
    fn only_the_floating_layout_runs_the_note_under_the_controls() {
        let overlays = |layout| {
            let style = Look::new(false, None, layout).note();
            (style.top_overlay, style.bottom_overlay)
        };
        assert_eq!(overlays(WorkspaceLayout::Floating), (px(52.), px(48.)));
        assert_eq!(overlays(WorkspaceLayout::Inset), (px(0.), px(0.)));
    }
}
