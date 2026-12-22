# Notes workspace (roadmap item 7: Notion-style app)

Status (2026-11-18): **Stages 1 to 6 built and tested (stage 6 real-device run still to do)** (the rules, no screen yet). Nothing is committed or released.

## Screen redesign (2026-12-21): folders, note list, editor
Built and checked in a desktop Chromium (not on a real phone or iPad).

- Three columns by the app window width: wide 860px+ (folders, list, note), medium 600 to 859 (list, note; folders from a button), narrow under 600 (one screen at a time). The default desktop window is about 620px, so it opens as medium; maximize for three columns.
- Folders: saved under the new key `folders` beside `pages`; a page has an optional `folderId`. Deleting a folder leaves a `deleted` marker (for later merging) and keeps every note. Rules in `src/kernel/folders.vey`; listing, date groups and the open-note merge in `src/kernel/notesView.vey`.
- Screen: `src/apps/PagesScreen.vey`, `NoteEditorPane.vey`, `NotesMenu.vey`. The page tree is gone: pages inside a page are listed in that page, and search finds them.
- If a note is changed elsewhere while it is being typed in, both versions are kept (the other one as "... (other version)").
- Not built: bold or italic inside a line, sync, sharing, photos.

## What Chris decided
- **Upgrade Notes itself**, not a separate app. One place for notes.
- Version 1 features: **pages inside pages, blocks, databases/tables, links between pages**.
- **Device first, sync later.** Design the data so sync can be added without a rewrite.
- **Just for Chris now.** Sharing and teams come later, alongside the Veynor Solis release.

## Why it fits the money rules
No server, no new service, no cost. Everything stays on the device in the same encrypted store Notes already uses (`secureStorageFor('notes')`).

## Stages
| Stage | What | Status |
|---|---|---|
| 1 | Rules: pages tree, blocks, `[[links]]`, backlinks, search, bin, moving old notes over, merge for later sync (`src/kernel/pages.vey`, `test/pages.test.vey`, 14 tests) | **Done** |
| 2 | Databases, **text columns only** (Chris's pick): a database is a page with a `database` setting, its rows are its sub-pages with cell text in `cells`. Add, rename, move and remove columns (removing also clears that column's text, filters and sort), add rows, set cells, filters (contains, is, empty, filled; all must match), sort A-Z or Z-A (case ignored, numbers read as numbers, empty always last). `src/kernel/databases.vey`, `test/databases.test.vey`, 7 tests | **Done** |
| 2b | More column types (number, tick, date, choice) and the board (kanban) view. `ColumnType` in `pages.vey` is where they plug in | Later, when Chris wants them |
| 3 | Storage and move-over. `src/kernel/pagesStore.vey` keeps pages in the same encrypted storage as Notes (app id `notes`, new key `pages`). On the first unlock after the upgrade every old note becomes a page (same id). The old list under the key `notes` is never changed (backup) and `pagesMigratedAt` records when. `src/kernel/pagesCompat.vey` bridges the old flat-note API: `notesStore`, `saveNote`, `addNote`, `deleteNote` in `NoteEditor.vey` now follow and write to the pages, so the Notes screen, assistant, search and Creative Suite work unchanged. Deleting a note puts its page in the bin instead of destroying it. `test/pagesCompat.test.vey`, 10 tests. **Checked in a browser with the real encrypted vault** (see Tested) | **Done** |
| 4 | **The screen** (`src/apps/PagesScreen.vey`, now the Notes tab's main screen): page list with search, tag filter, pinned section and an opening/closing tree with a + to add a page inside; page editor with breadcrumb, title, block editor, links strip, sub-pages, Linked from, handwriting, tags, pin, delete; bin with Restore and a two-tap Delete forever. Block editor: `#` `##` `###` `[]` `-` `1.` `>` `---` ``` shortcuts, `/` menu, `[[` page picker with Create, Enter continues lists, Backspace undoes a style then joins, arrow keys move between blocks, up/down/delete buttons per block. Rules in `src/kernel/pagesEditor.vey` (8 tests) plus `binRoots`, `purgePage`, `isBlankPage` in `pages.vey`. Saves are debounced (0.5 s) and written when you leave, and a late save can never bring back a deleted page. A page you created and left blank is dropped; pages from your old notes are never dropped. **Tried by hand in a browser** (see Tested) | **Done** |
| 5 | **Databases screen** (`src/apps/DatabaseTable.vey`, wired into the page editor): "Turn into a table" on any page and "Turn back into a page" (two taps, rows stay as pages). Table with a Name column plus text columns: rename in the header, ⋯ menu to move left or right or delete (two taps, removes the column's text), + to add a column (up to 20), New row, type in cells (saved when you leave the cell or press Enter), open a row as its own page (its columns show as boxes above the writing), delete a row (goes to the bin, Restore puts it back). Filters (contains, is exactly, is empty, is not empty; all must match) with a "Showing 2 of 5 rows" line, sort by any column with A to Z or Z to A. Tables show as ▦ in the page tree and their rows stay out of it. `test/databases.test.vey`: 8 tests. **Tried by hand in a browser** (see Tested) | **Done** |
| 6 | **Phone/tablet polish and desktop shortcuts.** Shortcuts (rules in `pagesEditor.vey`: `shortcutFor`, `applyShortcut`, 2 tests): Cmd/Ctrl+Alt+0 to 8 change a block's type, Cmd/Ctrl+Enter makes or ticks a to-do, Alt+Up/Down moves a block, `/` on the page list jumps to search; a collapsible "Keyboard shortcuts" box on each page (hidden on phones). Only listed combos are caught so browser shortcuts keep working. Layout: 16px text in cells, filters and title on touch screens (stops the iOS zoom on focus), bigger tap targets, Name column stays put while a wide table scrolls, column menus no longer run off the right edge, typing scrolls the line into view above the keyboard, wider screens cap the writing column. Real-device test written as `NOTES_REAL_DEVICE_CHECKLIST.md` for Chris to run | **Built; real-device run not done** |
| later | Sync with the Mega backend (merge already written: `mergePages`), share a page, teams | With the Solis release |

## Data shape (stage 1)
`Page { id, parentId, order, title, blocks, updated, rev, pinned?, tags?, strokes?, deleted? }`
`Block { id, type, text, checked? }`, types: text, h1, h2, h3, todo, bullet, number, quote, code, divider.
- `rev` goes up on every edit and `deleted` is a time (a bin, not a hard delete), so two devices can merge later.
- Old notes become pages with the **same id**, so search results, widgets and the assistant keep pointing at the right note.
- A page's body is a list of blocks; the old plain body becomes one text block per line (blank lines kept), and turning the blocks back into text gives the original text exactly.

## Things to keep working when the screen is built (stage 4)
- `notesStore`, `saveNote`, `addNote`, `deleteNote` are used by the assistant, search, and the home widget (`src/apps/Notes.vey` re-exports them). Keep those functions with the same names, backed by the new pages.
- Ink (`NoteInk`) stays: it is the "Handwriting" part of a page.
- The app's lock behaviour: pages load when the device unlocks and clear when it locks (`onVaultOpen`, `onVaultClose`, `onAppDataCleared`).
- Tests that count apps or search categories (`workspaces.test.vey`) must still pass.

## Not decided yet
- Whether a database row can hold normal page content (built so it can: each row is a full page with blocks; the screen decides how to show it).
- Whether the old Journal and Voice journal tabs stay as they are (assumed: yes).

## Stage 3: how it behaves
- First unlock after the upgrade: pages are built from the old notes. Same ids, titles, text (blank lines kept), pin, tags, ink, edit times.
- After that, saved pages are used as they are. If the saved pages list is empty on purpose, the old notes are **not** brought back.
- Damaged saved entries are dropped rather than crashing the app.
- Editing a note on the old screen updates the page. A title or tag change keeps headings and to-dos on that page. Changing the text itself rebuilds the blocks as plain text lines.
- Deleting a note bins its page. Databases, their rows, and anything already in the bin are never touched by the old screen.
- Locking the device clears pages from memory, like before.
- **The old backup list is only removed if Chris decides to**: nothing in the code deletes it. A small helper `legacyNotesBackup()` reads it.

## Stage 5: tried by hand (browser, dev server, 2026-11-17)
Made a page "Books", turned it into a table, added two columns and renamed them by typing, added five rows (the first by real typing with Tab between cells). Filter "Author is exactly austen" showed 2 of 5 rows (case ignored) and the status line said so; "is empty" and "is not empty" worked with no value box. Sort by Year A to Z and Z to A kept the row with no year last both times; sort by Name Z to A worked. Opened Dune as a page: breadcrumb "Pages › Books", Author and Year shown as boxes, changed the year there and the table showed it after Done. Moved a column right; deleting a column needed a second tap and removed its text from every row in the vault. Deleted a row, saw it in the bin, restored it into the table. Reload: the ▦ marker, column, rows and sort were all still there. Turn back into a page needed two taps, the table went and the five rows were listed as pages inside it. At 375 wide there was no sideways page scroll.

## Stage 4: tried by hand (browser, dev server, 2026-11-17)
Typed a page with `# Packing` (became a heading), `[] socks` and Enter (continued as to-dos), Enter on an empty to-do (left the list), `/div` + Enter (divider, cursor moved below it), `[[Ideas` + Enter (linked an existing page), `[[Visa checklist` + Create (made a new page and the link). Saved text was in the encrypted vault and survived a reload. A link chip opened its page, which showed "Linked from: Trip plan". "Add a page inside" gave breadcrumb "Pages › Visa checklist" and Done went back to the parent. Delete put the page and its sub-page in the bin ("with 1 page inside"), Restore brought both back, and Delete forever needed a second tap and then removed both from the vault. New then Done with nothing typed left no empty page. Looked right at 800 wide and 375 wide.

## Tested
Stage 3, browser (dev server, real vault, 2026-11-17): planted 4 old-format notes (one pinned, tagged, with a pen stroke and a blank line), opened Notes. All 4 showed; storage held 4 pages with the same ids, the blank line, pin, tag and stroke kept; the old list was byte-identical to what was planted; `pagesMigratedAt` was set. Edited a title on the old screen: the page got the new title (rev 2), the old list stayed untouched. Reloaded: the edit was still there, the move did not run twice.
`npm run check` clean, full suite 456 of 456. `test/pagesEditor.test.vey`: 8 tests. `test/pages.test.vey`: 15 tests. `test/pagesCompat.test.vey`: 10 tests. `test/databases.test.vey`: 8 tests pass. `test/pages.test.vey`: 14 tests pass (shortcuts, block edits, to-dos, lossless move-over, tree and cycles, bin and restore, links and backlinks, suggestions, search, saving, merge).

## Not tested (be honest)
The old screen file `NoteEditor.vey` is still there (it holds the store bridge) but its screen is no longer shown. Not tested: a real finger and the on-screen keyboard on a tablet or phone (Enter and Backspace use real key events, which soft keyboards usually send but must be checked); drag to move a page to a new parent (the rule `movePage` exists, there is no screen for it yet); the table with a real finger and soft keyboard (Tab between cells is a desktop habit; on a tablet you tap each cell); a table with many columns or hundreds of rows (the table scrolls sideways inside its box, there is no row paging); columns other than text (number, date, tick, choice) and the board view, which are step 2b. The move-over was tried on invented notes in a dev browser, **not on Chris's real notes on his own device**; nothing runs on a real tablet or phone yet. Nothing is committed or released.
