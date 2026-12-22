# Markdown to PDF: a Veynor OS feature (roadmap item 139)

Turn any `.md` file on the device into a clean PDF, inside the OS. Works offline, nothing leaves the device, and it
uses no print dialog (a phone WebView can't be trusted to have one).

## Where it lives
- **App:** `src/apps/MarkdownToPdf.vey`, registered in `src/apps/registry.vey` with `embeddedIn: 'files'`, next to
  Unzipper (the same pattern: pick a file in Files, then run the tool on it).
- **Logic (pure functions, no UI, easy to test):**
  - `src/apps/markdownDoc.vey`: Markdown to blocks, and blocks to an HTML preview
  - `src/apps/pdfWriter.vey`: blocks to PDF bytes (our own small PDF writer)
- **Tests:** `test/markdownDoc.wip.vey` now. Rename it to `markdownDoc.test.vey` when it is all green so it joins `npm test`.
- Nothing is added to `package.json`. `fflate` (already a dependency) can compress PDF streams later if you want.

## Status (2026-10-24): built and working
All five missions are done, including the Assistant commands ("make a pdf of my notes", "convert note Shopping to pdf", "convert Plan.md to pdf"). Tests: 28 Markdown + 13 PDF, whole OS suite 191/191, `npm run check` and `npm run build` pass. Checked in the browser at desktop and phone size, and the PDFs open and extract text in poppler (`pdfinfo`, `pdftotext`). Not yet checked: a real phone, Apple Preview/Acrobat rendering of bold/italic (poppler here substitutes fonts), non-Latin text (prints `?`, by design for now).

## Missions
| # | Build | Done when |
|---|---|---|
| 1 | `markdownToHtml` in `markdownDoc.vey` | All 24 tests in `test/markdownDoc.wip.vey` pass |
| 2 | Split it: `parseMarkdown(text): Block[]` plus `blocksToHtml(blocks)`. `markdownToHtml` becomes the two chained | Same 24 tests still pass, and you wrote 5+ tests for the `Block` shapes |
| 3 | `pdfWriter.vey`: blocks to a valid PDF (Letter or A4, wrapped paragraphs, headings, lists, code, tables, page breaks) | The file opens in Preview, a phone viewer and `pdfinfo`/`qpdf --check` if installed; text is selectable |
| 4 | `MarkdownToPdf.vey` app: pick a `.md` from Files (or paste), see the preview, press **Save PDF** into Files | Works at phone, tablet and desktop sizes; light and dark; no console errors |
| 5 | Register it, add the app tests to `apps.test.vey`-style checks, run `npm run build` and `npm test`, then try it on the Assistant ("convert my notes to PDF") | `npm test` and `npm run build` green; Assistant command works |

## The one hard part (Mission 3), so you can plan for it
A PDF is a text file of numbered objects plus a table that says where each one starts (byte offsets). The standard
fonts (Helvetica, Times, Courier) are built into every viewer, so you don't have to embed fonts. What you do have to
do yourself: measure text width to wrap lines (each font has a width table), keep track of the y position, start a
new page when you run out of room, and write the offset table correctly. Start with one page that says "Hello"
and grow it from there.

## Rules (they apply to every mission)
- **No raw HTML ever passes through.** Only http, https, mailto and relative links/images become links/images.
  Files the OS opens may come from other people, so treat their text as hostile.
- Apps need a granted permission to touch files (see how `Unzipper.vey` and `src/kernel/files.vey` do it).
- No new packages without writing down why, size and license first.
- One real-device check before it's called shipped (touch targets, big files). The OS runs in a browser today, not on a phone yet.

## Run the tests
```bash
cd the-universal-veynor-os
node --experimental-strip-types --no-warnings --import ./lang/register.ts --test test/markdownDoc.wip.vey
```
Tip: one level at a time: add `--test-name-pattern="Level 1"`.

## Estimate
Roughly 12-20 hours of your time across the five missions (the PDF writer is half of it). Ship target:
a few weeks at 11 h/week, as a feature inside the OS, not a separate website.
