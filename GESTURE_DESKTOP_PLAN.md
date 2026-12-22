# Veynor desktop gestures: plan

Goal: gestures are a **shortcut layer** on the Linux desktop. They never replace the mouse and
keyboard, and they never surprise you. Ship in three phases. Each phase must pass its gate before
the next one starts.

## Where we start (2026-12-12)

- The engine is `src/kernel/handTracker.vey`, `gestures.vey`, `gestureService.vey`,
  `gestureClick.vey` and `gestureShortcuts.vey` (on-device MediaPipe). The UI is Gesture Lab
  (`src/apps/GestureLab.vey`) and `src/shell/GestureOverlay.vey`.
- Today it runs **inside each Veynor window's page**. On the one-desktop Linux build, each tool is
  its own window, so a gesture in one window can't reach the desktop, Smart Search or other apps.
- It aims a cursor and pinch **clicks** by default. Your lab run caught 14 of 20 intentional pinches
  and added 42 counts at rest (none of those opened Smart Search).
- The UTM guest has **no camera device** (`/dev/video*` is missing). Real-hand tests need a USB
  webcam passed through to the VM in UTM. Until then, Phase 1 is tested with recorded landmark clips.

## Rules for every phase

1. **Trust first.** Resting, typing or losing tracking does nothing. When tracking comes back,
   a neutral (open, relaxed) hand must be held before the next gesture counts. A gesture never
   confirms a purchase, a send or a delete.
2. **One gesture, one action.** Holding a pinch never repeats it. Every gesture has a short
   cooldown.
3. **Feedback on every beat.** You can always see when gestures are ready, when one registered,
   when it was rejected, and when tracking paused.
4. **Comfort.** Elbow down, a small thumb–index pinch, hand low in the frame. No arms in the air
   for everyday gestures.
5. **Easy to stop.** On-device only. Off by default. A tray icon shows when the camera is on and
   pauses in one click. A keyboard shortcut pauses too. The camera stops on pause, screen lock,
   or quitting.
6. **Every gesture has a non-gesture route.** A menu entry, a key, or the dock does the same thing.
7. **Forgiving, not trigger-happy.** Thresholds scale with hand size. Direction tolerance is ±20°.
   Intent needs both distance and speed, so slow drifts and scrolling don't count.
8. **Small vocabulary.** At most 6 global gestures, owned by the OS. Apps don't get to redefine them.

## Engineering standards for release

1. **Recognition accuracy.** Support both hands and cover a range of hand sizes, skin
   tones, lighting conditions, and seated camera positions. Report results per gesture and
   per condition so an average cannot hide a weak gesture or setup.
2. **Responsiveness.** Measure tracking cadence, gesture processing, and visible feedback
   separately. Publish the camera, hardware, lighting, and build used for measurements.
3. **Natural gestures.** Keep pointing for aim, a short index-thumb pinch for clicks, a
   held pinch for dragging or scrolling, and a two-finger pinch-drag for window switching.
   Keep the fist hold for pause and the relaxed open palm for rest and re-arming. Evaluate
   fist grabbing, palm pause, a two-finger scroll pose, or a standalone app swipe only if
   an explicit mode resolves the conflict and the new mapping improves accuracy or comfort.
4. **Intent detection.** Combine neutral re-arming, calibrated distance, motion, and timing
   with the current gesture state. Require deliberate release for window actions and cancel
   on tracking loss, ambiguous direction, or a return to the starting position.
5. **Ergonomics.** Design everyday motions for a relaxed hand and supported elbow. Allow
   sensitivity and range-of-motion adjustment. While resting, suspend gesture actions.
   After prolonged inactivity, release the camera and offer an explicit resume control
   through ordinary input.
6. **Gesture-first interface.** Use larger hit targets, restrained snapping near eligible
   controls, and previews for window moves, switching, and contextual actions. Snapping must
   disengage smoothly when the user moves away or switches input.
7. **Hybrid input.** Mouse, keyboard, and touch can take over immediately. Release any
   held gesture input during handoff. Keep a conventional route to every essential action.
   Voice and Veynor hardware can use the same action layer later.
8. **Privacy and sensitive actions.** Process camera frames locally, show when capture is
   active, and keep recording off by default. For the VM, raw frames stay on the Mac and
   only landmarks cross the authenticated local link. Deleting files, sending messages, and
   purchases require a separate, explicit confirmation through conventional input.
9. **Personalization and accessibility.** Support dominant-hand choice, calibrated
   sensitivity, low-mobility settings, and per-gesture disable controls first. Add remapping,
   app-specific actions, and optional local recognition profiles after the system gestures
   are stable.
10. **Developer ecosystem.** Publish a Gesture SDK after the core desktop passes its gates.
    Apps declare supported actions and receive focused-app gesture events through the same
    permission and conflict rules as built-in apps.

### Proposed release targets

| Metric | Target | How to measure |
| --- | --- | --- |
| Recognition accuracy | At least 98% for each core gesture under the defined conditions | Count a deliberate attempt only when it produces exactly the intended action once. Report successes, misses, wrong actions, and duplicates. |
| Accidental activation | Under 1% of labeled non-command movements | Label rest, typing, reaching, and other ordinary movements. Separately keep the zero-action requirement for the 10-minute desktop-use run. |
| Gesture processing | Under 20 ms at the 95th percentile | Measure from receipt of the relevant landmark frame to action dispatch. |
| End-to-end feedback | Under 50 ms at the 95th percentile | Measure from the qualifying movement or release to the first visible response. Report Smart Search window-open time separately. |
| Hand tracking | Sustained 60 FPS preferred | Report frame rate and dropped frames during active use on each supported setup. |

These figures are release targets. The 19-of-20 accuracy pass is an earlier development
checkpoint. Keep both as separate entries in the later checklist. Treat end-to-end feedback
under 20 ms as a stretch target. Report it separately for each supported camera and display
setup, with capture, processing, and visible feedback measured separately.

### Desktop usability acceptance

Use ordinary tasks on the XFCE desktop for this review: open an app through Smart Search,
select a small target, scroll a document, switch windows, and recover from an interrupted
gesture. A gesture is ready for the default set when people can discover it, repeat it
comfortably, and recover on their own.

| Check | What to look for |
| --- | --- |
| First use | Ask someone new to attempt a task, then show one short hint if needed. Record what they guessed and whether they can repeat it without the hint. Teach pointing and clicking first, then reveal scroll and window controls where they apply. |
| Comfort | Repeat frequent actions with the forearm supported. Ask where effort or discomfort builds up. Simplify motions that need a raised arm, a long hold, or repeated retries. |
| Target acquisition | Try small and large controls at near and far pointer positions. Compare time, misses, and wrong-target clicks with snapping on and off. Keep adjacent targets independently reachable and make the selected target visible before the pinch. |
| Everyday sensing | Vary light direction, camera angle and distance, background movement, and partial hand occlusion. Include left and right hands, different hand sizes and skin tones, and a second hand in frame. When tracking becomes ambiguous, cancel safely, explain the state, and let the user continue through another input. |
| Feedback and recovery | With sound off, check whether people can see what engaged, what applied, and why a gesture was canceled. Try the same gestures in native apps and Veynor apps. Check that a mouse, key, or touch input can take over during a preview and that undo or the relevant recovery control is easy to find. |

Use the same system gesture meanings across apps. Add a contextual binding only for a frequent
specialized task, and show it where that task happens. Keep one local tracking pipeline feeding
the desktop action layer. Optional audio or hardware feedback can reinforce the visual cue.

Use ISO 9241-960 as a reference when reviewing gesture mappings and feedback.
[ISO guidance on gesture interaction](https://www.iso.org/standard/62535.html).

### Development priorities

Use these percentages to allocate engineering effort. Finish the gesture engine, desktop
navigation, window management, and everyday usability before expanding into more apps, an
SDK, or dedicated hardware.

| Priority | Weight |
| --- | ---: |
| Recognition accuracy | 25% |
| Responsiveness | 20% |
| Intent detection and reliability | 20% |
| Ergonomics | 15% |
| Gesture-first interface | 10% |
| Customization | 5% |
| Developer ecosystem | 5% |

## Architecture (all phases)

- **One gesture engine for the whole desktop.** The launcher (`linux/desktop/workspace/veynor-workspace`)
  gets a hidden "gesture" WebView with the same origin and sandbox. It's the only place the camera
  runs. It sends intents (`gesture:search`, `gesture:switch-next`, ...) to the host, and the host
  acts on them: it opens Smart Search, switches windows (wmctrl), or draws panels. Gesture logic
  stays in `.vey`, and the host only carries out a small allow-listed set of intents.
- **Tray icon** (Ayatana AppIndicator if installed, otherwise GtkStatusIcon). Its states are Off,
  Ready, Paused and Registered, and its menu has Pause/Resume, Open Gesture Control and Turn off.
- **HUD.** A small click-through, always-on-top GTK overlay near the bottom edge shows short
  states: "Ready", "Pinch ✓", "Paused: show an open hand", "Tracking lost".
- **Gesture Control** (the Gesture Lab app) holds the settings, a first-run tutorial and the test
  harness: an accident test, an intent test and a delay timer.
- **Per-window gestures are retired on Linux.** Tool windows never open the camera themselves.

## Phase 1: pinch → Smart Search (ship first)

Build:
- A recognition state machine in `src/kernel/gestureIntent.vey` (new, pure, tested):
  `off → waiting-neutral → ready → pinching → registered → cooldown → ready`. Any loss of
  tracking sends it back to `waiting-neutral`.
- Pinch detection uses hysteresis (closing and opening thresholds differ), with thumb–index
  distance normalized by palm width. It needs a minimum hold (about 80 ms) and a maximum hold
  (about 600 ms; longer counts as "holding" and does nothing). It also needs a steady hand: high
  wrist speed means typing or waving, so it's rejected.
- Pinch → `gesture:search` → the host opens Smart Search (the same window as the dock V).
- Tray icon, HUD, keyboard pause shortcut, and camera off on pause, lock or quit.
- Gesture Control: an on/off switch, a "Pinch to search" explainer with a live "ready / pinch seen"
  light, and the test harness.

Gate (measured on the real desktop build):
- **0 actions and 0 counted pinches** in a 10-minute rest-plus-typing test.
- **≥ 18 of 20** intentional pinches open Smart Search; median delay **≤ 250 ms** from pinch to
  window.
- Camera released **≤ 1 s** after pause, panel close, screen lock or quit.
- Mouse and keyboard keep working throughout.

### Smart Search first-use gate

Run this on the installed Linux desktop through the same launcher that the dock V uses.
Record the build and camera source. Use the opt-in, single-action Search mode for this gate.

1. **Ordinary use.** Spend 10 minutes typing, resting, and reaching as usual. Keep separate
   counts for detected pinch candidates, recognized Search commands, and Search windows that
   actually opened. Any unexpected open fails the run. Compare the candidate count with the
   zero-idle-count target above.
2. **Twenty deliberate pinches.** Count attempts independently of the recognizer. For each
   attempt, record one visible Search window, a miss, a duplicate, or a wrong action.
   Measure time from the completed pinch to the visible, usable window. Record the median
   and slowest successful result, and record misses separately. A recognition event or a
   launch request alone is insufficient evidence that a window opened.
3. **Camera release.** End the Search-only capture session after a successful gesture opens
   Search or the gesture panel closes. Verify that the capture owner releases the camera
   within 1 second and the indicator follows the actual camera state. Explicitly re-arm
   between deliberate attempts. Check pause and screen lock separately. The continuous
   pointer mode has its own camera lifecycle checks.
4. **Shortcut baseline.** Open the same Search window with Super or the dock V. Include
   arming, positioning, missed attempts, and recovery in the comparison. If the gesture
   is still more work in its intended use, improve the Search flow before promoting
   window drag or scroll.

Use local counters and timestamps for the record. Store aggregate results by default.

## Phase 2: a few global gestures

Add these only after Phase 1 passes, one at a time, each with its own accident test:

| Gesture | Action | Non-gesture route |
|---|---|---|
| Pinch (Phase 1) | Smart Search | Dock V, Super key |
| Open palm, held about 1 s | Pause gestures | Tray, shortcut |
| Pinch + small sideways drag | Switch window. A window strip follows the hand 1:1; let go to pick; drag back to cancel | Alt+Tab |
| Pinch + small drag down | Minimize the window in front, with a live preview shrink; cancel by returning | Window button |

- Direct manipulation: the strip or preview tracks the hand while you move, and nothing commits
  until release.
- Disambiguation: a drag only counts after the pinch is registered and has moved past a distance
  plus speed threshold. Horizontal versus vertical is decided once, by the dominant axis within
  ±20°.
- A first-run nudge teaches each new gesture once, and Gesture Control shows them all.

Gate: the Phase 1 numbers still hold, each new gesture scores ≥ 90% intentional with 0 accidental
in the accident test, and canceling works every time.

## Phase 2b: media gestures (from the "gesture media controller" spec)

The goal: control music and video players and the volume by hand, fully offline, through MPRIS.
This is adapted to the rules above instead of built as a separate Python and OpenCV daemon. One
camera can't serve two recognizers, the gesture logic stays in `.vey`, and the spec's gesture map
clashes with Phase 1–2.

| Spec asked for | Veynor version | Why |
|---|---|---|
| Open palm → play/pause | Open palm **held still for ~1 s, hand raised** → play/pause | A bare open palm is the resting and neutral hand; it would fire constantly |
| Pinch → volume up | Pinch + small **drag up** → volume up, one step per ~8% of hand height, live OSD | Pinch alone is Smart Search; a drag is direct and reversible |
| Reverse pinch / low closed hand → volume down | Pinch + small **drag down** → volume down | Matches the drag-up gesture; a fist is too easy to make by accident |
| Index swipe right/left → next/previous | **Index-only point + fast sideways swipe** (speed + distance, ±20°) → next/previous track | Kept; the velocity threshold stops slow drifts from counting |
| Only when hand is raised (configurable) | Media gestures need the hand **above a set height** (default: upper 60% of the frame); Phase 1 pinch keeps working low | Kept from the spec: stops triggers while typing |
| Cooldown 0.8–1.0 s | 0.9 s per media action; volume drag repeats only while moving | Kept |
| Logging, preview window | Gesture Control shows each recognized gesture with a timestamp, and has an optional landmark preview, off by default | Kept, inside Gesture Control |
| systemd user service | The gesture bar starts with the session only if you turned "Start with desktop" on (an XDG autostart entry, off by default) | Off by default; same camera-on rules |

How it works:
- The same engine (`gestureIntent.vey`) gains media states. The host carries out a fixed set of
  intents: `media:play-pause`, `media:next`, `media:previous`, `volume:up`, `volume:down`. Media
  intents use `playerctl` and volume uses `pactl` (falling back to `wpctl`). Each call runs with
  fixed arguments and never through a shell.
- Missing camera, no hand, and `playerctl`/`pactl` errors each show a plain message on the bar and
  in Gesture Control, never a crash.
- The install script checks for `playerctl` and `pulseaudio-utils` (or `wireplumber`) and lists the
  `apt` command; it never installs on its own.

### Volume feedback reference

The [volume gesture demo](https://github.com/Diwas524/Volume-Control-using-gesture) shows a
live bar alongside hand movement. Give Veynor a small click-through volume bar that shows
the actual Linux output level and mute state.

- Keep the high-hand, two-finger pinch and vertical drag. Start from the current output
  level. Lock the gesture to the media zone, and use calibrated wrist travel to produce
  deliberate steps in either direction. Pause between steps when the hand is still.
- Show the current level as soon as the gesture starts. Update the bar from the audio
  backend after each accepted step and cap gesture changes at 100%. If the audio output
  changes or disappears mid-drag, finish the gesture and require a fresh pinch.
- On release, pause, or tracking loss, stop adjusting and keep the last confirmed level.
  The desktop volume controls and mute key stay available.
- Use the local audio backend and the existing hand-tracking feed. The demo is an
  interaction reference for Veynor's own implementation.

Gate: each media gesture scores ≥ 90% intentional, with 0 accidental in a 10-minute rest-plus-typing
test. Phase 1 pinch-to-search stays at its own gate.

## Phase 3: holo panels (the video idea)

- An optional "Holo desk" mode, off unless you turn it on in Gesture Control.
- A transparent, click-through overlay window shows floating Veynor panels (clock, now playing,
  quick note, system), optionally over a mirrored camera view.
- Pinch-grab a panel to move it 1:1. An open palm opens a radial menu of panels. Letting go drops
  the panel where it is.
- Panels are read-only or launch-only: anything that changes data opens the real app window.
- A fatigue guard: after about 2 minutes with arms raised, it suggests resting, and it auto-hides
  when no hand has been seen for 30 s.

Gate: no effect on Phase 1–2 accident numbers, panels never steal clicks outside their own area,
and the camera turns off when the mode is turned off.

## Track B: Veynor Hand (full Quest-style control, Python) — `linux/handtrack/`

You asked for full bare-hand desktop control: cursor, click, drag, scroll, launcher, two-hand zoom,
workspace swipe, fist pause and Direct Touch. It lives next to the Veynor gesture bar as its own
app, "Hand Tracking" in the Veynor menu.
- Only one of the two can own a local camera at a time. A network stream (the Mac webcam) can feed both.
- The engine pieces are a capture thread, an inference thread, gestures as classes, One Euro
  smoothing, XTest input, a tray, a settings panel and calibration.
- Its unit tests use invented hands and cover these rules:
  - a held pinch never clicks;
  - losing the hand releases a drag;
  - a fist doesn't count as a pinch;
  - two-hand zoom never clicks;
  - a slow thumb drift doesn't count as a swipe.
- For the VM, `mac/stream-webcam.sh` streams the FaceTime camera to 192.168.64.1:8090 (private VM network).

Taken from the `hand-gesture-control-main` zip (a Mac scroll demo):
- A camera rotation setting (`rotation`) for sideways-mounted cameras. Added.
- The glowing skeleton drawing and overlay hotkeys (Q, F, H). Added to the overlay.
- A floating, draggable, always-on-top mini skeleton window. Planned for the gesture bar and Veynor Hand.
- "Zone scroll" (hand above or below a dead zone scrolls, flick = fast scroll) appears in its README
  but is **not implemented in its code**. Planned as an optional mode, off by default, since it
  conflicts with the cursor.
- Tracker settings (lite model, detection 0.75, tracking 0.65). Exposed as `detect_confidence` and
  `track_confidence`.

Gates: under 100 ms from camera frame to action, shown live on the overlay; 0 clicks in a
10-minute rest-plus-typing test; ≥ 18 of 20 deliberate clicks land.

## Order of work

1. Phase 1 engine (`gestureIntent.vey`) and tests, using recorded landmark clips, including rest,
   typing and lost-tracking clips.
2. Host gesture WebView, intents, tray icon, HUD and pause shortcut.
3. Gesture Control UI and test harness.
4. Run the Smart Search gate in UTM with a working camera path. Tune until it passes.
5. Phase 2, one gesture at a time, then measure.
5a. Improve pointer and gesture accuracy before adding media poses.
5b. Phase 2b media gestures (playerctl/pactl intents), one at a time, then measure.
6. Phase 3, then measure.

## Accuracy pass before media gestures

Build:

- Add a short calibration in Gesture Control for the chosen hand, relaxed pinch travel,
  and wrist height with the elbow down. Use it to tune pinch and movement thresholds and
  keep a buffer between the window and media zones. Save the calibration locally.
- Keep the pointer on its intended target as the fingers close. Use wrist or knuckle motion
  to tell an intentional drag from fingertip movement during a click. Tune the existing
  filter and dead zone with small targets and slow movement in mind.
- Require consistent hand tracking and a clear pose before committing. Cancel on occlusion,
  hand swaps, or an ambiguous direction, and show how to get ready again. Keep the release
  position tied to the visible preview.
- Record local counts for misses, wrong actions, duplicate actions, cancellations, and
  rejections by reason. Use on-device processing and keep only aggregate counts by default.

Targets for the later desktop checklist:

- Land at least 19 of 20 deliberate attempts for each core action: pointer click, Smart Search,
  window switch, and minimize. Include small click targets and runs with each supported hand.
- Record zero wrong or duplicate actions during those attempts, and zero actions during
  10 minutes of resting, typing, reaching, and ordinary mouse use.
- Cancel every deliberate return-to-start and tracking-loss trial without switching or minimizing.
- Record median and 95th-percentile camera-to-feedback latency alongside accuracy. Check the
  existing Smart Search window-open target separately.

### Virtual mouse reference

The [gesture-controlled virtual mouse demo](https://github.com/Viral-Doshi/Gesture-Controlled-Virtual-Mouse)
shows why fine pointer control, neutral recovery, and horizontal as well as vertical scrolling
matter. Veynor implements those interactions in its own Rust and Vey code.

- Use the existing speed-adaptive pointer filter. Hold a pinch still to enter scrolling, then
  lock to the first clear axis until release. Returning the hand toward the start reverses the
  scroll on that axis. Reopen the hand after tracking drops or switches hands.
- Use two regular pinches for a desktop double-click and Linux keyboard modifiers for
  multi-select. Keep the context menu reachable with Shift+F10 in apps that support it.
  Consider a dedicated context-menu binding with the later remapping controls.
- Keep volume in the opt-in media phase. Offer brightness only on Linux hardware that exposes
  a controllable display to Veynor.

## Interaction model

How a gesture is allowed to feel on this desktop. The phases above still ship in that order.
This section is the rule when two owners, or two meanings for one pose, would both claim to be right.

The camera stays off until you turn gestures on. Joints move. Pictures are never saved. Every
gesture below still has a key or a menu. A gesture never confirms a purchase, a send, or a delete.

### Pipeline

One path. On the Mac-to-VM desk the Mac is the only capture source.

1. **Input.** The Mac webcam tracks one bare hand. The second hand stays off unless you turn it on.
   The tracker emits joints only.
2. **Transport.** Joints cross signed UDP to the Debian XFCE VM. Drop a packet that fails the
   signature check the stream already uses. Drop a packet older than the last joint you accepted.
   A late packet must not finish a pinch the newer frames already left.
3. **Filter.** `vhand` smooths those joints with the One Euro filter it already runs. Linux time
   here is about 0.02 ms. This path has no Kalman filter and no particle filter.
4. **Recognize.** One classifier per frame. Gesture mode: the filtered joints feed
   `src/kernel/gestureIntent.vey`. Pointer mode: `vhand` classifies the cursor, the click, and the
   fist hold. The wire from `vhand` to the Vey host is later work; this plan adds no code for it.
   The rule is one stream and one classifier.
5. **Disambiguate.** Decide in this order, before anything runs: camera owner, then zone (low desk
   vs upper 60% of the frame), then axis (locked once, ±20°), then the state machine. A system pose
   beats an app pose. Pause beats both.
6. **Dispatch.** Gesture mode sends an allow-listed intent from the Vey host (`gesture:search`, and
   later the window and media intents). The host opens Smart Search or calls `wmctrl`, `playerctl`,
   or `pactl` with fixed arguments. Pointer mode: `vhand` drives X11, and it does so only in that
   mode. `src/shell/GestureHud.vey` and the tray show the beat. `src/apps/DesktopGestures.vey` is
   where you enable gestures, learn them, and remap inside the allow-list.

### The pose clash, resolved

These bindings want the open palm or the pinch:

- Phase 1: a short pinch opens Smart Search (`gestureIntent.vey`).
- The hand daemon: a palm held 1 s opens Smart Search.
- Phase 2's table: an open palm held about 1 s pauses gestures.
- Phase 2b: a raised open palm, held about 1 s, is play/pause.
- The rules: an open, relaxed hand is the neutral pose you must show before the next gesture counts.

A resting palm cannot search, pause, and play. **An open palm at rest means nothing.** It re-arms
the recognizer.

- **Smart Search uses a short pinch in the gesture bar.** The Veynor Hand pointer path uses
  a short two-finger pinch so the index pinch can click. A resting palm re-arms tracking.
- **Hold a fist for 1.2 s to pause.** `vhand` already times that hold. The tray and keyboard
  shortcut also pause, and either can resume after capture stops. The palm-pause row above
  records the earlier proposal.
- **Play/pause stays the raised, still palm (~1 s, upper 60% of the frame), and only in Phase 2b.**
  Height and stillness are what separate it from the neutral palm. Low in the frame, that hold is rest.

You are in one mode, picked in Gesture Control:

- **Gesture mode** (the gesture bar). The short pinch searches. The mouse keeps the pointer.
  `vhand` filters and can forward joints. It does not also click on that frame.
- **Pointer mode** (Veynor Hand). The hand moves the pointer. A pinch is a click. A held pinch does
  not click. A short two-finger pinch opens Smart Search, alongside dock V and Super.
  A relaxed open palm is the neutral position.

Only one of the gesture bar and `vhand` may open a local camera. While the Mac tracker is sending,
`vhand` reads the joint stream and does not open a second camera. The gesture bar does not open the
guest camera on the same frames. If you unplug the Mac and use a camera inside the guest, pick one
owner. The other stays off.

### Direct manipulation

A gesture should feel like moving the thing.

- **Stick to the hand.** The window strip and the minimize preview follow 1:1. Volume steps while
  you drag. Release commits. Drag the hand back and the preview returns.
- **Stop when the hand stops.** The strip has friction. It does not coast. A touchpad can fling
  because your finger is still on the pad to catch it. In the air, coasting means the UI moves
  after you have stopped.
- **A pinch hides fingertips.** Measure thumb-to-index distance divided by palm width, with
  hysteresis, so a half-seen pinch does not flicker. If the joints drop out, cancel. The tracker
  does not invent a hand it cannot see.
- **One beat, then stop.** Search, fist pause, track skip, and raised-palm play/pause fire once and
  go to cooldown. Holding them does not repeat them.

### Discoverability

No manual.

- Phase 1 teaches the pinch only. Each later gesture gets one first-run nudge, then it lives in
  Gesture Control.
- While a pinch is held and not yet committed, the HUD ghosts the next move: a faint sideways
  arrow ("slide to switch"), or a down arrow when the hand is low. The ghost is a hint. It is not
  an action.
- `DesktopGestures.vey` is the library: the live set, a ready / seen light, one line on what the
  pose is like, and the key that does the same thing.
- Home, notifications, and control center wait as slices of the Phase 3 radial. That mode stays
  off until you turn it on. They do not show up as new global signs.

### Gesture zones and app conflicts

Keep the six system gesture bindings and use the same action names and outcomes in apps.
Expose each action through a visible control. Show a handle or a direction hint where a
gesture starts, and use a live preview to show where it will end.

| Input or surface | Who owns the gesture | Example |
| --- | --- | --- |
| Touch starts in a reserved system edge zone | The OS may claim a supported edge gesture once it matches the expected direction. | Show an edge peek before a Back or switcher action. Sliding back dismisses the preview. |
| Touch starts in app content | The focused app keeps the gesture, even if the finger later crosses an edge. | A document carousel can scroll sideways near the edge without changing workspaces. |
| Camera gesture | An intentional pose, calibrated camera zone, and clear direction determine the action. | A low two-finger drag slides the window strip sideways or previews minimizing down toward the dock. A pointer near the screen border keeps its normal behavior. |
| App-specific camera gesture | The focused app can use a remappable action on a pose the system has left available. | Show the matching control in the app and provide a key or button for the same action. |

Keep hit areas generous. Let a slightly diagonal motion settle onto a clear axis before
locking. Cancel if it stays ambiguous. Once a direction is locked, the preview follows the
hand and keeps that axis until release. Keep neutral thumbs and palms idle.

Include three conflict cases in the later desktop review: scrolling beside a system edge,
reversing a partially completed system drag, and resting the hand while the pointer is near
a screen border. Check that the visible button can complete the same action in each case.

### Feedback

You can see every beat. Sound is optional and local. This desktop has no haptic hardware. Haptics
are out of scope here. The HUD, the tray, and the preview under your hand are the feedback.

| Beat | What you see | Sound |
|---|---|---|
| Ready | Tray Ready. HUD "Ready". | Silent |
| In progress | The strip, the shrink preview, or the volume OSD follows the hand. The HUD names the move. | Silent |
| Recognized | HUD "Pinch ✓" or the gesture's name. Tray flashes Registered. | A short local tick, only if you turned sound on |
| Rejected | A plain reason: "Paused: show an open hand", "Tracking lost", "Hand too fast". | Silent |
| Paused | Tray Paused. Camera off. | Silent |

The tick, if you enable it, comes from the machine you are sitting at. Mute still leaves the
gesture working. The sub-50 ms goal is for this in-progress mark, not for a window opening. Where
the webcam misses that goal is under Performance.

### Forgiveness

Prefer a move you can drop.

- A pinch shorter than ~80 ms, longer than ~600 ms, or with a fast wrist does not open search.
  Holding is not a second search.
- Switch and minimize commit when you let go. Bring the hand back and the preview snaps home.
- Losing the hand releases a drag. The next gesture waits until a neutral hand is held again.
- Volume changes only while the hand moves.
- Undo is the desktop you already have. Esc closes search. Alt+Tab returns. The dock restores a
  minimized window. A reverse drag puts the volume back. Resume from the tray or keyboard
  after the camera stops.

### Context

One person, seated, one screen. The camera frame has no bezel, so a gesture cannot "start on the
edge" the way a phone swipe can.

- **Low in the frame.** Elbow down. Pinch searches. A sideways pinch-drag switches windows. A
  downward pinch-drag minimizes. These do not change volume.
- **Upper 60%.** Media, and only after Phase 2b is on. Next/previous, volume, raised-palm
  play/pause. A high hand does not minimize.
- **On the boundary between low and high.** Reject the vertical drag. The HUD says "move lower"
  or "move higher". Guessing here is how minimize and volume trade jobs.
- **No front window.** A minimize drag is rejected, with that reason on the HUD.
- **No player.** The bar says so in plain text. Media does not fall through into window management.
- **Typing, or a fast wrist.** Reject, then wait for neutral.
- **Holo off.** No radial and no floating panels. **Zone scroll off.** The hand does not scroll
  because it sits high or low. That mode fights the cursor, so it stays opt-in.

### Motor load

One hand is the default. With the second hand off, zoom never runs by accident.

Everyday poses keep the elbow down and the hand low in the frame. A small thumb–index pinch is the
fine motion. Media and holo are the poses that lift the arm, and both stay off until you ask.

The Phase 3 fatigue guard already covers a raised arm: after about 2 minutes it tells you to rest.
Use that same guard if the hand stays in the upper zone that long, including before holo panels
exist. No hand for 30 s hides the holo layer. Rest does not turn the camera on.

### Conflicts

Highest priority first:

1. Gestures off, fist pause, tray pause, lock, or quit. The camera is released. Nothing fires.
2. The keyboard and the mouse. They keep working during a gesture. A key does not wait for the hand.
3. The system poses in the catalog. An app cannot take the pinch, the fist hold, or the pinch-drags.
4. The mode. Gesture mode does not click through `vhand`. Pointer mode does not search on pinch.
5. Zone, then axis. Height splits minimize from volume. The first clear axis wins, inside ±20°.
6. An app pose, later, only while that app is in front, and only on a pose the system list leaves free.
7. Anything left over is rejected.

A second hand in frame is ignored while two-hand mode is off. If the tracked hand swaps sides
mid-gesture, cancel and wait for neutral. Two-hand zoom and workspace swipe stay inside pointer
mode, off until you enable a second hand.

Cursor, gesture bar, and holo panels are three layers, and only one of them acts on a frame. Holo
panels stay click-through outside their own area, they do not take the camera from the owner you
picked, and the mode stays off by default.

### Accessibility

Every catalog gesture has a key or a menu for the same job. The camera can stay off for good.

Gesture Control exposes the thresholds that already scale with hand size: pinch distance, minimum
hold, maximum hold, and how fast the wrist may move. A smaller motion can still count. Turning one
gesture off leaves the others. Pause is on the tray and on a key, so stopping the camera does not
require a pinch or a fist.

No extra device is required. If a pose does not fit, turn that pose off and use its key.

### Performance

Measured today: Mac capture-to-send about 13–25 ms, Linux processing about 0.02 ms, about 14–26 fps.
The target is at least 25 fps and under 30 ms on the Mac.

Linux is not the wait. The camera is. Frame gap is 1000 ÷ fps. At 14 fps the next frame is about
71 ms away, so glass-to-glass feedback cannot land under 50 ms however fast `vhand` is. At 25 fps
the gap is 40 ms. Add the 13–25 ms capture-to-send, and the HUD mark on that frame can approach
50 ms only after the Mac actually holds the target. Until then, show the measured capture time on
the overlay. Do not stamp it "sub-50 ms" while the camera is still at 14 fps.

Phase 1's search gate stays the honest window-open number: median ≤ 250 ms from pinch to Smart
Search. The sub-50 ms goal is only the in-progress mark (HUD or strip) once a frame has arrived.
One Euro is what keeps rest from looking like a pinch. The lag it adds is the point. Do not stack
a second smoother on it.

The other half of the budget is accidental rejection. The 10-minute rest-plus-typing test still
demands 0 actions. The layers are camera off until opt-in, neutral re-arm, hysteresis, the hold
window, wrist speed, distance plus speed, zone, axis lock, and cooldown.

### Extensibility

The OS owns at most 6 global gestures. Apps do not redefine them.

An app may later ask for a local gesture. The contract, with no new code in this task:

- The app declares it in `.vey`: a name, a pose from the fixed list the OS is not using, and an
  intent string. It counts only while that app's window is in front.
- `.vey` decides that the pose happened. Window, audio, and X11 work stay in Python or Rust, behind
  the allow-list. An intent off that list is dropped.
- A local pose cannot be the pinch, the fist hold, a pinch-drag, the index swipe, or the raised
  palm. Those stay system.
- Remapping is in Gesture Control. You may point a system gesture at another allow-listed action,
  or at "do nothing." You may not point it at a shell command. Two actions on one pose are rejected.
  A gesture still cannot purchase, send, or delete.
- Pause, the key equivalent, and camera-off still win after any remap.

### Recognition engine

This is one person's desktop. One primary hand. The tracker does not identify who is in the room,
and it does not keep a library of hands. A second person in frame is not a second user. Extra hands
are ignored in one-hand mode. If the primary hand is lost, go to `waiting-neutral`.

**Continuous** (follow the hand until release; cancel by reversing or by losing the hand): window
switch, minimize, volume drag.

**Discrete** (one shot, then cooldown): short pinch → search, fist 1.2 s → pause/resume, index
swipe → next/previous, raised still palm → play/pause.

**Palm rejection.** A low or moving open palm is rest. It re-arms the machine. It does not search,
pause, or click. The only palm command is the Phase 2b raised, still, one-second hold, and that
command stays off until that phase ships.

**Accidental activation.** The camera sees the hand while you talk, type, and reach for a glass.
The usual output is "do nothing." The camera starts off. A gesture cannot confirm a purchase, a
send, or a delete.

**Cancel.** Release before the commit, drag back, or lose tracking. Losing the hand returns to
`waiting-neutral`. A rejected attempt that still has a visible hand goes through cooldown, then ready.

**States.** `off → waiting-neutral → ready → engaged → registered → cooldown → waiting-neutral`.
Tracking loss goes to `waiting-neutral`. When the camera has been released, resume with a
conventional control and show a relaxed open hand to re-arm.

### Core desktop bindings

Teach these seven interactions in Gesture Control. They share four poses: point, one-finger
pinch, two-finger pinch, and fist. The relaxed open hand is the neutral position.

| Interaction | Hand input | Desktop fallback |
| --- | --- | --- |
| Aim | Point with the index finger. | Mouse or trackpad |
| Select | Briefly pinch index finger to thumb, then release. | Click or Enter |
| Drag | Pinch with the index finger and move. | Hold the mouse button and drag |
| Scroll | Hold an index pinch still, then move. The first clear direction locks the scroll axis until release. | Wheel or trackpad |
| Open Smart Search | Briefly pinch index and middle fingers to thumb, then release. | Dock V or Super |
| Manage a window | With the wrist low, use the same two-finger pinch. Slide sideways to preview a switch, or down to preview minimize. Release to apply. | Alt+Tab or Minimize |
| Pause | Hold a fist for 1.2 seconds. | Tray or the pause shortcut |

Back, app menus, and other contextual actions can be selected on screen. A focused app can
later offer a remappable gesture for them, subject to the system pose rules. Destructive
actions require a separate conventional confirmation.

### Five-task desk-height prototype

Use the existing local MediaPipe capture and native Linux input path. Put the teaching cues
and settings in Gesture Control. Start with five everyday tasks and preserve the desktop's
normal mouse, keyboard, and trackpad routes.

| Task | First prototype |
| --- | --- |
| Point and hover | Calibrate to a relaxed hand near the keyboard. Highlight an eligible target before a pinch. Include desk and lap positions when the hand is visible to the camera. |
| Pinch-click | Keep the target steady as the fingers close. Apply the click on release. |
| Pinch-drag | Grab a Linux window by its title bar. Try an ordinary window move first, then try dragging between monitors where Linux exposes multiple displays. |
| Scroll | Start with the existing hold-then-scroll gesture and its horizontal or vertical lock. Compare a two-finger alternative only in an explicit mode that keeps it distinct from Smart Search and window switching. |
| Switch workspaces | Exercise the virtual desktop action with the current workspace binding. Pilot a small three-finger swipe as an opt-in alternative and check for clashes with scrolling, the app switcher, and media swipes before making it a default. |

- **Typing guard.** Treat physical typing as a temporary handoff. Suspend gesture-driven
  actions, discard pending commands, and re-arm after a short quiet interval and a neutral
  hand. Use activity timing only. Keep keystrokes and typed text out of gesture diagnostics.
  A deliberate Clickey shortcut can pause or arm the already opted-in feature. Keep ordinary
  keyboard and tray controls available.
- **Activation and feedback.** Use the existing pinch to engage. If a separate pose-based
  clutch is needed, try a roughly 150 ms deliberate hold with a progress ring. Keep pointing
  and already-armed clicks responsive. Use a local confirmation sound as an opt-in cue.
- **Pointer stability.** Tune the existing adaptive filter for steady hover and quick travel.
  Evaluate prediction separately with sudden stops and reversals. Use confirmed positions
  for clicks and window actions. Keep the under-20 ms processing and under-50 ms visible
  feedback targets separate.
- **Expand after the core works comfortably.** Two-hand window scaling, cross-monitor tab
  moves, and radial or assistant shortcuts are follow-on experiments.

### Intent, feedback, and recovery

| State | What happens |
| --- | --- |
| Off or paused | Clear the preview and release any held pointer button. Stop capture. The tray or keyboard can resume tracking. A fist can only be recognized while camera capture is active and visibly indicated. |
| Waiting for neutral | After enabling, losing tracking, or changing hands, wait for a relaxed open hand before accepting a new pinch. Show **Show an open hand** or **Tracking lost**. |
| Ready | Pointing moves the cursor and highlights the eligible target. A clear pinch engages the action. Neutral movement and a dwell can preview a target without committing it. |
| Engaged | Lock the gesture to its original target, zone, and axis as applicable. Show **Engaged**, followed by the window strip, minimize outline, or other relevant preview. |
| Release or cancel | Commit a click, search, or window action once on deliberate release. Returning to the start cancels a window preview. Tracking loss or input takeover drops pending actions and releases any held mouse button. |
| Cooldown | Show brief confirmation, then wait for neutral before the next discrete command. |

Use large hit areas and snap only near the eligible target. Show the snap before the pinch
and let the cursor leave it easily. Keep the existing pointer ring as everyday feedback and
offer the hand skeleton in Gesture Control for troubleshooting.

Keep recovery visible in the relevant UI. Esc dismisses Smart Search, Alt+Tab returns to the
previous window, the dock restores minimized windows, and Ctrl+Z uses the current app's undo
where available. Mouse, keyboard, and touch are immediate fallbacks. Voice and physical
accessibility buttons can use the same action layer where available.

Keep the under-50 ms release target. Flag feedback at or above 100 ms as late during desktop
validation. Record the timing of the first visible engagement cue so the user sees a response
while a deliberate hold or drag is still in progress.

### Interaction polish after the core desktop gate

- **Motion and momentum.** Keep window movement and the volume preview tied to the hand.
  Use the release speed and direction to animate a confirmed window snap or a canceled
  preview back to its starting position. Trial opt-in momentum for content scrolling after
  a deliberate flick. Keep it on the locked axis, bound its travel, and stop it on fresh
  input, tracking loss, or a change of target or focus. A projected endpoint can inform a
  preview. The confirmed position still determines what happens on release.
- **Indirect targeting.** Let the user aim with the mouse or a pointing finger, then confirm
  with a small one-handed pinch from a supported position. Freeze the eligible target during
  confirmation. Offer optional local gaze targeting later on supported hardware. Direct reach
  belongs in an explicit mode for spatial objects.
- **Personalization.** Start with per-user sensitivity, dead zones, and one-hand settings.
  Pilot an opt-in custom gesture learned from a few examples for a frequently used,
  allow-listed action. Check it against system poses and ordinary motion before enabling it.
  Keep learning local. Bound any adaptation, preserve the release safety gates, and offer a
  preview, reset, and a way to freeze the learned settings.
- **Context and recovery.** Use a clear hold-progress cue for an easily triggered,
  reversible shortcut, and trial a 0.5–0.7 s hold where the cost is justified. On uncertainty
  cancel or ask before dispatch. Keep an undo control for the last eligible Veynor window
  action and use the focused app's Undo for app edits. Give app shortcuts their meaning
  only while the relevant app is focused. Show media gestures when an eligible player is
  present and the user has enabled media gestures. Require conventional confirmation for
  destructive actions.
- **Feedback and Linux integration.** Keep the preview aligned to actual motion. Confirm
  with a brief highlight and optional local sound, and offer the next hint when it is useful.
  Tune the existing One Euro filter and native XFCE/X11 path. Evaluate Wayland integration
  separately with the compositor's supported interfaces. Keep the camera indicator visible
  and the existing end-to-end latency target.

For the later checklist, run the same desktop tasks over a week of normal use. Track task
time, accidental actions, corrections and undo, fatigue or effort, and how often the user
chooses gestures again. Include longer seated sessions and switching between gestures and
ordinary input. Keep the feedback with the build and setup used for the trial.

### Relative pointing and window tiling trials

- **Relative pointer mode.** Add an opt-in mode that moves the pointer by hand displacement
  from its current desktop position. Use lower gain for slow movements and higher gain for
  a quick, deliberate move across a large display. Keep gain adjustable. Allow the user to
  relax and reposition the hand without moving the cursor. Re-acquire from the current
  cursor position after a handoff or tracking loss so the cursor stays put until new motion.
- **Window tiling.** After ordinary title-bar dragging is reliable, preview a tile when a
  grabbed window reaches a visible desktop edge. Use the real window manager to tile on
  release. Moving away clears the preview. Keep the native keyboard or menu equivalent and
  let the user return to the previous size and position.
- **Workspace and overview.** Pilot one workspace-swipe binding at a time and compare it to
  the existing desktop shortcut. Treat spread-to-overview and app-specific 3D or video
  gestures as later, opt-in bindings. Keep the two-finger pinch reserved for Smart Search
  and the existing window actions.

### Catalog

**Exists** means it is in the build now. **Planned** means a phase above already names it.
**Later** means this model proposes it, off by default, outside the current gates.

The six always-on globals, once the planned phases are in:

1. Short pinch → Smart Search.
2. Fist hold 1.2 s → pause.
3. Pinch + sideways drag → switch window.
4. Pinch + downward drag, hand low → minimize.
5. Index swipe, hand high → next / previous (one axis, two directions).
6. Raised still palm, hand high → play / pause.

Volume is the high-hand vertical pinch-drag. It shares a pose with minimize and the zone splits
them, so it does not take a seventh always-on slot. It listens only in the upper 60%.

| Gesture | Metaphor | Why this one | Key or menu | Status |
|---|---|---|---|---|
| Short pinch | Press a small button in the air | Easy while seated. The hold window separates it from a wave | Dock V, Super | **Exists.** Phase 1 search in `gestureIntent.vey` |
| Palm held 1 s | (retired in this model) | It copied search and fought the neutral palm | Dock V, Super | **Exists** in the hand daemon. **Off** in this model |
| Fist held 1.2 s | Close the hand to set the camera down | A fist is distinct from rest, and `vhand` already times it | Tray or keyboard to pause or resume | **Exists** in the hand daemon. This model uses it as system pause |
| Pinch + sideways drag | Slide a stack of windows | The strip moves 1:1, and sliding back cancels | Alt+Tab | **Planned,** Phase 2 |
| Pinch + drag down, hand low | Set the front window down on the dock | The preview shrinks with the hand | Minimize button | **Planned,** Phase 2 |
| Pinch + drag up or down, hand high | Turn a volume knob | One step per ~8% of hand height, live OSD, stops with the hand | Volume menu, or the keyboard's media keys | **Planned,** Phase 2b |
| Index point + sideways swipe, hand high | Flip a card | Speed plus distance, so a slow drift does not skip | Next / previous in the player | **Planned,** Phase 2b |
| Raised open palm, still ~1 s, hand high | Hold a hand up for the player | Height plus stillness keep it off the resting palm | Play/pause in the player | **Planned,** Phase 2b |
| Pinch-grab a panel; open palm opens a radial | Pick up a card; fan the cards | One radial holds the extra tools, so they stay out of the six | Open the app from the dock | **Planned,** Phase 3, off until holo mode is on |
| Zone scroll | Park the hand above or below a dead zone | It fights the cursor. The demo README describes it; the code does not have it | Scrollbar, trackpad, arrow keys | **Planned,** optional, off by default |
| Home | Come back to the desk | A global home pose would spend a slot on a rare jump | Super, the dock | **Later,** off. If it ships, it is a holo radial slice |
| Back | A leftward flick | A phone starts that swipe on a bezel. This camera has no bezel, and left is already switch or previous track | Alt+Left, the app's Back control | **Later,** off. Not global. A focused app may ask for a local pose that leaves the system horizontal axis alone |
| Notifications | Pull down a shade | Down is already minimize (low) or volume (high) | The panel | **Later,** off, holo radial slice only |
| Control center | The other shade | Same clash with the vertical drag | The panel / settings | **Later,** off, holo radial slice only |
| Maximize | Lift the front window | The pair of minimize: low-hand pinch-drag up | Maximize button | **Later,** off, and only after minimize's accident test is green |
| Close | Throw a window away | Too easy to hit, and a gesture does not discard work | Close button | Not in the vocabulary |
| Two-hand zoom, workspace swipe | Two hands, or a wide swipe | The second hand is off by default | The app's zoom, workspace keys | Pointer mode only, off until two hands are enabled |

### Trade-offs

These are the failures the rules above are aimed at.

**iOS edge swipes.** The system gesture starts on the bezel, so it wins over content scrolling the
same way, and you see a peek before it commits. This desk has no bezel. The peek is the window
strip and the minimize preview. Priority is the camera zone (low vs high), not a screen edge. That
is why a global back flick is Later and off.

**Android gesture nav.** A horizontal back swipe fights apps that scroll sideways. Android answers
with a delay and a sliver of preview. This desktop does not add a system back swipe. The horizontal
move shows the strip for the whole drag and commits on release.

**Windows Precision Touchpad.** Finger count splits move, scroll, and switch. One bare hand has no
finger count, so pose, zone, and axis do that split. Those touchpads also fling. The strip here
stays 1:1 with the hand. The only flick already in the plan is zone scroll, and it stays off,
because a flick in the air becomes a scroll while you meant to point.

**Marking menus.** One pose can reveal many actions. That is how home, notifications, and control
center stay out of the six globals: they are slices of the Phase 3 radial, off until holo mode is
on. The cost is a raised arm, so the 2-minute fatigue guard covers that mode.

**Mid-air, Leap-style.** A touchscreen is quiet until a finger meets the glass. A camera is looking
the whole time the hand is up, including while you talk. Mid-air systems get stray clicks from
ordinary motion. This model is stricter on purpose: the camera starts off, pictures are never
saved, a neutral hand re-arms the machine, the 10-minute test demands 0 accidental actions, and the
common result is that nothing happens.

Other cases the model refuses to guess through:

- Jitter that looks like a pinch: One Euro, hysteresis, and the hold window.
- Typing that looks like a gesture: wrist speed, then neutral.
- Two people in frame: ignore the extra hand. If the primary hand is lost, `waiting-neutral`.
- A stale UDP burst: drop older timestamps so a gesture cannot replay.
- Both programs opening a camera: Gesture Control keeps a single owner.
- Minimize and volume on the same vertical drag: the height zone splits them. On the boundary, reject.
- A sub-50 ms badge while the camera is at 14 fps: show the measured number instead.

## Build status (2026-12-13)

The order of work to finish Gesture Control is in [GESTURE_FINISH_PLAN.md](GESTURE_FINISH_PLAN.md).

Everything below is **built and unit-tested, not yet hand-tested**. Every gate above still needs
real-use measurement.

| Item | Where | Default |
|---|---|---|
| Phase 1 pinch → Smart Search, gesture bar, tray, Super+G, lock pause | `gestureIntent.vey`, `GestureHud.vey`, `veynor-workspace` | off |
| Veynor Hand pointer mode: cursor, click, drag, axis-locked scroll, fist pause | `vhand` (Rust) | starts paused |
| Two-finger pinch: Smart Search, window switch, minimize (live previews) | `vhand` `SearchClick`, `window_gestures.rs` | on in pointer mode |
| Volume and media gestures (high hand) | `volume.rs`, `media.rs` | off |
| Per-hand desk calibration | `desk_calibration.rs` | — |
| Typing/mouse handoff, hand-swap cancel | `vhand` engine (XInput2, timing only) | on |
| Per-gesture switches (pointer and fist pause always on) | `SWITCHABLE`, Gesture Control | all on |
| Relative pointer | `vhand`, Gesture Control | off |
| Auto-pause after 5 min with no hand; rest reminder after 2 min with the arm raised | engine `rest_checks` | on |
| Floating hand view (mini skeleton window) | `veynor-workspace` | off |
| Phase 3 Holo desk (4 launch-only, click-through panels) | `holo.rs`, `holo_view.rs` | off |
| Remapping to an allow-list of actions (never shell commands) | `bindings`, Gesture Control | default |
| Per-app gesture profiles by X11 WM_CLASS; cancel on profile change | `app_profiles`, Gesture Control | none |
| Target snapping to buttons and links (AT-SPI bounds only) | `target_snap.rs`, `atspi_targets.rs` | off |
| Momentum scroll (bounded, stops on any input) | `PinchClick` | off |
| Zone scroll | `ZoneScroll` | off |
| One learned custom pose → allow-listed action (refuses system-like shapes) | `custom.rs` | none recorded |
| Gesture SDK: app gestures on free poses (thumbs-up, peace, rock, L-shape, pinky pinch), focused app only, own intents only; apps use `useAppGestures` | `gestureSdk.vey`, `useAppGestures.vey`, `vhand` `poses.rs`, launcher | no app uses it yet |

Not built:
- Wayland support;
- voice and hardware feedback.
Window tiling comes from XFCE's edge snap when you drag a title bar.
