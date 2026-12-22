# Second Screen: pairing relay plan (no copying long codes)

Status: **BACKEND DEPLOYED 2026-11-10 (commit ff7a11c on mambru-backend `main`, live at https://mega-backend-production.up.railway.app/api/second-screen). The OS side is built and tested locally and was released 2026-11-12 as a public test build at https://chriscancod.github.io/veynor-os-web/ (built files only; the OS source repo is still uncommitted).** Chris's answers: (1) same Wi-Fi only, yes; (2) keep the long manual codes as the offline fallback, yes; (3) a "your devices" list, yes, but it needs account plumbing and is the next step, not built yet.

What exists now: backend `mambru-backend/lib/screenRooms.js`, `routes/secondScreen.js` (mounted at `/api/second-screen` in `server.js`), `test/screenRooms.test.js` (10 tests); OS `src/kernel/secondScreenRelay.vey`, link and screen changes, `test/secondScreenRelay.test.vey` (8 tests). Verified with two browser windows against a local copy of the relay: short code, matching numbers, video, offline fallback, room deleted after use. **Deployed with Chris's go-ahead. Live check passed: create, join, answer, collect once, room deleted, and the browser preflight. The full backend suite could not be run here because most tests need a test Postgres (158 of 164 failures say so; the rest are coupon-race tests needing the same database, plus an unrelated clientip test). The 107 runnable tests all pass, including the 10 relay tests.**
Part of roadmap item 6. The Wi-Fi version it improves is described in `SECOND_SCREEN.md`.

## The problem
Today the two devices swap two ~2,000-character codes by hand. That works on one computer and with a shared clipboard, but is awkward between a laptop and a tablet.

## The idea in one paragraph
Use a tiny **meeting-room relay** on the Mega backend, like the one that already runs Clikey Chess (`mambru-backend/lib/chessRooms.js`). The host asks for a short **room code** (6 letters, for example `K7M2QX`). The other device types that code. The relay passes only the two small connection messages (offer and answer) between them. **The screen picture still goes directly between the two devices, never through the server.**

## What the user sees
1. Host: Share this screen. A short code appears, for example `K7M2QX`, good for 10 minutes.
2. Other device: Be the second screen. Type `K7M2QX`.
3. Both show the same six numbers (the existing check). The host approves. Screen sharing starts.
No copying, no pasting. The manual codes stay as a fallback for offline use (that is the "no internet" path).

## Relay design (copy the chess-rooms pattern)
- **Where:** new `lib/screenRooms.js` plus `routes/secondScreen.js` in `mambru-backend`, mounted at `/api/second-screen`.
- **Stored in memory only:** room code, host token, screen token, the offer text, the answer text, created and last-seen times. No database, no accounts, no IP, no device name, no logs of content. Wiped when the process restarts.
- **Limits:** codes expire after 10 minutes, a room holds exactly two parties, each message at most 16 KB, at most 2,000 open rooms, per-IP rate limits using the existing `lib/limits.js`, rooms deleted as soon as the answer is delivered and picked up.
- **Endpoints (all JSON, no cookies):**
  - `POST /rooms` returns `{ code, hostToken }`. Body: `{ offer }`.
  - `GET /rooms/:code` returns `{ offer }` once, and marks the room as joined.
  - `POST /rooms/:code/answer` with `{ answer }` (needs the joining device's token from the GET).
  - `GET /rooms/:code/answer` (host, with `hostToken`) polls every 1 to 2 seconds until the answer arrives, then the room is deleted.
  - `DELETE /rooms/:code` (host) to cancel.
- **Guessing protection:** 31-symbol alphabet with no look-alike letters (as in chess), 6 characters (about 887 million codes), 10-minute life, a small number of wrong tries per IP then a cool-down, and the six-number check means a guessed code alone cannot see a screen.

## Why it is safe to use a server here
- The server sees only the offer and answer text. That contains network addresses and a security fingerprint, not any screen content.
- The six-number check is computed from those fingerprints on both devices. If the relay (or anyone) swapped a message, the numbers would differ and the owner would press "They don't match".
- The video, touch and keys still go peer to peer, and stay on the same Wi-Fi unless a public STUN/TURN server is added. This plan does **not** add one.

## Changes in the OS (client)
- `secondScreenLink.vey`: add `hostStartViaRelay()` and `screenJoinViaRelay(code)` that call the relay, then reuse the existing connection steps. Keep the manual-code path.
- `SecondScreen.vey`: a short-code box and a "Use a code instead of copy and paste" choice; offline mode keeps the long codes.
- New file `secondScreenRelay.vey` (pure URL building, response checking, polling with a stop) with tests.
- Use `NIGHT_BACKEND_URL` from `nightBackend.vey`. Show "Needs internet" when offline and fall back to manual codes.
- Respect Anti-spy and the existing consent rules; show a one-line note that a server helps the two devices find each other.

## Tests to write
- Backend (node:test, no network): code format and uniqueness, expiry, single use, two-party limit, size limits, rate limit, wrong-token rejection, offer returned once, room deleted after answer pickup, restart wipes everything.
- Client: relay response checking, polling stops on cancel and on expiry, falls back cleanly when the relay is down, the six numbers are unchanged by relaying.
- Manual: two real devices on one Wi-Fi using only the short code.

## Rules for shipping it (from the money and safety rules)
- A backend change deploys when pushed to `main` on the Mega repo. **Do not push or deploy without Chris's go-ahead**, and run the backend tests plus a local two-window test first.
- No new paid service, no new account, no user data stored. If a TURN server is ever added later, that costs money and needs a separate decision.
- Parent check before release: this adds a server step to a feature that shares a screen. A grown-up should read the privacy line shown to the user.

## Open questions for Chris
1. Is the relay allowed to be the only path when the devices are on different networks, or must it stay same-Wi-Fi only? (Different networks needs STUN/TURN, which is a cost and a bigger privacy change. Recommendation: stay same-Wi-Fi for now.)
2. Keep the long manual codes as an offline fallback? (Recommendation: yes. It is the no-internet path.)
3. Should a signed-in Night.inc user also see "Your devices" and tap one instead of typing a code? (Nicer, but needs account plumbing. Recommendation: later.)

## Estimate
About 1 to 2 focused days: relay and backend tests (0.5 to 1 day), client changes and tests (0.5 day), two-window verification and docs (0.5 day). Real-device testing still needs two actual devices.

## Order of work
1. Backend `screenRooms.js` plus tests (local only).
2. Client relay file plus tests.
3. UI choice and fallback.
4. Two-window verification.
5. Chris reviews, then and only then a backend commit and deploy.
