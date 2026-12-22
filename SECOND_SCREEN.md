# Second Screen: use a Veynor laptop or tablet as a second monitor (roadmap item 6)

Status (2026-11-10): **Wi-Fi version built and tested in the browser between two Veynor OS windows.** The USB-C cable version is not built; it needs real hardware. Nothing is committed or deployed.

## What Chris asked for
- Main computer is another **Veynor device** (Veynor to Veynor only).
- **Wi-Fi now, cable later.** Touch and keyboard from the second device are part of version 1.
- Wi-Fi may use the internet; "that's why we have the cables" means the cable is the private, offline path.

## What works today
Open **Second Screen** (Start menu). One device chooses **Share this screen**, the other **Be the second screen**.
1. Host makes a pairing code (about 2,000 characters; it is squeezed so it can be copied).
2. The other device pastes it and makes an answer code; the host pastes that back.
3. Both devices show the **same six numbers**. The owner checks they match (this proves nobody sat in the middle), then presses **They match. Share my screen**; only then does the browser ask what to share.
4. The second device shows the host's screen. Tap, drag, scroll and type on it and the host's Veynor OS responds. Full screen and an on-screen Keyboard button are included.
5. A red dot sits in the host's menu bar while sharing. Pressing it stops the share. Locking the host stops it too. The host can also press Stop, or end the share from the browser's own sharing bar.

## Short code (added 2026-11-10, local only)
The host can press **Make a short code** (for example `K7M 2QX`); the other device types it. A small relay on the Mega backend passes only the two connection messages. The picture, touches and keys still go straight between the two devices. If the relay cannot be reached, the app says so and the long copy-and-paste code still works. Plan and rules: `SECOND_SCREEN_RELAY_PLAN.md`. **The backend relay is live (deployed 2026-11-10, commit ff7a11c).** The OS side was released 2026-11-12 as a public test build at https://chriscancod.github.io/veynor-os-web/, so the short code works there too.

## Safety rules built in
- No servers: the devices swap codes by hand and connect directly (WebRTC with no outside servers), so both must be on the same Wi-Fi and the picture never leaves that network.
- The share is refused while Anti-spy mode is on.
- The second device can only send checked messages: touch, mouse, wheel, key, short text. Anything out of range or the wrong shape is dropped. Rate limited (120 a second).
- Input is accepted only after the host approved the matching numbers, and only while sharing.
- Input acts only inside Veynor OS (a browser page cannot control other apps or the computer).
- Codes expire after 10 minutes and carry a typo check.

## Files
| File | Job |
|---|---|
| `src/kernel/secondScreen.vey` | Pure rules: pairing codes, six-number check, message checking, flood guard, touch maths |
| `src/kernel/secondScreenLink.vey` | The WebRTC connection and the host/screen steps |
| `src/kernel/secondScreenHost.vey` | Turns a checked touch or key message into a real action on the host page |
| `src/apps/SecondScreen.vey` | The screens and buttons |
| `test/secondScreen.test.vey` | 12 tests (codes, checks, touch maths, flood guard) |
| `src/shell/Chrome.vey`, `DesktopShell.vey` | The red sharing dot; pointer capture no longer crashes for a remote finger |
| `src/apps/registry.vey` | New `second-screen` app (app count 46, launcher 22) |

## Tested
- Unit tests: 12 new; `npm run check` clean; full suite 405 of 407, the 2 failures are the known load-sensitive 20,000-line speed tests, which pass alone (28 of 28).
- Browser, two Veynor OS tabs on one machine, with a fake screen source: pairing, matching numbers on both sides, 640x400 video playing on the second tab, a touch on the second tab opened the host's Search and focused its box, typing "cam" plus Backspace left "ca", the red dot ended the share and told the second tab.

## NOT tested (be honest)
- Two **real devices** on a real Wi-Fi network (router rules can block direct connections, for example "client isolation").
- A real screen picker (`getDisplayMedia`); the test used a fake one.
- A real finger on a real tablet, and the on-screen keyboard there.
- Dragging windows with a remote finger (the code path exists; not exercised).
- Audio is not sent. Only the picture, touch and keys.
- The "extend the desktop" idea (a real second desktop, not a copy) is **not** built: this version shows the same screen on the second device. A true extended desktop needs the OS to own a second virtual screen.

## Cable later (the real hardware path)
A browser cannot route video over USB-C (see HARDWARE_AND_BACKEND_NOTES.md). The cable version needs a Veynor host on both computers plus USB4/Thunderbolt display routing or a supported dock. The message rules in `secondScreen.vey` (touch, key, wheel, text) are written independent of WebRTC so the cable can carry the same messages. Plan: (1) define the cable transport (USB network or DisplayPort alt-mode) when hardware exists; (2) swap the connection in `secondScreenLink.vey`; (3) keep pairing numbers; (4) real-device tests.

## Next steps (in order)
1. Test on two real devices on one Wi-Fi.
2. Ask Chris whether to build a code-free pairing (a Night Inc relay) so the codes need not be copied. That needs a backend route and a privacy review, since the picture would travel through a server.
3. A true extended desktop (second virtual screen) instead of a copy.
4. Cable transport once hardware exists.
