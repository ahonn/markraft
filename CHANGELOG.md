## 1.3.0 (2027-01-01)

### Features

- Let a host show one note of the embedded workspace by its ID.

## 1.2.0 (2026-12-31)

### Features

- Change keyboard shortcuts in Settings.
- Add an entry to your inbox note from ⌘K or a global shortcut.
- Pin or unpin a note with ⇧⌘P.
- Save images in the folder your Obsidian vault uses.
- Make the note window translucent in Settings.

### Fixes

- Keep Shift when you record a global shortcut such as ⌃⇧1.

## 1.1.1 (2026-12-28)

### Fixes

- Make No List in the formatting toolbar take the items out of their list.

## 1.1.0 (2026-12-21)

### Features

- Create a note from the ⌘P search when nothing matches.
- Duplicate a note with ⌘D.
- Hide the note window from screenshots, recordings and screen sharing.
- Go back and forward between opened notes with ⌘[ and ⌘].

## 1.0.1 (2026-12-20)

### Fixes

- Hide the window with one Escape while the formatting toolbar is shown.
- Keep the window hidden when Markraft opens at login.
- Close an open menu in Settings with a click on its button.
- Space a run of task items off the plain list items around it.

## 1.0.0 (2026-12-19)

### Features

- In the App Store version, ask for a rating after regular use, and add Write a Review to the About page.
- Show the matching text under a note found by its contents in ⌘P, and open the note on that text.
- Add Find and Replace (⌥⌘F), with options to match case, match whole words, or use a regular expression.
- Move the block under the caret up or down with ⌥↑ and ⌥↓.
- Add `:s` and `:%s` to Vim mode, to replace a pattern in the current line or in the whole note.

### Fixes

- In an exported or printed note, strike through only a finished task, not the list nested in it.
- Keep a setting that is changed while the notes folder cannot be opened.

## 0.2.3 (2026-12-08)

### Fixes

- Keep the lines just above the footer from fading.
- Deleting a line between two blocks no longer fails or leaves extra blank lines, and joins the lists it parted.

## 0.2.2 (2026-11-26)

### Fixes

- Shift-Return keeps the new line inside the paragraph, including with two-space line breaks.

## 0.2.1 (2026-11-17)

### Fixes

- Match the empty-note placeholder to a heading's size after typing `# `.

## 0.2.0 (2026-11-06)

### Features

- Add a setting to hide the menu bar icon. Open Markraft from Finder or Spotlight to show the note.
- Add a Loose line height, wider than Relaxed.
- Add a Paragraph spacing setting beside Line height.

### Fixes

- Keep the text cursor blinking while the note is idle, and center it between two letters.
- Explain under the emoji setting what it changes in the file.
- Rename the “Format Markdown as you type” setting to say that it converts Markdown at the start of a line.
- Draw the menu bar icon taller, closer to the size of the icons beside it.
- Draw the bar of a quote in gray, so it does not look like the text cursor.

## 0.1.10 (2026-10-10)

### Features

- Drag a scrollbar to scroll the note, a menu or a list.
- Scroll a table that is wider than the note with the scrollbar under it.

### Fixes

- Show a scrollbar in the slash menu and in the other menus that scroll.
- Light one row, not two, after a menu scrolls under the pointer.
- Show scrollbars always or only while scrolling, as the system setting says.

## 0.1.9 (2026-10-06)

### Fixes

- Add a setting to hide the word or character count in note windows.

## 0.1.8 (2026-10-06)

### Fixes

- Use the native app icon on newer macOS versions and correctly sized icons on older versions.
- Keep the note selection unchanged when clicking the character or word counter.
- Show a pointer cursor over task checkboxes.
- Use a filled pin icon to distinguish pinned notes in search results.
- Remember the Settings window position across reopening and app restarts.
- Keep the Settings window within the visible display area when restoring its position or changing pages.

## 0.1.7 (2026-10-05)

### Features

- Hide the note window with ⌘W, including in Vim mode.
- Add a native context menu for editing, spelling checks, dictionary lookup, and supported macOS text services.

### Fixes

- Vertically center the text and caret in the code block language search field.
- Make editing and scrolling long notes faster.

## 0.1.6 (2026-10-01)

### Features

- Export notes as HTML or PDF, print them, copy them as rich text, and send them to Obsidian.

### Fixes

- Show the new version's changelog in the update dialog.

## 0.1.5 (2026-09-30)

### Fixes

- When a note can't be moved to the Trash, it stays in the list and saving and quitting keep working.
- Keep Settings menus within the window, with scrolling for long lists and keyboard navigation that keeps the highlighted option visible.

## 0.1.4 (2026-09-28)

### Features

- Spell the dates in daily note names in German, Spanish, French, Japanese, Korean and Brazilian Portuguese when the system uses one of them.
- Add German, Spanish, French, Japanese, Korean and Brazilian Portuguese.
- Add Simplified Chinese.

## 0.1.3 (2026-09-28)

### Features

- Add daily notes: a shortcut, Show on open and ⌘K open today's note from a template, with settings that can be synced from an Obsidian vault.
- Add Traditional Chinese and a language setting that updates the interface without interrupting editing or undo history.

### Fixes

- Drop notices that repeated what the window already shows, including the one on every stray Escape in vim mode.

## 0.1.2 (2026-09-27)

### Features

- Animated images show their first frame and play while the pointer rests on them, keeping notes with GIFs from using hundreds of megabytes of memory.
- Render inline and display LaTeX formulas natively, with optional document-wide equation numbers and references.

### Fixes

- Link updates from renaming a note can be undone on their own, and exports no longer pick up edits made while they run.

## 0.1.1 (2026-09-26)

### Features

- Add in-note search with highlighted matches, keyboard navigation, and support for Unicode text.
- Add Vim Normal-mode search with `/` to preview a query and `n` or `N` to jump between matches.

### Fixes

- Simplify the menu bar menu and remove the ineffective automatic download setting.
- Switching pages in the Settings window no longer stutters, most noticeably when moving to General.
