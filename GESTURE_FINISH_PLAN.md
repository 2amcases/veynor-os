# Finishing Gesture Control: plan (2026-12-14)

This plan finishes the work in [GESTURE_DESKTOP_PLAN.md](GESTURE_DESKTOP_PLAN.md). That file keeps
the rules, gates and targets; this one is the order of work from here to "done".

**Done means** all of the following:
- Every core action passes its gate on the real VM with a real hand:
  - 19 of 20 deliberate attempts;
  - zero wrong or duplicate actions;
  - zero actions in 10 minutes of ordinary use.
- Gesture processing is under 20 ms at the 95th percentile (p95).
- Visible feedback is under 50 ms at p95.
- Defaults are chosen from those measurements.

The rule stays: build first, hand-test once the build steps are finished (steps 6 to 10), then tune.

## Where things stand

| Step | What | State |
|---|---|---|
| 1 | Camera cleanup | built |
| 2 | Calibrated desk pinches, per hand | built |
| 3 | Core gesture polish | built |
| 4 | Mouse/trackpad/keyboard handoff, Super+G, one hand, smaller movements | built |
| 5 | Remapping (10 gestures, allow-list) and per-app profiles by WM_CLASS | built; deployed to the VM 2026-12-14, not hand-tested |
| 6 | Target snapping (AT-SPI positions, outline, off by default) | built; deployed to the VM 2026-12-14, not hand-tested |
| 7 | Undo last window action, cancel reasons, one state line | built; deployed to the VM 2026-12-14, not hand-tested |
| 8 | Test runs: counts, timings, hand marks, gate verdict, save | built; deployed to the VM 2026-12-14, not hand-tested |
| 9 | Mac camera off on idle pause, lock and quit; on only by Resume | built; deployed to the VM 2026-12-14, not hand-tested |
| 10 | First-use lessons: point, click, scroll, window, workspace | built; deployed to the VM 2026-12-14, not hand-tested |
| — | Media, volume, window switch/minimize, workspace swipes, window snapping, momentum and zone scroll, Holo desk, learned gesture, Gesture SDK | built |

Nothing from step 5 is deployed. Nothing has been hand-tested end to end.

## Build steps

### 6. Target snapping and bigger hit areas (built 2026-12-14)

As built:
- `target_snap.rs`: pull-in at 28 px, let go at 44 px, a 10 px margin before switching to a neighbouring control. The cursor moves to the nearest point inside the control, not its center.
- `atspi_targets.rs`: a background thread reads the active window's control bounds through D-Bus with a 300 ms timeout per call. It reads again every 0.7 s while pointing, and right away after a window change or a scroll.
- Veynor apps are covered through WebKitGTK's own accessibility, not a separate WebView report.
- The outline is a click-through blue frame.

Original plan:
*Plan items: "gesture-first interface", "target acquisition"*

- **Eligible targets.**
  - Native apps: read button, link and menu-item bounds through AT-SPI (the Linux accessibility bus), only near the pointer, at most every 100 ms.
  - Veynor apps: the WebView reports the bounds of the controls in view.
  - No window titles and no text content leave the app.
- **Snap.**
  - Inside a small radius, the aim ring moves to the target's center and the target is outlined before the pinch.
  - The pinch clicks the snapped target.
  - The snap lets go once the hand moves past the release radius, or on any mouse or keyboard input.
  - Two adjacent targets are each reachable: the nearer one wins, with hysteresis so the snap doesn't flicker between them.
- **Rules.**
  - Off by default.
  - Switch in Gesture Control.
  - Never snaps during a drag, scroll, window preview or calibration.
- **Done when:** it compiles. Snapping is in the status line and the UI. Unit tests cover the radius, hysteresis and letting go.

### 7. Recovery and clear states (built 2026-12-14)

As built:
- **Undo.** Switch, minimize, workspace switch and tile each record how to put themselves back. Undo works once, within 10 seconds, from the Gesture Control button, or from Super+Z if that key was free at install. Rollback removes Super+Z. Undo checks that the window or workspace still exists.
- **Cancel reasons.** There are 10 reasons, with the same ids and words in `gestures.rs` and `handLink.vey`. The gesture bar shows the reason, and Gesture Control shows it for 5 seconds. A takeover only counts as a cancel if a gesture was underway.
- **State line.** In order: the cancel reason, Show an open hand, Tracking lost, Mouse or Keyboard has control, Engaged.

Original plan:
*Plan section: "Intent, feedback, and recovery"*

- **Undo the last window action.** Covers minimize, switch, workspace, tile and snap.
  - A Gesture Control button and a key (Super+Z, if it's free in XFCE).
  - Valid for 10 seconds after the action.
- **One state line.** The HUD and Gesture Control use the same words:
  - Show an open hand
  - Tracking lost
  - Engaged
  - Canceled: you moved back
  - Canceled: app changed
  - Mouse has control
- **Every cancel says why.** Each cancel carries its reason into the status.
- **Done when:** every cancel path in the engine reports a reason, and undo restores the window's previous state.

### 8. Measurement built in (built 2026-12-14)

As built:
- `metrics.rs` keeps the counts for the current run:
  - discrete actions;
  - cancels, by reason;
  - possible duplicates (the same action twice within 0.6 s);
  - your hand marks: hit, miss, wrong, duplicate.
- Timings, as median, 95% and max:
  - Linux processing for every frame, and for frames that dispatched an action;
  - the Mac's capture-to-send time;
  - Smart Search time to come to the front (5 s limit).
- **Test runs panel** in Gesture Control: pick a gate, Start, Stop, Save. A run saves to `~/.local/share/veynor-hand/runs/`, owner-only, and only when you press Save. The panel also shows whether the run meets its gate.
- **Not measured by software:** time until the response is visible on screen. That needs a camera or screen recording in step 12.

Original plan:
*Needed for every gate in the plan*

- **Counters.** Kept on this computer, aggregates only, with no frames or text:
  - per gesture: recognized, canceled (by reason), duplicates blocked;
  - actions during a "rest run".
- **Timing.**
  - Frame receipt to action dispatch, as p50 and p95.
  - Release to first visible cue.
  - Smart Search window-open time.
- **Test run panel in Gesture Control.**
  - Pick a gate, press Start, and the counters reset.
  - For accuracy runs, you tap Hit, Miss or Wrong after each attempt. The recognizer can't see its own misses.
  - Results can be exported as one JSON file of aggregates.
- **Done when:** the counters show in the panel, the export works, and there are unit tests for the counter logic.

### 9. Camera lifecycle in pointer mode (built 2026-12-14)

As built:
- **Protocol** (`vhand-proto`): two new signed 25-byte messages, each with its own magic inside the signed bytes, so no message can stand in for another.
  - `VC01` camera off/on, Linux to Mac.
  - `VS01` "my camera is off" beacon, Mac to Linux, every 2 s while off.
- **Linux** (`camera_link.rs`): asks for off after the idle auto-pause, on screen lock (the launcher sends `camera-off`) and on quit. Asks for on only when you press Resume. It sends only to the address signed packets came from, and resends each second until the Mac's reports agree.
- **Restart:** if vhand starts and hears the Mac's off beacon, it stays paused to match.
- **Mac** (`vhand-send`): off kills the tracker process, which releases the camera; on starts it again. Control sequence numbers must strictly rise (the VM starts each run at twice the Unix time), so an old "camera on" can never be replayed.
- **Gesture Control** shows the Mac camera state: on, off, turning off, turning on, or unknown.
- **Super+G** still only pauses, and a fist pause keeps the camera on so a fist can resume. Only the idle pause, lock and quit turn the camera off.
- **Deploy note:** update `vhand-send` on the Mac together with `vhand`.

Original plan:
*Plan item: "ergonomics"*

- **Release the camera when idle.** After the idle auto-pause, the Mac releases the camera. Today it stays on and only the VM pauses.
  - The VM sends a signed "camera-off" message back over the existing HMAC link.
  - The Mac drops the camera and shows that it's off.
  - Resume is ordinary input only: Gesture Control's Resume, the tray, or Super+G.
- **Screen lock and quit also release the camera.**
- **Done when:**
  - the camera-off message is authenticated and replay-protected like the joint packets;
  - the Mac tracker stops capture on it;
  - the indicator follows the real camera state.

### 10. First-use teaching (built 2026-12-14)

As built:
- A "Try it" card in Gesture Control's Hand tracking section shows one lesson at a time:
  - point;
  - pinch-click;
  - pinch-hold scroll;
  - switch or minimize a window;
  - change workspace.
- Lessons that don't apply are left out: pinch lessons when pinch is off, the window lesson when two-finger gestures are off, and the workspace lesson unless three-finger swipe is on.
- A lesson finishes when you actually do it. vhand reports a count of each kind of action since it started (`seen`, counts only), and the lesson is done when its count goes up.
- Each lesson has Skip, and there is "Stop showing these". Progress is saved in the app's local storage, so once the lessons are finished they stay hidden. "Show the first-use lessons again" in the Quick gesture guide brings them back.
- Logic: `advanceLessons` and the helpers in `handLink.vey`, with a test in `test/handLink.test.vey` (not run).

Original plan:
*Plan section: "Discoverability"*

- A short first-run flow in Gesture Control:
  1. point;
  2. pinch-click;
  3. then show scroll and window gestures where they apply.
- One hint at a time, and each can be dismissed.
- **Done when:** the flow is built and stays out of the way after it has been finished once.

## Test steps (after 6–10 are built)

### 11. Deploy to the VM (done 2026-12-14 20:09: web build `gesture-20261214-200939`; undo with `sh ~/veynor-backups/gesture-20261214-200939/rollback.sh`)
- Back up first. Use the existing rollback script.
- Install `vhand`, the web build and the launcher.
- Start paused. Gestures stay opt-in.

### 12. Run the gates
- **Smart Search first-use gate:** 10 minutes of ordinary use, 20 deliberate pinches, camera release, and a comparison with the Super key and the dock.
- **19 of 20 per core action:** click (small and large targets), Smart Search, window switch, minimize. Do it with each hand.
- **Cancel trials:** return-to-start, tracking loss, mouse takeover mid-preview, and switching apps mid-gesture (step 5).
- **Latency:** p50 and p95, processing and feedback, from step 8's counters.
- **Everyday sensing:** different light, camera angle and distance, a second hand in frame, partial occlusion.
- **Snapping:** compare time and misses with snapping on and off.
- Record the build, camera and lighting with each result.

### 13. Tune and choose defaults
- Fix whatever fails, then rerun only that gate.
- Set the default gesture set: at most 6 global gestures. Anything that didn't pass stays opt-in or off.
- Write the results into the Build status table in GESTURE_DESKTOP_PLAN.md.

### 14. Close out (code part done 2026-12-14; the VM password change is still open)

Connection scan, read-only review of the code (no network probing):
- **UDP link (VM):**
  - joints and beacons are accepted only from 192.168.64.1, with a valid HMAC-SHA256 tag (constant-time check) and a rising sequence number;
  - each message kind has its own magic inside the signed bytes.

  OK.
- **Camera control:**
  - the VM sends only to the address signed packets came from;
  - the Mac accepts only from its connected peer, with a valid tag and a strictly rising sequence (no replay after a gap).

  OK.
- **Control socket:**
  - owner-only (0600), and `accept()` takes only commands from fixed lists;
  - **Fixed:** it used to fall back to shared `/tmp` when `XDG_RUNTIME_DIR` was unset. Now `vhand` and the launcher both use `/run/user/<uid>`, and `vhand` refuses a folder that is not private and its own.
- **Launcher allow-list:** exact matches from fixed lists; an embedded newline cannot add a second command; `hand:` messages are only taken from Gesture Control. OK.
- **Fixed: replay after a gap.** Link protocol v2 (`vhand-proto`, magics `VH02`/`VS02`/`VC02`) uses a two-way challenge:
  - each `vhand` run sends a random nonce that Mac packets must echo;
  - each `vhand-send` run has a random session that control messages must echo;
  - `LinkGuard` refuses a falling sequence and any session or nonce seen before.

  Recordings can no longer be replayed, not even after a 2 s gap or a restart. The VM-clock dependency for camera messages is gone too.

- **Deploy server:** bound to 192.168.64.1 only, serves one folder holding only the bundle, stopped after use.

README: the handtrack README now covers install, use, pause, camera, test runs, rollback and security for the Rust version.

Original plan:
- Run the end-of-project connection scan:
  - UDP link: sender IP check, HMAC, replay guard;
  - control socket: owner-only, allow-list;
  - launcher allow-list.
- Change the VM password that was shared in chat.
- Update the handtrack README with how to install, use, pause and roll back.

## Later (not part of finishing)

- Wayland support: a separate project using the compositor's own interfaces.
- Voice and Veynor hardware on the same action layer.
- Gaze targeting.
- Two-hand window scaling.
- Moving tabs between monitors.
- A first Veynor app on the Gesture SDK.

### Fixed 2026-12-14: hand pointer lag in the VM
- Mac side was fine (30 fps, 8 ms). The lag came from UTM's virtual tablet repeating its last position: vhand treated each repeat as "the mouse took over", paused gestures for 0.35 s and reset the pointer, over and over.
- vhand now ignores tablet reports whose position did not change (`real_pointer_motion` in input.rs); a real mouse move or click still takes over at once.
- Pointer curve retuned (dead zone 4 px at 55% instead of 11.5; lighter smoothing) and a pinch now anchors to the aim from just before the pinch.
- Confirmed smooth by hand in the VM. Undo: `sh ~/veynor-backups/gesture-20261214-222530/rollback.sh`

### Fixed 2026-12-14: web changes never reached the VM
- `serve.py` serves `current/web/`, but deploy-gesture.sh copied the web build into `current/` itself. So every Vey UI change since step 8 (test runs, camera words, lessons, password form) was installed but never served; only the Rust and launcher parts went live.
- deploy-gesture.sh now copies into `web/` and refuses to switch builds unless the new Settings form is there. Installed as gesture-20261214-223333; the new password form was seen in Settings.
- Parts B–H of GESTURE_TEST_CHECKLIST.md must be tested on this build, not the earlier ones.

### Done 2026-12-14: Linux password in Settings
- Settings → Privacy & security → Passcode changes the Linux login password (4-character minimum after "Allow short passwords"). Confirmed working by Chris in the VM.
- The VM had no polkit agent, so pkexec failed; veynor-workspace now starts /usr/bin/lxpolkit first. Undo the rule change: `sudo sh ~/.local/share/veynor-linux/veynor-password-policy --undo`.

### Done 2026-12-14: dock and Mac status
- Dock: XFCE Docklike plugin (`linux/desktop/workspace/veynor-dock`). Open windows show in the dock; right-click an app to pin or unpin. Pinned: Terminal, Files, Firefox, App Finder, Software. Undo: `sh ~/.local/share/veynor-linux/veynor-dock --undo`.
- Settings → Connected services → Wi-Fi & Bluetooth shows the Mac's Wi-Fi, Bluetooth, battery and sound, read-only. `mac/host-status.py` (started by run-mac.sh) serves signed JSON on 192.168.64.1:5010; the launcher checks the HMAC with the link key and drops anything stale or unsigned. macOS hides the Wi-Fi name without Location access; we do not ask for it.

### Done 2026-12-14: Veynor OS installer (v0.1.0)
- `linux/install/`: veynor-install.sh (Debian 12/13, Ubuntu 22.04+), veynor-selftest, veynor-make-default (+ --undo, ~/veynor-rescue.sh), veynor-first-login, build-release.sh, test-install.sh (41 safety tests), README.txt.
- Safety: install never changes the login desktop; make-default needs a passing self-test (24 h, same version) and one real Veynor login; rescue works from a text console.
- Real PC mode (~/.config/veynor/host-mode = local): Settings joins Wi-Fi (nmcli) and pairs Bluetooth (bluetoothctl) from a fixed action list; webcam tracker runs locally via veynor-hand-local.
- `linux/desktop/workspace/serve.py` added to the repo (it only existed inside the VM before).
- Tested: `--check` passed in the Debian 13 VM. Full install on a clean machine: NOT yet tested. Paywall: not built (needs mom for payments + site hosting info).

### 2026-12-15: full install tested on a clean Debian 13 VM ("Veynor Install Test" in UTM)
- Made from Debian's official generic cloud image + cloud-init (user `tester`, SSH key ~/veynor-builds/testvm/key, test-only auto-login). Files in ~/veynor-builds/testvm/ (ssh.sh logs in).
- Passed: --check, full install from no desktop (778 packages), webcam setup on Python 3.13 via uv + Python 3.12, first login (48 menu entries, dock pins, full screen), Settings Connected services (cable/no adapters shown right), reinstall over an existing install, self-test, make-default + reboot into Veynor, rescue restores the old login file.
- Bugs found and fixed: apt keyboard question froze the install; self-test hang when a tool timed out (no Bluetooth); make-default could not see the root-only AccountsService file, so it overwrote it and the rescue deleted it; Wi-Fi said "on" with no adapter and ignored the cable; buttons unstyled. 47 safety tests now.
- Still untested: real PC hardware (Wi-Fi join, Bluetooth pairing, webcam), Ubuntu.

### 2026-12-15: Ubuntu 24.04 test ("Veynor Ubuntu Test" in UTM)
- Passed: --check, full install + webcam (native Python 3.12), first login, dock, Settings (sandbox on), self-test, make-default + reboot into Veynor, rescue byte-identical.
- Bugs found and fixed: (1) Ubuntu 24.04 blocks user namespaces, so WebKit's sandbox failed and NO Veynor window could open, while the self-test still said PASS. Fix: AppArmor profile (like Ubuntu's epiphany one) for a ROOT-OWNED copy /usr/local/lib/veynor/veynor-workspace; ~/.local/bin/veynor-workspace is a wrapper. New MUST self-test check runs `veynor-workspace --sandbox-check`. (2) No Docklike in Ubuntu 24.04: veynor-dock falls back to Xfce window buttons (icons) + launcher pins, no password prompt. (3) apt now waits for the package lock (Ubuntu auto-updates on first boot).
- Re-checked on Debian 13 after the fixes: self-test incl. sandbox passes, no AppArmor profile added there.
- Seen once, not reproduced: an Xfce "does not exist at path /org/xfce/..." box during the first-login panel restart.
- Test-VM only: Ubuntu kernel locks up in raid6_pq with AVX-512 under HVF; VM runs with avx512 flags off.
- 50 safety tests.
