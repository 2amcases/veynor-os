# Veynor Hand

Control the Linux desktop with bare hands and a webcam: no controllers. Hand tracking runs fully on
this computer (MediaPipe Hand Landmarker, 21 joints per hand, up to 2 hands). Nothing is recorded or sent.

Built for: Debian 13 + XFCE on X11 (Wayland via ydotool), any USB or laptop webcam, or a Mac webcam
streamed into a UTM VM. No GPU is needed.

## Gestures

| Gesture | Does |
|---|---|
| Point with your index finger | Moves the cursor (calibrated, smoothed, freezes when your hand leaves the frame) |
| Pinch thumb + index, release quickly | Left click (the cursor locks while you pinch, so it clicks where you pointed) |
| Pinch and move | Drag (windows, files, selections) |
| Pinch, hold still ~0.5 s, then move | Scroll (move up = page up) |
| Open palm facing the camera, held still 1 s | App launcher (Veynor Smart Search) |
| Pinch with both hands, spread / squeeze | Zoom in / out (Ctrl+plus / Ctrl+minus) |
| Thumb out, other fingers curled, swipe right / left | Next / previous workspace |
| Fist, held ~0.8 s | Pause tracking; fist again to resume |
| Direct Touch mode: push your fingertip toward the screen and back | Click (an air tap) |

Safety: the mouse and keyboard always keep working. Losing your hand mid-drag always releases the
button. At login it starts **paused**.


For small desktop pinches, calibrate each hand in **Gesture Control → Desk pinch calibration**
with your wrist supported. At desk height the calibrated recognizer waits for a steady relaxed
hand, confirms contact and release across frames, and uses palm travel to distinguish a click
from a drag. The Search bar uses a separate recognizer.

## Rust version: Mac tracker + vhand (current)

The Mac runs MediaPipe and `vhand-send`. `vhand-send` sends signed hand joints over the private
VM network to `vhand` in the VM, and `vhand` drives X11. Gesture Control (Veynor Settings) is the
control panel.

### Install or update in the VM

1. Build the bundle on the Mac: the `vhand` musl build, the web build, the launcher files and
   `SHA256SUMS`. GESTURE_FINISH_PLAN.md step 11 has the commands.
2. Serve it on the private VM network only:
   ```bash
   python3 -m http.server 8791 --bind 192.168.64.1 --directory ~/veynor-builds
   ```
3. In a VM terminal, download it, check it, unpack it and install:
   ```bash
   mkdir -p ~/gesture-deploy && cd ~/gesture-deploy && curl -fsSO http://192.168.64.1:8791/gesture-bundle.tgz && sha256sum gesture-bundle.tgz
   tar -xzf gesture-bundle.tgz && sh deploy-gesture.sh .
   ```
   Compare the printed sum with the one on the Mac before running the second line.
4. Stop the server on the Mac with Ctrl+C.

`deploy-gesture.sh` does the following:
- checks every file and changes nothing if one does not match;
- backs up the old `vhand`, launcher and web build;
- installs the new ones, leaving `vhand` stopped.

On the Mac, `vhand-send` must match `vhand`: an older `vhand-send` ignores "camera off".

### Use

- **Start:** open Gesture Control and press **Start**. `vhand` starts paused.
- **Track:** press **Resume** to start tracking.
- **Point:** move your index finger. **Click:** pinch.
- **Scroll:** pinch and hold still, then move.
- **Two-finger pinch:** Smart Search, window switch and minimize.
- **First use:** the first-use lessons show one gesture at a time.
- **Remap and per-app gestures:** Gesture Control → *Change what a gesture does* and *Gestures per app*. Only actions from a fixed list can be chosen.

### Pause, take over, undo

- **Pause:** Super+G cancels the current gesture and pauses. A held fist pauses and resumes too.
- **Take over:** touching the mouse, trackpad or keyboard cancels a gesture in progress and hands control back.
- **Undo:** Gesture Control → *Undo last window action* (or Super+Z, if that key was free) reverses the last gesture window switch, minimize, workspace change or tile, for 10 seconds.

### Camera

The Mac camera turns off after a long time with no hand, when the screen locks, and when `vhand`
quits. It turns back on only when you press **Resume** in Gesture Control. Gesture Control shows
the camera state as the Mac reports it.

### Test runs

Gesture Control → *Test runs* measures a gesture against its release gate:
- `vhand` counts actions, cancels and timings;
- you tap Hit, Miss, Wrong or Duplicate after each attempt;
- **Save** writes counts only to `~/.local/share/veynor-hand/runs/`.

### Roll back

```bash
sh ~/veynor-backups/gesture-<time>/rollback.sh
```

This puts back the old `vhand`, launcher, web build and menu entries, and keeps your settings.
To restore the Mac sender, copy it back from `~/veynor-backups/mac-vhand-send-<time>/`.
To remove `vhand` completely, run `bash rollback-vhand.sh`; it keeps `~/.config/veynor-hand`.

### Security

- **UDP link:**
  - hand data comes only from the Mac's address;
  - it is signed with the link key (HMAC-SHA256);
  - it must echo a random number that each `vhand` run sends to the Mac.

  So a recording cannot be replayed, not even after a restart. Within one Mac run the sequence must rise, and an earlier Mac run is never accepted again.
- **Camera messages:** signed the same way. The Mac acts on them only if they echo its own random session, so an old "camera on" can never be replayed.
- **Updating:** link protocol v2 (`VH02`). Update `vhand` and `vhand-send` together; mismatched versions ignore each other.
- **Control socket:** owner-only, in the session's private runtime folder. It accepts only commands from a fixed list, and the launcher checks every command again.

## Python version (older)

### Install (in the Linux machine or VM)

```bash
sudo apt install python3-venv python3-gi gir1.2-gtk-3.0 gir1.2-ayatanaappindicator3-0.1
bash install.sh                 # or: bash install.sh --autostart
```

This puts `veynor-hand` in `~/.local/bin` and a "Hand Tracking" entry in the Veynor menu.

### Run

```bash
veynor-hand --active --overlay          # track now, with the debug overlay
veynor-hand --dry-run --overlay         # gestures only logged, mouse untouched (first test)
veynor-hand --calibrate                 # map your comfortable hand area to the screen
```

Tray menu: Pause/Resume, Show hand overlay, Calibrate, Settings, Quit.
Overlay keys: Q quit, F fullscreen, H hide picture, P pause, C calibrate.

### Testing in the UTM VM with the Mac webcam

1. On the Mac: `bash mac/stream-webcam.sh` (macOS asks once to let Terminal use the camera).
2. In the VM: `veynor-hand --active --overlay --camera http://192.168.64.1:8090/cam.mjpg`

The stream stays on the private VM network (192.168.64.1). To make it permanent, set Camera in
Settings to that URL.

### Calibrate

Run `veynor-hand --calibrate` (or tray → Calibrate). Point at the screen's top-left corner and pinch,
then the bottom-right corner and pinch. Pick corners you can reach with your elbow resting. The
box is saved in `~/.config/veynor-hand/settings.json`.

### Settings

Tray → Settings: camera (a number or stream URL), cursor hand, rotation, mirror, sensitivity,
deadzone, smoothing, pinch thresholds, brighten dark pictures, the "too dark" level, Direct Touch,
and start at login. Every other threshold (hold times, swipe speed, zoom step, keys) is in
`settings.json`.

### Adding a gesture

Open `veynor_hand/gestures.py`. Subclass `Gesture` (or `HoldGesture` for "hold a pose") and return
`Action`s from `update(ctx)`. Then add it to `default_gestures()`. Test it with invented hands in
`tests/test_gestures.py`:

```bash
python3 -m unittest discover tests
```

### How it works

- `camera.py`: capture thread; keeps only the newest frame; stream sources reconnect.
- `tracker.py`: inference thread (MediaPipe VIDEO mode); applies lighting compensation when it's dark.
- `gestures.py`: the engine plus one class per gesture. Pure logic, so it can be tested.
- `filters.py`: One Euro filter (smooth at rest, little lag when moving fast).
- `input.py`: XTest via python-xlib (X11, in-process), xdotool fallback, ydotool on Wayland, dry-run.
- `overlay.py` and `desktop.py`: the debug overlay, tray icon and settings panel.

The overlay shows frame rate, model time and latency (camera frame to action) against the 100 ms
target.

### Troubleshooting

- **"Camera not found or busy"**: another app (or the Veynor gesture bar) is using it. Check `ls /dev/video*`, or use the stream URL.
- **"Too dark"**: face a window or turn on a lamp; keep "Brighten dark pictures" on.
- **Cursor jittery**: raise Deadzone, or lower Smoothing.
- **Cursor laggy**: raise Smoothing.
- **Clicks while resting**: lower "Pinch closes at" (e.g. 0.25).
- **Hard to click**: raise it (e.g. 0.35).
- **Nothing moves**: is it paused? Make a fist, or use the tray. Is the input backend working? Check the log: `input backend: xlib`.
- **Wayland**: install ydotool and run `ydotoold`. Key gestures need a key map there.
- **Sideways camera**: Settings → Camera rotation.
