#!/bin/bash
# Install Veynor Hand for this user (no sudo). Run from this folder:
#   bash install.sh              install
#   bash install.sh --autostart  also start with the desktop (it starts PAUSED; make a fist or use the tray)
#   bash install.sh --remove     uninstall (settings in ~/.config/veynor-hand are kept)
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
DEST=$HOME/.local/share/veynor-hand
BIN=$HOME/.local/bin/veynor-hand
APPS=$HOME/.local/share/applications
AUTO=$HOME/.config/autostart/veynor-hand.desktop

if [ "${1:-}" = "--remove" ]; then
  pkill -f "$DEST/main.py" || true
  rm -rf "$DEST" "$BIN" "$APPS/veynor-hand.desktop" "$AUTO"
  echo "Veynor Hand removed. Settings kept in ~/.config/veynor-hand."
  exit 0
fi

# System pieces we can't install without sudo: only check and tell.
missing=()
python3 -c 'import venv, ensurepip' 2>/dev/null || missing+=(python3-venv)
python3 -c 'import gi; gi.require_version("Gtk","3.0")' 2>/dev/null || missing+=(python3-gi gir1.2-gtk-3.0)
python3 -c 'import gi; gi.require_version("AyatanaAppIndicator3","0.1")' 2>/dev/null || echo "(optional) tray via AppIndicator: sudo apt install gir1.2-ayatanaappindicator3-0.1 (otherwise a classic tray icon is used)"
if [ ${#missing[@]} -gt 0 ]; then
  echo "Please install first:  sudo apt install ${missing[*]}"
  exit 1
fi
[ "${XDG_SESSION_TYPE:-x11}" = wayland ] && ! command -v ydotool >/dev/null && echo "Wayland: also install ydotool and start ydotoold (sudo apt install ydotool)."

mkdir -p "$DEST/models" "$HOME/.local/bin" "$APPS"
cp -r "$HERE/main.py" "$HERE/veynor_hand" "$HERE/requirements.txt" "$DEST/"
MODEL_SRC=""
for m in "$HERE/models/hand_landmarker.task" "$HERE/../../public/models/hand_landmarker.task" "$HOME/.local/share/universal-veynor/current/web/models/hand_landmarker.task"; do
  [ -f "$m" ] && { MODEL_SRC=$m; break; }
done
[ -n "$MODEL_SRC" ] || { echo "hand_landmarker.task not found (put it in $HERE/models/)"; exit 1; }
cp "$MODEL_SRC" "$DEST/models/hand_landmarker.task"

if [ ! -x "$DEST/venv/bin/pip" ]; then
  rm -rf "$DEST/venv"   # a half-made venv (e.g. created before python3-venv was installed)
  # --system-site-packages: reuse the system's GTK bindings (python3-gi) for the tray and settings.
  python3 -m venv --system-site-packages "$DEST/venv"
fi
"$DEST/venv/bin/pip" install --quiet --upgrade pip
"$DEST/venv/bin/pip" install --quiet -r "$DEST/requirements.txt"

cat > "$BIN" <<EOF
#!/bin/sh
cd "$DEST" && exec "$DEST/venv/bin/python" main.py "\$@"
EOF
chmod 755 "$BIN"

entry() {
  printf '[Desktop Entry]\nType=Application\nName=Hand Tracking\nComment=Control the desktop with your hands (Veynor Hand)\nExec=%s %s\nIcon=input-gaming\nTerminal=false\nCategories=X-Veynor;Utility;\nKeywords=hand;gesture;tracking;camera;veynor;\n' "$BIN" "$1"
}
entry "--active" > "$APPS/veynor-hand.desktop"
if [ "${1:-}" = "--autostart" ]; then
  mkdir -p "$(dirname "$AUTO")"
  entry "" > "$AUTO"
  echo "Autostart on: it starts paused at login. Make a fist, or use the tray, to start tracking."
fi
"$DEST/venv/bin/python" -c "import mediapipe, cv2, Xlib; print('mediapipe', mediapipe.__version__, '| opencv', cv2.__version__)"
echo "Installed. Run: veynor-hand --active --overlay   (Mac webcam in the VM: add --camera http://192.168.64.1:8090/cam.mjpg)"
