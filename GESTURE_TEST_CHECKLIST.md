# Gesture Control: hands-on test checklist

This checklist covers steps 12 and 13 of [GESTURE_FINISH_PLAN.md](GESTURE_FINISH_PLAN.md). Work top to bottom. Tick a box only when its check passes. If one fails, write what happened next to it and keep going: tuning (part H) fixes failures afterwards.

**Before you start**
- Sit at the desk with your elbow resting, your hand low, and normal room light.
- Plan on about 1.5 hours. Take a break between parts. Your arm counts as test equipment, and a tired arm gives bad numbers.

**For every result, write down:**
- the date;
- the camera (FaceTime HD through the Mac);
- the lighting: day, lamp or dim;
- the build: the bundle SHA-256 starting `4e04f7be`.

---

## A. Install check (5 min)

- [x] **The deploy finished** (done 2026-12-14 20:09). Undo command: `sh ~/veynor-backups/gesture-20261214-200939/rollback.sh`
- [x] **The VM password is changed** (done 2026-12-14 in Settings → Privacy & security → Passcode).
- [x] **The file server is stopped** (done).
- [ ] **Gesture Control opens.** It's in Veynor Settings → Gesture Control, or the "Hand Tracking" menu entry.
- [ ] **New sections are there:**
  - **Test runs**;
  - **Gestures per app**;
  - **Snap to nearby buttons and links**;
  - **Undo last window action**;
  - the Mac camera state line.

## B. Start up and the camera (10 min)

- [ ] **The Mac tracker connects.** Run the command below in a Mac terminal. macOS may ask whether Terminal can use the camera.
  ```bash
  cd linux/handtrack && bash mac/run-mac.sh
  ```
  Then press **Start** in Gesture Control. It says the Mac camera is on and shows the fps.
- [ ] **It starts paused.** Nothing moves until you press **Resume**.
- [ ] **First-use lessons appear.** The "Try it (1 of N): Point" card shows.
- [ ] **Lessons advance by doing:**
  - point, and the lesson changes to click;
  - click, and it changes to scroll;
  - and so on.
- [ ] **Lessons stay gone.** Finish them or press "Stop showing these", then close and reopen Gesture Control. The card stays hidden.
- [ ] **Idle turns the camera off.** Take your hand away and wait for the idle pause. All of these happen:
  - the Mac terminal prints `camera off`;
  - the Mac's green camera light goes out;
  - Gesture Control says the Mac camera is off.
- [ ] **Only Resume turns it back on.** While the camera is off, making a fist or pressing Super+G does nothing. **Resume** brings the camera back within about 2 s.
- [ ] **Screen lock turns the camera off.** Lock the VM screen, and the camera turns off. Unlock it: the camera stays off until you press **Resume**.
- [ ] **Quit turns the camera off.** Press **Stop** in Gesture Control, and the camera turns off.
- [ ] **A restart stays paused.** Press **Start** again while the camera is off. vhand comes up paused, and the camera stays off until **Resume**.

## C. Take over and undo (10 min)

- [ ] **Mouse takes over.** Start a pinch-drag, then move the mouse or trackpad. The gesture cancels, the state line says why, and nothing is left held down.
- [ ] **Keyboard takes over.** Type mid-gesture. The gesture cancels with a reason.
- [ ] **Super+G** cancels and pauses at any moment.
- [ ] **Undo a window switch:** do the switch, then press **Undo last window action** within 10 s. It's undone.
- [ ] **Undo a minimize:** do the minimize, then press **Undo last window action** within 10 s. It's undone.
- [ ] **Super+Z** does the same undo, if that key was free when you installed.
- [ ] **Undo times out.** After 10 s, undo says "Too late to undo".

## D. The 19-of-20 gates (about 40 min). Use Test runs.

**For each gate:**
1. Open **Test runs** and pick the gate.
2. Press **Start**.
3. Make 20 deliberate attempts, tapping **Hit**, **Miss**, **Wrong** or **Duplicate** after each one.
4. Press **Save**.

**A gate passes when:**
- at least 19 of 20 attempts are hits;
- there are 0 Wrong and 0 Duplicate taps;
- the panel says "Meets the target".

Do each core gate with your right hand, then again with your left. Use **Hand: left/right** in Gesture Control to switch.

| Gate | Right hand | Left hand | Notes |
|---|---|---|---|
| Pinch-click, small targets (toolbar icons, checkboxes) | [ ] __/20 | [ ] __/20 | |
| Pinch-click, large targets (dock icons, big buttons) | [ ] __/20 | [ ] __/20 | |
| Smart Search (two-finger pinch) | [ ] __/20 | [ ] __/20 | median open ≤ 250 ms? ___ |
| Window switch | [ ] __/20 | [ ] __/20 | |
| Minimize | [ ] __/20 | [ ] __/20 | |
| Workspace swipe (if three-finger swipe is on) | [ ] __/20 | [ ] __/20 | |

## E. Nothing-happens tests (15 min)

- [ ] **Rest and type for 10 minutes.** Pick the **Rest and type** gate and Start. For 10 minutes, type in a text editor and rest your hands naturally; don't do gestures. Pass: **0 actions seen**, and the panel says "Meets the target". Save it.
- [ ] **A resting open palm does nothing:** no search, no pause, no clicks.
- [ ] **Smart Search first use:** over 10 minutes of ordinary use, Smart Search never opens by accident. It still opens in one step with the Super key and the dock V.

## F. Cancel trials (10 min). Use the "Cancel trials" gate.

- [ ] **Return to start:** begin a window switch, move back to where you started, and release. It cancels and says "moved back".
- [ ] **Tracking lost:** take your hand out of view mid-gesture. It cancels, and nothing stays held down.
- [ ] **Mouse mid-preview:** start a window switch and move the mouse during the preview. It cancels.
- [ ] **App change mid-gesture:** switch apps with Alt+Tab during a gesture. It cancels and says "app changed".
- [ ] Save the run.

## G. Speed, everyday conditions, snapping (15 min)

- [ ] **Speed:** after any saved run, check **Linux processing** in its summary. Pass: the 95% figure is under 20 ms.
- [ ] **Mac capture to send:** write the median down: ____ ms. The target is under 30 ms.
- [ ] **Dim light:** turn off a lamp. Pointing and clicking still work, maybe more slowly.
- [ ] **Angle and distance:** tilt the camera or sit farther back, and it still tracks.
- [ ] **Second hand in view:** the pointer doesn't jump to the other hand.
- [ ] **Partly hidden hand:** with your hand half behind a mug, nothing clicks by itself.
- [ ] **Snapping on and off:**
  1. Run **Pinch-click, small targets** with **Snap to nearby buttons and links** off.
  2. Run it again with snapping on.
  3. Compare the hits and the time. Off: ___/20 in ___ s. On: ___/20 in ___ s.

  When snapping is on, a blue outline should appear on the button you're aiming at.

  **Install note (2026-12-14):** the install log said the VM's accessibility bus (AT-SPI) wasn't running. Snapping needs it. If no outline ever appears, that's the likely cause, not a gesture bug. Tell Claude, and the fix is to turn on accessibility support in the VM.
- [ ] **Per-app gesture:**
  1. In **Gestures per app**, set Firefox (or any app) so the two-finger pinch does nothing.
  2. Check it does nothing in that app but still opens Smart Search elsewhere.
  3. Clear the setting afterwards.

## H. Tune and choose defaults (step 13)

- [ ] **Fix each failure.** For every failed row above, tell Claude which gate failed and paste the run file from `~/.local/share/veynor-hand/runs/` in the VM. Claude fixes it, rebuilds, and you redeploy and rerun **only that gate**.
- [ ] **Choose the default gestures.** Pick at most **6** to have on by default, only from ones that passed. Everything else stays opt-in or off.
- [ ] **Record the results.** Ask Claude to write them into the Build status table in [GESTURE_DESKTOP_PLAN.md](GESTURE_DESKTOP_PLAN.md).

When every box is ticked, Gesture Control is finished. Post a new vid.

---

**If anything goes badly wrong:** run the undo line from part A in a VM terminal. It puts back the old build and keeps all your settings.
