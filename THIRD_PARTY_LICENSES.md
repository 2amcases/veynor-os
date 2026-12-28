# Third-party licences — check of 2026-12-21

Checked from `package-lock.json` (487 npm packages), `linux/handtrack/requirements.txt`,
the Rust `Cargo.lock` (106 crates, not yet checked one by one) and files in `public/`.

## Result: nothing blocks open-sourcing under MIT or GPL-3.0

| Licence | npm packages | Notes |
|---|---|---|
| MIT | 385 | fine |
| ISC, BSD-2/3, 0BSD, BlueOak, Unlicense, CC0 | ~50 | fine |
| Apache-2.0 | 25 | fine; keep their NOTICE files if we ship them |
| MPL-2.0 | 12 | `lightningcss`, **dev-only** build tool; not shipped |
| LGPL-3.0-or-later | 14 | `@img/sharp-libvips-*`, pulled in by `@huggingface/transformers`; native libs loaded at runtime (dynamic), so OK. Must stay replaceable; don't statically bundle |
| CC-BY-4.0 | 1 | data package (caniuse-lite, dev-only); attribution in its own folder |

## Direct runtime dependencies

| Package | Licence |
|---|---|
| react, react-dom | MIT |
| @anthropic-ai/sdk | MIT |
| @huggingface/transformers | Apache-2.0 |
| @mediapipe/tasks-vision | Apache-2.0 |
| fflate | MIT |
| leaflet | BSD-2-Clause |

## Assets and other code

| Item | Licence / source | Action |
|---|---|---|
| `public/mediapipe/wasm/*` | MediaPipe, Apache-2.0 | keep; include Apache notice |
| `public/models/hand_landmarker.task`, `blaze_face_short_range.tflite` | Google MediaPipe models, Apache-2.0 (per MediaPipe model cards) | confirm model card, add attribution line |
| Map tiles `tile.openstreetmap.org` | OSM data ODbL; tile use policy | show "© OpenStreetMap contributors" on the map; heavy use needs our own tile server |
| `linux/desktop/classic-lock/aurora.png` | Mambru's own, drawn by `make-wallpaper.mjs` beside it | none needed |
| `public/*.svg`, `vscode-vey/icon.svg`, `linux/desktop/probro/probro.svg` | Mambru's own logos | code licence doesn't cover trademarks — say so in README |
| Python: `mediapipe` (Apache-2.0), `python-xlib` (LGPL-2.1) | pip | fine; installed on the user's PC, not bundled |
| Rust crates in `vhand` and `vhand-send` (83 for Linux) | MIT, Apache-2.0, BSD-3-Clause, Unicode-3.0 or Unlicense (checked 2026-12-22) | fine with GPL-3.0; `linux/install/collect-licenses.mjs` puts every text in the download |

## On-screen keyboard word list (`public/keyboard/en.txt`)

Built by `tools/keyboard-words.vey` from two files of the SymSpell project; the
source files themselves are not in this repo.

| Source | Licence | Credit |
|---|---|---|
| [SymSpell](https://github.com/wolfgarbe/SymSpell) frequency dictionaries (commit 91fe939) | MIT, Copyright (c) 2018 Wolf Garbe | full text ships with the data in `public/keyboard/LICENSE.txt` |
| Google Books Ngram data, the source of the word counts | CC BY 3.0 | "Google Books Ngram Viewer", https://books.google.com/ngrams |
| SCOWL (Spell Checker Oriented Word Lists), used by SymSpell to filter words | SCOWL's permissive licence, Copyright Kevin Atkinson | http://wordlist.aspell.net/ |

Changes made: trimmed to the most used words and followers, counts reduced to a
rough weight, and offensive words removed.

## Fonts

Inter (`public/fonts/inter.woff2`), Copyright 2016 The Inter Project Authors, SIL Open Font License 1.1. The full text is in `public/fonts/LICENSE-Inter.txt`.

## Printing (installed from Debian or Ubuntu, not part of the download)

The installer asks Debian or Ubuntu for these programs. Veynor starts them and copies none of their code. Their full
licence texts are in `/usr/share/doc/<package>/copyright` after installing. Licences as in Debian 13.

| Package | Licence |
|---|---|
| cups, cups-client, cups-ipp-utils | Apache-2.0 with a GPL-2/LGPL-2 exception; small parts Zlib and BSD-2-Clause |
| cups-filters | Mixed: GPL-2, GPL-2+, GPL-3, GPL-3+, LGPL-2.1+, MIT |
| cups-pk-helper | GPL-2+ |
| avahi-daemon | LGPL |
| libnss-mdns | LGPL-2+ |
| ipp-usb | BSD-2-Clause |

AirPrint and CUPS are trademarks of Apple Inc. IPP Everywhere is a trademark of the IEEE-ISTO.
