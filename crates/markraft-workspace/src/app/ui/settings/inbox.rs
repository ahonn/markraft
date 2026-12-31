//! The inbox note's part of the Files page: where the note is, what an entry starts
//! with and where it goes.

use super::controls::{Palette, metrics::*, *};
use super::{Change, DAILY_FORMAT_PAD_X, Link, SettingsView, Snapshot, daily_format_style};
use crate::EditorLocaleExt as _;
use crate::app::WorkspaceView;
use crate::app::daily_notes::date_locale;
use crate::inbox::{InboxPosition, InboxSettings, PathProblem, parse_path};
use crate::locale::I18n;
use gpui::{prelude::*, *};
use markraft_gpui::{EditorEvent, EditorView};

/// The section's text fields. Each hands what is typed to the folder's settings, the
/// path only while it names a note.
pub(super) struct InboxFields {
    path: Entity<EditorView>,
    path_problem: Option<PathProblem>,
    entry: Entity<EditorView>,
    heading: Entity<EditorView>,
    /// The settings the fields last followed, so that a change made elsewhere, such as
    /// another folder's settings, reaches them and one typed here does not come back.
    seen: InboxSettings,
}

#[derive(Clone, Copy)]
enum Field {
    Path,
    Entry,
    Heading,
}

fn path_text(settings: &InboxSettings) -> String {
    settings.path.display().to_string()
}

impl InboxFields {
    pub(super) fn new(
        settings: &InboxSettings,
        dark: bool,
        i18n: &I18n,
        cx: &mut Context<SettingsView>,
    ) -> (Self, Vec<Subscription>) {
        let mut field = |value: &str, label: &str| {
            cx.new(|cx| {
                let mut editor = EditorView::single_line(cx)
                    .with_style(daily_format_style(dark))
                    .with_messages(i18n.editor_messages());
                editor.set_value(value, cx);
                editor.set_aria_label(i18n.text(label), cx);
                editor
            })
        };
        let fields = Self {
            path: field(&path_text(settings), "settings.inbox-path"),
            path_problem: None,
            entry: field(&settings.entry, "settings.inbox-entry"),
            heading: field(&settings.heading, "settings.inbox-heading"),
            seen: settings.clone(),
        };
        let subscriptions = [
            (&fields.path, Field::Path),
            (&fields.entry, Field::Entry),
            (&fields.heading, Field::Heading),
        ]
        .map(|(editor, field)| {
            cx.subscribe(editor, move |view, editor, event: &EditorEvent, cx| {
                if matches!(event, EditorEvent::Changed { .. }) {
                    let text = editor.read(cx).text().to_owned();
                    let link = view.link.clone();
                    view.inbox.typed(field, &text, &link, cx);
                }
            })
        })
        .into();
        (fields, subscriptions)
    }

    fn typed(&mut self, field: Field, text: &str, link: &Link, cx: &mut Context<SettingsView>) {
        match field {
            Field::Path => {
                let path = parse_path(text);
                self.path_problem = path.as_ref().err().copied();
                if let Ok(path) = path
                    && path != self.seen.path
                {
                    self.seen.path.clone_from(&path);
                    link.send(Change::InboxPath(path), cx);
                }
            }
            Field::Entry => {
                if text != self.seen.entry {
                    self.seen.entry = text.to_owned();
                    link.send(Change::InboxEntry(text.to_owned()), cx);
                }
            }
            Field::Heading => {
                if text != self.seen.heading {
                    self.seen.heading = text.to_owned();
                    link.send(Change::InboxHeading(text.to_owned()), cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn set_locale(&self, i18n: &I18n, cx: &mut Context<SettingsView>) {
        for (field, label) in [
            (&self.path, "settings.inbox-path"),
            (&self.entry, "settings.inbox-entry"),
            (&self.heading, "settings.inbox-heading"),
        ] {
            field.update(cx, |editor, cx| {
                editor.set_messages(i18n.editor_messages(), cx);
                editor.set_aria_label(i18n.text(label), cx);
            });
        }
    }

    pub(super) fn set_dark(&self, dark: bool, cx: &mut Context<SettingsView>) {
        for field in [&self.path, &self.entry, &self.heading] {
            field.update(cx, |editor, cx| {
                editor.set_style(daily_format_style(dark), cx)
            });
        }
    }

    /// Take settings that changed elsewhere into the fields.
    pub(super) fn follow(&mut self, app: &Entity<WorkspaceView>, cx: &mut Context<SettingsView>) {
        let now = app.read(cx).notes.library.workspace.inbox.clone();
        if now == self.seen {
            return;
        }
        let before = std::mem::replace(&mut self.seen, now.clone());
        let fields = [
            (&self.path, path_text(&before), path_text(&now)),
            (&self.entry, before.entry, now.entry),
            (&self.heading, before.heading, now.heading),
        ];
        for (field, before, now) in fields {
            if before != now {
                field.update(cx, |editor, cx| editor.set_value(&now, cx));
            }
        }
    }
}

fn text_field(id: &'static str, editor: &Entity<EditorView>, p: Palette) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .flex_shrink_0()
        .w(px(SELECT_WIDTH))
        .h(px(SELECT_HEIGHT))
        .px(px(DAILY_FORMAT_PAD_X))
        .rounded(px(SELECT_RADIUS))
        .bg(p.field)
        .border_1()
        .border_color(p.field_border)
        .overflow_hidden()
        .child(div().flex_1().min_w_0().child(editor.clone()))
        .into_any_element()
}

impl SettingsView {
    pub(super) fn inbox_rows(&self, s: &Snapshot, p: Palette, cx: &mut Context<Self>) -> Vec<Div> {
        let fields = &self.inbox;
        let mut path_lines = vec![line(vec![text_field("inbox-path", &fields.path, p)])];
        if let Some(problem) = fields.path_problem {
            path_lines.push(error(s.i18n.text(problem.message_key()), p));
        }

        let mut entry_lines = vec![line(vec![text_field("inbox-entry", &fields.entry, p)])];
        let next = s
            .inbox
            .entry_at(chrono::Local::now().naive_local(), date_locale());
        if !next.trim().is_empty() {
            entry_lines.push(
                div()
                    .text_size(px(HELP_SIZE))
                    .text_color(p.subtitle)
                    .child(
                        s.i18n
                            .text_with("settings.inbox-entry-preview", &[("entry", next.trim())]),
                    )
                    .into_any_element(),
            );
        }

        let position = self.select(
            "inbox-position",
            s.i18n.text("settings.inbox-position"),
            &[
                (s.i18n.text("settings.inbox-at-end"), InboxPosition::End),
                (s.i18n.text("settings.inbox-at-start"), InboxPosition::Start),
                (
                    s.i18n.text("settings.inbox-under-heading"),
                    InboxPosition::Heading,
                ),
            ],
            s.inbox.position,
            Change::InboxPosition,
            p,
            cx,
        );

        let mut rows = vec![
            row(Some(s.i18n.text("settings.inbox-path")), path_lines, p),
            row(Some(s.i18n.text("settings.inbox-entry")), entry_lines, p),
            row(
                Some(s.i18n.text("settings.inbox-position")),
                vec![line(vec![position])],
                p,
            ),
        ];
        if s.inbox.position == InboxPosition::Heading {
            rows.push(row(
                Some(s.i18n.text("settings.inbox-heading")),
                vec![line(vec![text_field("inbox-heading", &fields.heading, p)])],
                p,
            ));
        }
        rows.push(row(
            None,
            vec![
                checkbox(
                    "inbox-blank-line",
                    s.i18n.text("settings.inbox-blank-line"),
                    s.inbox.blank_line,
                    false,
                    p,
                    self.sender(Change::InboxBlankLine),
                )
                .into_any_element(),
            ],
            p,
        ));
        rows
    }
}
