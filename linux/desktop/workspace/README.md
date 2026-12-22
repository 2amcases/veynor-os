# Veynor on the Linux desktop (WebKitGTK)

## Menu and Search from the app registry

- `tools/linux-launchers.vey` prints the launcher list from `src/apps/registry.vey`: Smart Search
  plus every app and embedded tool. 48 entries today.
- `install-launchers.py <list.json> <empty-backup-dir>` installs the matching window host and app launchers:
  - writes `veynor-app-<id>.desktop` entries into a "Veynor" submenu, via a user
    `~/.config/menus/xfce-applications.menu` that includes the system menu (Debian's menu has
    no `<DefaultMergeDirs/>`). Existing XFCE menu rules are kept, and the rollback manifest
    is recorded as the files are installed;
  - makes Gesture Control available under **XFCE Settings → Hardware** and places a launcher on the desktop;
  - points the existing dock V at Smart Search and registers Notes as its own app;
  - binds Super+G to cancel and pause desktop gestures unless that key has a custom binding;
  - hides the old Workspace launchers (`NoDisplay`, backed up) and replaces the four old tool
    entries.
  `rollback-launchers.py <backup-dir>` restores the host, entries, and dock. Install against the matching web build and reopen the host windows after updating the executable.
- Smart Search also lists native Linux apps; the host passes the menu's own list, and only those
  can be launched. Where a native app covers a role (Files, Browser, Calculator, Photos, Media,
  Music, Camera, Clock, Recorder; see `NATIVE_ROLES` in `src/kernel/linuxApps.vey`), search finds
  it by role, and the Veynor app stays in the menu for its own features.
- Guest rollback of this step: `sh ~/.local/share/universal-veynor/webkit-src/rollback-registry.sh`
  (menu and dock back, then the single-desktop build). `rollback-single.sh` goes back one step
  further and switches the vault back to the passcode first.

## Search-only gesture bar

A recognized pinch stops the Search camera before opening Smart Search. Pause, screen lock, and
closing the bar or Gesture Control use the same capture cleanup. After any stop, use Resume
to start a new capture session. The tray and Gesture Control display the Search camera's
capture state separately from gesture readiness. The guest pauses Search capture when a Mac
tracker link appears. The host records
a Search open when the launcher reports its rendered dialog. Gesture Control shows
recognitions, opened windows, and the last host-to-dialog delay separately. Resume the
bar between deliberate attempts.

Super+G cancels the active Veynor Hand gesture, releases its synthetic mouse button at the
current pointer position, pauses gesture input, and closes the Search-only camera bar if open.
Resume from Gesture Control or relax your hand and hold a new fist. The remote Mac tracker
keeps its own camera state. The launcher installer upgrades the previous Veynor shortcut and
records its former value for rollback. The launcher also recognizes the old shortcut command.

## Hand and pointer settings

Open **XFCE Settings → Hardware → Gesture Control**. Set the controlling hand, enable one-hand
mode to ignore the other hand, or enable smaller movements for aiming, dragging, scrolling,
and three-finger swipes. The one-hand mode leaves the saved zoom preference available for
when both hands are enabled again. Calibration, sensitivity, confirmation sounds, and
gesture switches are in the same panel. Expand **Quick gesture guide** for the controls.

## Current design: one desktop (2026-12-12)

XFCE is the desktop. Veynor no longer draws a second desktop (nested home, taskbar or inner
windows) on Linux. Each Veynor tool is its own normal, resizable XFCE window.

- Dock V or `veynor-workspace`: the launcher (Smart Search). A result opens that app in its own
  window, and the launcher closes. `veynor-workspace notes|settings|gesture-lab|<app id>` opens a
  tool directly, or brings its existing window forward.
- Notes opens the existing encrypted vault from the same WebKit profile. Its window and icon are independent of the Search launcher.
- One process, one WebKit context, so every window shares the same storage and encrypted vault.
  Windows load `/#tool=<id>`. The fragment never reaches `serve.py`. The UI is `LinuxToolShell` in
  `src/shell/LinuxWorkspace.vey`, and URL parsing is in `src/kernel/linuxDesktop.vey`.
- **No Veynor passcode on Linux.** The Linux login is the lock. The host keeps a private device
  key in `webkit/device.key` (mode 600) and gives it only to this origin. The vault is re-wrapped
  with it, so notes stay encrypted at rest and open with no prompt. A default-passcode vault moves
  over automatically; a custom one asks once. In-app auto-lock, Alt+L and the passcode settings
  are hidden on Linux.
- At startup the host deletes only `webkit/data/serviceworkers` and `webkit/cache`, so an old
  cached build can't take over. localStorage, IndexedDB and the vault are kept.
- The sandbox, the origin lock and camera-only-on-request are unchanged.
- Guest rollback to the integration build:
  `sh ~/.local/share/universal-veynor/webkit-src/rollback-single.sh` (source:
  `rollback-single.sh`, with `OLD` and `RB` read from `webkit-src/rollback-single.env`). It first
  opens `veynor-workspace restore-passcode`, which re-wraps the vault with the Veynor passcode
  (silently for the default, otherwise it asks once). Only after the launcher confirms does it
  restore the old launcher and build. If the vault isn't switched back, it stops and changes
  nothing. Tested round trip in UTM on 2026-12-12.

## History: single Workspace window

Opens the installed Workspace build (`~/.local/share/universal-veynor/current`) in a normal,
resizable GTK window with no address bar. It reuses `serve.py`'s handler and the same origin,
`127.0.0.1:47653`. The WebKit sandbox is on, and navigation is locked to that origin. Only that
origin can use the camera, and only when the page asks for it, so gestures stay opt-in.

Run these in a guest terminal:

1. `sh install.sh` backs up `~/.local/share/universal-veynor/firefox` to
   `~/veynor-backups/workspace-<time>/` with a SHA-256 checksum. It also saves the dock
   entry, exports the Workspace localStorage for a one-time import, and installs
   `~/.local/bin/veynor-workspace`. It prints only key counts. The Firefox window must be closed first.
2. Launch `veynor-workspace` and check it.
3. `sh switch-dock.sh` points the dock V (panel plugin 81) at the new window.
4. `sh rollback.sh` points the dock V back at the Firefox launcher. The Firefox profile and its
   `.desktop` file are never modified.

WebKit data lives in `~/.local/share/universal-veynor/webkit/`.
Notes are saved only inside the encrypted vault. Until a vault is created and unlocked, notes
exist in memory only. This is true in the Firefox window too.

## Native menu and Workspace tools

With a compatible Workspace build installed, `bash install-tools.sh <empty-backup-directory>`
updates the existing launcher and adds Smart Search, Notes, Gesture Lab, and Workspace Settings to
the XFCE application menu. These entries reuse the same Workspace window, including its normal
unlock screen and encrypted Notes store. The V dock entry continues to open Workspace.
The Linux-hosted Workspace also shows Files, Terminal, and Software in its top bar. The native
XFCE panel owns the desktop clock and battery indicator. Gesture Lab opens with tracking off.
Use `bash rollback-tools.sh <backup-directory>` from Terminal with Workspace closed to restore the
previous launcher and menu entries. The build and WebKit data have separate storage.

The launcher compares the displayed entry script with the installed build. When WebKit loads an
older entry, the launcher requests a fresh page load. The WebKit profile and Notes vault stay in
place during this refresh.

### Debian 13 UTM verification

The XFCE entries opened Smart Search, Notes, Gesture Lab, and Workspace Settings in one Workspace
window. A fresh Smart Search launch waited for the existing Workspace passcode, then opened Search.
The Workspace toolbar launched Thunar, XFCE Terminal, and GNOME Software as separate native
windows. The dock V still opened the windowed Workspace. Gesture Lab reported the camera and
tracking off. Notes was checked by its window title alone.

In this guest, `sh ~/.local/share/universal-veynor/webkit-src/rollback-integration.sh` restores
the preceding Smart Search build and the previous launcher and menu entries. The earlier
`rollback-build.sh` remains available after that to restore the pre-fix build.
