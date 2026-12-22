# The Veynor keyboard

Our own on-screen keyboard for touch screens. Everything runs on the device; it needs no internet.

## What it does

- Shows when you tap a text box, on a touch screen with the phone or tablet layout (under 1100px wide).
  Never on the desktop layout or the Linux desktop. **Settings → Sound & apps → Keyboard** turns it off,
  which brings back the device's own keyboard.
- Letters, numbers and symbols. Shift, caps lock (double tap), held Delete repeats, slide on space to
  move the cursor, hold a key for accents, a hide button, and a Return key named for the box.
- Email, web address, number and phone layouts.
- Word suggestions, next-word suggestions, autocorrect, glide typing and text shortcuts.
- Learns words you use (off switch, and **Clear learned words**, two taps).

## Files

| File | What is in it |
|---|---|
| `src/kernel/keyboardEngine.vey` | the typing rules: suggestions, spaces, capitals, undo, glide insert |
| `src/kernel/keyboardCorrect.vey` | autocorrect |
| `src/kernel/keyboardGlide.vey` | glide matching |
| `src/kernel/keyboardLexicon.vey` | reads the word file |
| `src/kernel/keyboardWords.vey` | our own extra words and contractions (add words here) |
| `src/kernel/keyboardBlock.vey` | hashes of words that are never offered |
| `src/kernel/keyboardLearned.vey` | learned-word store and shortcut rules (no storage) |
| `src/kernel/keyboardFields.vey` | what is allowed in each kind of box |
| `src/kernel/keyboardLayout.vey` | keys, accents, letter positions |
| `src/kernel/keyboardMemory.vey` | switches, and the encrypted storage |
| `src/shell/keyboard/controller.vey` | which box has the keyboard; keeps the device's keyboard away |
| `src/shell/keyboard/fieldEdit.vey` | reads and writes the real text box |
| `src/shell/keyboard/VeynorKeyboard.vey` | keys and touches |
| `src/shell/keyboard/SuggestionStrip.vey` | the suggestion row, on its own |
| `src/shell/keyboard/keyboardStyles.vey` | look, and the room the screen makes |
| `src/apps/KeyboardSettings.vey` | the Settings section |
| `tools/keyboard-words.vey` | builds `public/keyboard/en.txt` |

## How it decides

**Suggestions.** Words that start with what you typed, ranked by how common they are, what usually
follows the word before, and how often you use them. With nothing typed: what usually comes next.

**Autocorrect** runs on space, punctuation or Return. It leaves a word alone when it is in the
dictionary, learned, or one you put back; when it has a digit, a capital inside it or is ALL CAPS;
when it looks like part of an address or tag; and when it is capitalised mid-sentence (a name).
Otherwise it looks for close words. A swapped pair, a neighbouring key and a missed double letter cost
less than other changes, rare words are never chosen, and if two words fit about equally well it does
nothing. Delete right after a correction, or a tap on your word in the strip, puts it back.
Contractions come from a short list (`dont` → `don't`); `cant` and `wont` are changed even though they
are also words. `were`, `well`, `ill`, `its` and `id` are never changed.

**Glide.** The path is compared with the path each word would draw: position, shape, first and last
key, plus how common the word is. A double letter is one stop. A space is added after the word;
punctuation closes it up; Delete right after removes the whole word.

**Shortcuts** apply when the word is finished. Up to 50; 2 to 20 characters; phrase up to 200.

## Privacy rules

- Learned words, word pairs, restored words and shortcuts are stored only in the encrypted vault, under
  `system.keyboard`. They load on unlock and leave memory on lock. The `system.` name keeps them out of
  Home Cloud Sync. Nothing is sent, logged, or given to analytics or the Assistant.
- A new word counts after 3 uses. Caps: 1500 learned words, 300 waiting, 3000 pairs, 500 restored.
- `policyFor` starts with everything off; a box must qualify.
  - Password, passcode, one-time code, card and token boxes: keys only. No suggestions, correction,
    glide, shortcuts, pop-ups or key highlight.
  - Email, web address, phone and number boxes: keys only.
  - `data-no-learn` on a box or anything around it (or `<AppPage noLearn>`): keys only.
    Used for the Browser address, the Passwords app, wallet cards, SOS contact, lost-device contact,
    VPN server and config, Second Screen codes and typing, and the shortcut editor.
  - `spellcheck={false}` (code lines, search): no correction, no capitals, nothing learned.
  - Search boxes: suggestions, but no correction and nothing learned.
- **Adding a new private text box? Put `data-no-learn` on it.**

## Rebuilding the word file

The two SymSpell source files are not kept in this repo. Get `frequency_dictionary_en_82_765.txt` and
`frequency_bigramdictionary_en_243_342.txt` from <https://github.com/wolfgarbe/SymSpell> (commit
`91fe939e9c1259813ee817e95239629c5badf8ec`), put them in one folder, then from the repo root:

```bash
KEYBOARD_SOURCES=/path/to/folder npm run vey -- run tools/keyboard-words.vey
```

It keeps the whole word list (trimming it made real words get "corrected"), keeps up to 8 followers for
common words and removes blocked words. Result: about 916 KB (437 KB compressed). The PWA caches it
(`keyboard/*.txt` in `vite.config.ts`). Credits: `THIRD_PARTY_LICENSES.md` and
`public/keyboard/LICENSE.txt`.

## Measured (21 December 2026, on a Mac, not a phone)

Fixed lists in `test/keyboardLists.vey`, written before the engine.

| Test | Result |
|---|---|
| 102 typos | 95 fixed, 1 wrong (`peice` → `price`), 6 left alone |
| 47 words meant as typed, mid-sentence | 0 changed (`Mateo` → `Mate` if it starts a sentence) |
| 77 simulated glides with wobble | 73 first choice, 76 in the first three |
| Real words from a Webster list that are not in our file (mostly obscure) | 15.7% get changed |

The glide paths are simulated, so real fingers will do differently.

## Known limits

- English only.
- A box inside another site or a shop app (a sandboxed frame) cannot be reached, so the device's own
  keyboard shows there. So do `window.prompt` boxes (for example "New folder" for home screen folders).
- Tried on a real iPhone and iPad on 2026-12-22 and it worked well. Not yet tried on Android, offline or from the home screen.
- Screen readers: every key is a named button and can be activated, but focus jumps back to the text box
  after each key and suggestions are not announced. With a screen reader, turning our keyboard off is
  the better choice for now.
- At 375px wide, letter keys are about 37px wide (48px tall). There are no dead gaps between them.
- A name at the start of a sentence can be corrected. Delete puts it back.
- Email and number boxes do not report the cursor position, so the space-bar slide does nothing there.
- With a physical keyboard the keyboard hides; tap a text box to bring it back.
- The keyboard is drawn above the brightness dimmer, so it stays at full brightness.
- A correction or shortcut in a box with a length limit is cut at the limit.
- The word file is read the first time the keyboard opens (about 0.1 s on a Mac, longer on a phone).
  Typing works while it loads.

## A touch bar

`SuggestionStrip` only draws `{ text, kind }[]` and reports a tap. `KeyboardEngine` knows nothing about
keys on screen. Another surface would:

1. make an engine with the same store (`learnedData`, shortcuts, `saveLearned`) and give it the lexicon;
2. on every change, show `engine.strip(textBeforeCursor, policyFor(describe(box), settings))`;
3. send typed characters through `engine.type`, Delete through `engine.backspace`, taps through
   `engine.pick`, and apply the returned `{ remove, insert }` with `applyEdit`.

The word-file loader lives in `VeynorKeyboard.vey`; move it to a small shared file when a second surface
needs it. No touch bar is built.

## Real phone checklist

To get the build onto a phone on the same Wi-Fi: `npm run build`, then `npm run phone-test`, and open the
address it prints. Safari warns that the connection is not private, because this computer made its own
certificate: tap Show Details, then visit this website. Only do that for this address, on home Wi-Fi.
Offline use and the home screen (steps 1 and 9) need a properly trusted address, so they cannot be tested
this way. Stop the server when you are done.

1. Open Veynor in the phone's browser and add it to the home screen.
2. Tap a note. Only our keyboard should appear, never both.
3. Type fast with two thumbs. No letters missing or swapped.
4. Glide ten words.
5. Type `teh`, space, then Delete.
6. Hold `e` for accents; slide on space; hold Delete.
7. Turn the phone sideways while typing.
8. Tap New note: does the keyboard come up, and only ours?
9. Turn on airplane mode, close Veynor, open it again, type.
10. Lock, unlock, and check a learned name is still offered.
11. Turn **Use Veynor keyboard** off: the phone's keyboard should come back.
