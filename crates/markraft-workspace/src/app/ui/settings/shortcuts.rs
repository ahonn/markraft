//! The Shortcuts page: every shortcut there is to change, by group, with a search field
//! over them. A chord another command has is not taken until the person says so: the
//! alert under the row names that command and offers to replace it.

use super::*;
use crate::shortcuts::{self, Assignment, Chord, Entry, Group, Owner};

/// One recorder: a command's shortcut by its place among the command's own, where the
/// place after the last is an empty field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Field {
    pub owner: Owner,
    pub slot: usize,
}

/// A change that waits for an answer, since something else has a chord it asks for.
pub(super) struct Conflict {
    pub assignment: Assignment,
    taken: Vec<(Chord, Owner)>,
}

const SEARCH_PAD_X: f32 = 8.;
/// Room kept at the end of every row for the button that resets it, so the fields of
/// changed and unchanged rows line up.
const RESET_WIDTH: f32 = 16.;
/// The page keeps one height while the search narrows it.
const PAGE_HEIGHT: f32 = 620.;

/// Whether the owner's shortcut is other than its default.
fn is_changed(owner: Owner, preferences: &Preferences) -> bool {
    match owner {
        Owner::Global(which) => {
            shortcuts::global(preferences, which)
                != shortcuts::global(&Preferences::default(), which)
        }
        Owner::Command(id) => preferences.shortcuts.contains_key(id),
    }
}

/// The change that gives the owner its default back.
fn reset(owner: Owner) -> Assignment {
    match owner {
        Owner::Global(which) => Assignment::Global(
            which,
            shortcuts::global(&Preferences::default(), which).to_owned(),
        ),
        Owner::Command(id) => Assignment::Command(id, shortcuts::default_chords(id).to_vec()),
    }
}

/// The change that puts `chord` in `field`, or empties it.
fn assignment(field: Field, chord: Option<String>, preferences: &Preferences) -> Assignment {
    match field.owner {
        Owner::Global(which) => Assignment::Global(which, chord.unwrap_or_default()),
        Owner::Command(id) => {
            let mut chords = shortcuts::chords(&preferences.shortcuts, id);
            if field.slot < chords.len() {
                chords.remove(field.slot);
            }
            if let Some(chord) = chord.as_deref().and_then(Chord::parse) {
                chords.retain(|held| *held != chord);
                chords.insert(field.slot.min(chords.len()), chord);
            }
            Assignment::Command(id, chords)
        }
    }
}

fn owner_label(owner: Owner, i18n: &I18n) -> String {
    i18n.text(match owner {
        Owner::Global(Shortcut::Toggle) => "settings.show-and-hide",
        Owner::Global(Shortcut::NewNote) => "settings.new-note",
        Owner::Global(Shortcut::DailyNote) => "settings.daily-note",
        Owner::Global(Shortcut::Inbox) => "settings.inbox",
        command => command.label(),
    })
}

impl SettingsView {
    fn preferences<'a>(&self, cx: &'a App) -> Option<&'a Preferences> {
        Some(&self.link.app.upgrade()?.read(cx).preferences)
    }

    pub(super) fn vim_mode(&self, cx: &App) -> bool {
        self.preferences(cx)
            .is_some_and(|preferences| preferences.editor.vim_mode)
    }

    /// Put `chord` in `field`, once nothing else has it.
    pub(super) fn record_into(
        &mut self,
        field: Field,
        chord: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(preferences) = self.preferences(cx) {
            let assignment = assignment(field, chord, preferences);
            self.propose(assignment, cx);
        }
    }

    /// Make a change, or ask about it first where it takes a chord something else has.
    pub(super) fn propose(&mut self, assignment: Assignment, cx: &mut Context<Self>) {
        let Some(preferences) = self.preferences(cx) else {
            return;
        };
        let taken = assignment.conflicts(preferences);
        if taken.is_empty() {
            self.conflict = None;
            self.link.send(Change::Shortcut(assignment), cx);
        } else {
            self.conflict = Some(Conflict { assignment, taken });
        }
        cx.notify();
    }

    pub(super) fn replace_conflict(&mut self, cx: &mut Context<Self>) {
        if let Some(conflict) = self.conflict.take() {
            self.link.send(Change::Shortcut(conflict.assignment), cx);
            cx.notify();
        }
    }

    /// Whether there was an alert to put away.
    pub(super) fn cancel_conflict(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.conflict.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    /// The handle a field takes the keyboard by, made the first time it is drawn.
    fn recorder(
        &mut self,
        field: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FocusHandle {
        if let Some((handle, _)) = self.recorders.get(&field) {
            return handle.clone();
        }
        let handle = cx.focus_handle().tab_stop(true);
        let left = cx.on_focus_out(&handle, window, |view, _, _, cx| view.stop_recording(cx));
        self.recorders.insert(field, (handle.clone(), left));
        handle
    }

    /// The field for one shortcut: its chord, or the recorder listening for one. A click
    /// or Space starts it; the next chord pressed replaces the shortcut.
    fn shortcut_field(
        &mut self,
        field: Field,
        chord: Option<&Chord>,
        i18n: &I18n,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = &owner_label(field.owner, i18n);
        let handle = self.recorder(field, window, cx);
        let recording = self.recording == Some(field);
        let keys = chord.map(Chord::label);
        let face = match &keys {
            _ if recording => ChordFace::Recording(i18n.text("settings.press-shortcut")),
            Some(keys) => ChordFace::Bound(vec![keys.clone()]),
            None => ChordFace::Unbound(i18n.text("settings.record-shortcut")),
        };
        let id = format!("{:?}-{}", field.owner, field.slot);
        let clear = (keys.is_some() && !recording).then(|| {
            div()
                .id(SharedString::from(format!("clear-{id}")))
                .role(Role::Button)
                .aria_label(i18n.text_with("shortcuts.clear", &[("name", name)]))
                .flex_shrink_0()
                .cursor_pointer()
                // Its own click, not the field's: clearing is not recording.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |view, _, _, cx| {
                    cx.stop_propagation();
                    view.stop_recording(cx);
                    view.record_into(field, None, cx);
                }))
                .child(sized_icon(Icon::ClearField, p.subtitle, RECORDER_CLEAR))
                .into_any_element()
        });
        div()
            .id(SharedString::from(format!("shortcut-{id}")))
            .track_focus(&handle)
            .role(Role::Button)
            .aria_label(match &keys {
                Some(keys) => i18n.text_with(
                    "settings.bound-shortcut",
                    &[("name", name), ("chord", keys)],
                ),
                None => i18n.text_with("settings.unbound-shortcut", &[("name", name)]),
            })
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, window, cx| {
                window.focus(&handle, cx);
                view.start_recording(field, cx);
            }))
            .child(chord_face(face, clear, p))
            .into_any_element()
    }

    /// The lines under a row: why a chord was refused, or what already has it.
    fn shortcut_notes(
        &self,
        owner: Owner,
        s: &Snapshot,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if self.recording.is_some_and(|field| field.owner == owner) {
            return self
                .refusal
                .map(|refusal| error(s.i18n.text(refusal), p))
                .into_iter()
                .collect();
        }
        let taken = |chord: &Chord, owner: Owner| {
            s.i18n.text_with(
                "shortcuts.conflict",
                &[
                    ("chord", &chord.label()),
                    ("name", &owner_label(owner, &s.i18n)),
                ],
            )
        };
        let mut notes = Vec::new();
        match &self.conflict {
            Some(conflict) if conflict.assignment.owner() == owner => {
                let lines = conflict
                    .taken
                    .iter()
                    .map(|(chord, owner)| error(taken(chord, *owner), p));
                notes.push(
                    div()
                        .id("shortcut-conflict")
                        .role(Role::Alert)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(CONTROL_GAP))
                        .py(px(LINE_GAP * 4.))
                        .child(div().flex_1().min_w_0().children(lines))
                        .child(button(
                            "replace-shortcut",
                            s.i18n.text("shortcuts.replace"),
                            p,
                            cx.listener(|view, _, _, cx| view.replace_conflict(cx)),
                        ))
                        .child(button(
                            "keep-shortcut",
                            s.i18n.text("shortcuts.cancel"),
                            p,
                            cx.listener(|view, _, _, cx| {
                                view.cancel_conflict(cx);
                            }),
                        ))
                        .into_any_element(),
                );
            }
            // Two commands with one chord is what only a settings file edited by hand holds.
            _ => {
                for chord in owner.chords(&s.preferences) {
                    for other in shortcuts::owners(&s.preferences, &chord, owner) {
                        notes.push(error(taken(&chord, other), p));
                    }
                }
            }
        }
        if let Owner::Global(which) = owner
            && let Some(refused) = &s.errors.shortcuts[which as usize]
        {
            notes.push(error(refused.render(&s.i18n), p));
        }
        notes
    }

    fn shortcut_row(
        &mut self,
        owner: Owner,
        s: &Snapshot,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = owner_label(owner, &s.i18n);
        let chords = owner.chords(&s.preferences);
        let fields: Vec<_> = (0..chords.len().max(1))
            .map(|slot| {
                let field = Field { owner, slot };
                self.shortcut_field(field, chords.get(slot), &s.i18n, p, window, cx)
            })
            .collect();
        let reset = is_changed(owner, &s.preferences).then(|| {
            div()
                .id(SharedString::from(format!("reset-{owner:?}")))
                .role(Role::Button)
                .aria_label(s.i18n.text_with("shortcuts.reset", &[("name", &name)]))
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.stop_recording(cx);
                    view.propose(reset(owner), cx);
                }))
                .child(sized_icon(Icon::Undo, p.subtitle, RECORDER_CLEAR))
        });
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(LABEL_GAP))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h(px(SELECT_HEIGHT))
                            .flex()
                            .items_center()
                            .text_size(px(TEXT_SIZE))
                            .child(name),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(LINE_GAP * 4.))
                            .children(fields),
                    )
                    .child(
                        div()
                            .w(px(RESET_WIDTH))
                            .h(px(SELECT_HEIGHT))
                            .flex()
                            .items_center()
                            .children(reset),
                    ),
            )
            .children(self.shortcut_notes(owner, s, p, cx))
    }

    pub(super) fn shortcuts(
        &mut self,
        s: &Snapshot,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let query = self.shortcut_query.read(cx).text().trim().to_lowercase();
        let english = I18n::english();
        let matches = |owner: Owner, group: &str| {
            query.is_empty()
                || s.i18n.text(group).to_lowercase().contains(&query)
                || owner_label(owner, &s.i18n).to_lowercase().contains(&query)
                || owner_label(owner, &english).to_lowercase().contains(&query)
                || owner
                    .chords(&s.preferences)
                    .iter()
                    .any(|chord| chord.label().to_lowercase().contains(&query))
        };
        let commands = |group: Group| {
            shortcuts::catalogue()
                .iter()
                .filter(move |entry: &&Entry| entry.group == group)
                .map(|entry| Owner::Command(entry.id))
                .collect::<Vec<_>>()
        };
        let groups = std::iter::once((
            "shortcuts.group-global",
            Shortcut::ALL.map(Owner::Global).to_vec(),
        ))
        .chain(Group::ALL.map(|group| (group.label(), commands(group))));

        let mut page = vec![self.shortcuts_header(s, p, cx)];
        for (group, owners) in groups {
            let owners: Vec<_> = owners
                .into_iter()
                .filter(|owner| matches(*owner, group))
                .collect();
            if owners.is_empty() {
                continue;
            }
            page.push(
                div()
                    .pt(px(GROUP_GAP))
                    .text_size(px(TEXT_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(s.i18n.text(group)),
            );
            for owner in owners {
                page.push(self.shortcut_row(owner, s, p, window, cx));
            }
        }
        if page.len() == 1 {
            page.push(
                div()
                    .pt(px(GROUP_GAP))
                    .text_size(px(TEXT_SIZE))
                    .text_color(p.subtitle)
                    .child(s.i18n.text("shortcuts.no-matches")),
            );
        }
        vec![
            div()
                .min_h(px(PAGE_HEIGHT))
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .children(page),
        ]
    }

    /// The search field, and the way back to every default, which asks once.
    fn shortcuts_header(&self, s: &Snapshot, p: Palette, cx: &mut Context<Self>) -> Div {
        let row = div().flex().items_center().gap(px(CONTROL_GAP));
        if self.restoring {
            return row
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(TEXT_SIZE))
                        .child(s.i18n.text("shortcuts.restore-question")),
                )
                .child(button(
                    "restore-shortcuts",
                    s.i18n.text("shortcuts.restore"),
                    p,
                    cx.listener(|view, _, _, cx| {
                        view.restoring = false;
                        view.conflict = None;
                        view.link.send(Change::RestoreShortcuts, cx);
                        cx.notify();
                    }),
                ))
                .child(button(
                    "keep-shortcuts",
                    s.i18n.text("shortcuts.cancel"),
                    p,
                    cx.listener(|view, _, _, cx| {
                        view.restoring = false;
                        cx.notify();
                    }),
                ));
        }
        row.child(
            div()
                .flex_1()
                .h(px(CONTROL_HEIGHT))
                .px(px(SEARCH_PAD_X))
                .flex()
                .items_center()
                .rounded(px(CONTROL_RADIUS))
                .bg(p.field)
                .border_1()
                .border_color(p.field_border)
                .child(div().flex_1().min_w_0().child(self.shortcut_query.clone())),
        )
        .child(button(
            "ask-restore-shortcuts",
            s.i18n.text("shortcuts.restore-defaults"),
            p,
            cx.listener(|view, _, _, cx| {
                view.stop_recording(cx);
                view.restoring = true;
                cx.notify();
            }),
        ))
    }
}
