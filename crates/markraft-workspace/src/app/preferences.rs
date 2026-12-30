//! How a changed preference reaches what reads it.
//!
//! The settings window speaks in [`Pref`]s; [`WorkspaceView::set_preference`]
//! writes one into the application's [`Preferences`] and
//! [`WorkspaceView::apply_preferences`] carries whatever differs from before to
//! the editors, the platform and the Markdown writer — the one place that knows
//! which field is read where.

use super::ui::CheckTrigger;
use super::{WorkspaceView, apply_markdown_style};
use crate::EditorLocaleExt;
use crate::platform::Shortcut;
use crate::settings::{Pref, Preferences};
use crate::shortcuts::{Assignment, global_mut};
use gpui::{Context, Window};

impl WorkspaceView {
    /// Set one preference and carry it to whatever reads it.
    pub(in crate::app) fn set_preference(
        &mut self,
        pref: Pref,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.preferences.clone();
        pref.apply(&mut self.preferences);
        self.apply_preferences(&before, window, cx);
        self.schedule_save(cx);
        cx.notify();
    }

    /// Carry every preference that differs from `before` to what reads it. A
    /// global shortcut the platform refuses goes back to what it was, and the
    /// refusal is shown beside its field.
    pub(in crate::app) fn apply_preferences(
        &mut self,
        before: &Preferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.preferences.clone();
        if before.editor.language != now.editor.language {
            self.apply_locale(
                crate::locale::I18n::for_preference(&now.editor.language)
                    .for_hosted_notes(!self.backing().has_folder()),
                cx,
            );
        }
        if before.editor.dark_mode != now.editor.dark_mode {
            self.apply_theme(window, cx);
        }
        if before.editor.vim_mode != now.editor.vim_mode {
            self.apply_vim(now.editor.vim_mode, window, cx);
        }
        if before.editor.emoji_characters != now.editor.emoji_characters {
            self.emoji.set_characters(now.editor.emoji_characters);
        }
        if before.editor.remote_images != now.editor.remote_images {
            let fetcher = self.remote_image_fetcher();
            for editor in self.editors() {
                editor.update(cx, |editor, cx| {
                    editor.set_remote_images(fetcher.clone(), cx)
                });
            }
        }
        if before.editor.animate_images != now.editor.animate_images {
            for editor in self.editors() {
                editor.update(cx, |editor, cx| {
                    editor.set_animate_images(now.editor.animate_images, cx)
                });
            }
        }
        if before.editor.auto_number_equations != now.editor.auto_number_equations {
            for editor in self.editors() {
                editor.update(cx, |editor, cx| {
                    editor.set_auto_number_equations(now.editor.auto_number_equations, cx)
                });
            }
        }
        if before.hotkey != now.hotkey {
            self.apply_shortcut(Shortcut::Toggle, before);
        }
        if before.new_note_hotkey != now.new_note_hotkey {
            self.apply_shortcut(Shortcut::NewNote, before);
        }
        if before.daily_note_hotkey != now.daily_note_hotkey {
            self.apply_shortcut(Shortcut::DailyNote, before);
        }
        // A host's keymap is its own, so only the application's window changes one.
        if before.shortcuts != now.shortcuts && !self.embedded {
            crate::shortcuts::apply(&now.shortcuts, cx);
            self.refresh_slash_commands();
            cx.emit(crate::host::WorkspaceEvent::ShortcutsChanged(
                self.i18n.clone(),
            ));
        }
        if before.editor.text_size != now.editor.text_size
            || before.editor.font != now.editor.font
            || before.editor.line_height != now.editor.line_height
            || before.editor.paragraph_spacing != now.editor.paragraph_spacing
            || before.editor.line_width != now.editor.line_width
        {
            self.restyle_editors(cx);
        }
        if before.always_on_top != now.always_on_top
            && !(cfg!(windows) && self.settings_open)
            && let Some(platform) = &self.platform
            && let Err(error) = platform.set_always_on_top(window, now.always_on_top)
        {
            self.feedback.set_platform_error(Some(error));
        }
        if before.all_spaces != now.all_spaces
            && let Some(platform) = &self.platform
            && let Err(error) = platform.set_all_spaces(window, now.all_spaces)
        {
            self.feedback.set_platform_error(Some(error));
        }
        if before.hide_from_capture != now.hide_from_capture
            && let Some(platform) = &self.platform
            && let Err(error) = platform.set_hidden_from_capture(window, now.hide_from_capture)
        {
            self.feedback.set_platform_error(Some(error));
        }
        if before.menu_bar_icon != now.menu_bar_icon
            && let Some(platform) = &self.platform
            && let Err(error) = platform.set_menu_bar_icon(now.menu_bar_icon)
        {
            self.feedback.set_platform_error(Some(error));
        }
        if before.editor.tab_key != now.editor.tab_key {
            for editor in self.editors() {
                editor.update(cx, |editor, cx| {
                    editor.set_indent_text(now.editor.tab_key.text(), cx)
                });
            }
        }
        if before.editor.markdown_shortcuts != now.editor.markdown_shortcuts {
            self.shortcuts.store(
                now.editor.markdown_shortcuts,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        if before.editor.text_checking.smart_insert_delete
            != now.editor.text_checking.smart_insert_delete
        {
            for editor in self.editors() {
                editor.update(cx, |editor, _| {
                    editor.set_smart_insert_delete(now.editor.text_checking.smart_insert_delete)
                });
            }
        }
        if before.editor.text_checking != now.editor.text_checking {
            self.schedule_text_checking(CheckTrigger::Changed, cx);
        }
        if before.editor.text_checking.quotes != now.editor.text_checking.quotes {
            self.quote_pairs.store(
                !now.editor.text_checking.quotes,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        if before.editor.auto_pair != now.editor.auto_pair {
            self.pairs
                .store(now.editor.auto_pair, std::sync::atomic::Ordering::Relaxed);
        }
        if before.editor.bullet_marker != now.editor.bullet_marker
            || before.editor.code_fence != now.editor.code_fence
            || before.editor.emphasis_marker != now.editor.emphasis_marker
            || before.editor.ordered_delimiter != now.editor.ordered_delimiter
            || before.editor.hard_break != now.editor.hard_break
        {
            apply_markdown_style(&self.house, &now);
            self.refresh_slash_commands();
        }
        let editor = self.preferences.editor.clone();
        if before.editor != editor {
            cx.emit(crate::host::WorkspaceEvent::OptionsChanged(editor));
        }
    }

    /// Refresh translated presentation without replacing editor state or input text.
    fn apply_locale(&mut self, i18n: crate::locale::I18n, cx: &mut Context<Self>) {
        self.i18n = i18n;
        *self.locale_state.write().expect("the app locale lock") = self.i18n.clone();
        self.links.invalidate();
        self.refresh_link_targets();
        cx.emit(crate::host::WorkspaceEvent::LocaleChanged(
            self.i18n.clone(),
        ));
        self.refresh_slash_commands();
        if let Some(platform) = &mut self.platform {
            platform.set_locale(&self.i18n);
        }
        for session in self.sessions.values() {
            session.set_locale(&self.i18n, cx);
        }
        self.find_editor.update(cx, |editor, cx| {
            editor.set_messages(self.i18n.editor_messages(), cx);
            editor.set_placeholder(self.i18n.text("input.find"), cx);
            editor.set_aria_label(self.i18n.text("input.find-in-note"), cx);
        });
        self.replace_editor.update(cx, |editor, cx| {
            editor.set_messages(self.i18n.editor_messages(), cx);
            editor.set_placeholder(self.i18n.text("input.replace-with"), cx);
            editor.set_aria_label(self.i18n.text("input.replace-with"), cx);
        });
        self.refresh_input_language(cx);
    }

    #[cfg(test)]
    pub(crate) fn test_set_locale(&mut self, i18n: crate::locale::I18n, cx: &mut Context<Self>) {
        self.apply_locale(i18n, cx);
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn test_query_text(&self, cx: &gpui::App) -> String {
        self.query().read(cx).text().to_owned()
    }

    /// Change one shortcut, taking its chord from whatever else had it. The chord is let
    /// go of first, since the system gives a global shortcut to one holder. If it then
    /// refuses the new one, everything goes back to what it was.
    pub(crate) fn assign_shortcut(
        &mut self,
        assignment: Assignment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_errors.shortcuts = Default::default();
        let before = self.preferences.clone();
        assignment.release_others(&mut self.preferences);
        self.apply_preferences(&before, window, cx);
        let released = self.preferences.clone();
        assignment.apply(&mut self.preferences);
        self.apply_preferences(&released, window, cx);
        if self.settings_errors.shortcuts.iter().any(Option::is_some) {
            let refused = std::mem::replace(&mut self.preferences, before);
            self.apply_preferences(&refused, window, cx);
        }
        self.schedule_save(cx);
        cx.notify();
    }

    /// Every shortcut as a new copy of the app has it.
    pub(crate) fn restore_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_errors.shortcuts = Default::default();
        let defaults = Preferences::default();
        let before = self.preferences.clone();
        self.preferences.shortcuts.clear();
        // Let go of all three first: one may hold another's default.
        for which in Shortcut::ALL {
            if crate::shortcuts::global(&before, which)
                != crate::shortcuts::global(&defaults, which)
            {
                global_mut(&mut self.preferences, which).clear();
            }
        }
        self.apply_preferences(&before, window, cx);
        let released = self.preferences.clone();
        for which in Shortcut::ALL {
            *global_mut(&mut self.preferences, which) =
                crate::shortcuts::global(&defaults, which).to_owned();
        }
        self.apply_preferences(&released, window, cx);
        self.schedule_save(cx);
        cx.notify();
    }

    /// Register the global shortcut the preferences now name for `which`. One the
    /// platform refuses is put back to `before`'s, with the refusal beside the field.
    fn apply_shortcut(&mut self, which: Shortcut, before: &Preferences) {
        let Some(platform) = &mut self.platform else {
            return;
        };
        let index = which as usize;
        let value = match which {
            Shortcut::Toggle => self.preferences.hotkey.clone(),
            Shortcut::NewNote => self.preferences.new_note_hotkey.clone(),
            Shortcut::DailyNote => self.preferences.daily_note_hotkey.clone(),
        };
        match platform.set_shortcut(which, &value) {
            Ok(()) => {
                self.settings_errors.shortcuts[index] = None;
                self.feedback.set_platform_error(None);
            }
            Err(error) => {
                match which {
                    Shortcut::Toggle => self.preferences.hotkey.clone_from(&before.hotkey),
                    Shortcut::NewNote => self
                        .preferences
                        .new_note_hotkey
                        .clone_from(&before.new_note_hotkey),
                    Shortcut::DailyNote => self
                        .preferences
                        .daily_note_hotkey
                        .clone_from(&before.daily_note_hotkey),
                }
                self.settings_errors.shortcuts[index] = Some(error);
            }
        }
    }

    /// Every open note's editor.
    pub(in crate::app) fn editors(&self) -> Vec<gpui::Entity<markraft_gpui::EditorView>> {
        self.sessions
            .values()
            .map(|session| session.editor().clone())
            .collect()
    }
}
