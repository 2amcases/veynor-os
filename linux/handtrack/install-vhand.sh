#!/bin/bash
# Menu entry and a turned-off login starter for the Rust vhand daemon.
# vhand itself always starts paused. This does not build or copy the binary.
#   bash install-vhand.sh
# Undo with bash rollback-vhand.sh (keeps ~/.config/veynor-hand).
set -euo pipefail
BIN=$HOME/.local/bin/vhand
WS=$HOME/.local/bin/veynor-workspace
APPS=$HOME/.local/share/applications/veynor-vhand.desktop
AUTO=$HOME/.config/autostart/vhand.desktop
[ -x "$BIN" ] || { echo "vhand is not at $BIN. Build and install it first."; exit 1; }
[ -x "$WS" ] || { echo "veynor-workspace is not at $WS."; exit 1; }
mkdir -p "$(dirname "$APPS")" "$(dirname "$AUTO")"
cat > "$APPS" <<EOF
[Desktop Entry]
Type=Application
Name=Hand Tracking
Comment=Open Gesture Control for bare-hand desktop control
Exec=$WS gesture-lab
Icon=input-mouse
Terminal=false
Categories=X-Veynor;
Keywords=hand;gesture;tracking;camera;veynor;
StartupNotify=true
StartupWMClass=veynor-workspace
EOF
cat > "$AUTO" <<EOF
[Desktop Entry]
Type=Application
Name=Veynor Hand
Comment=Bare-hand control. Starts paused. Hidden=true keeps it off at login.
Exec=$BIN
Terminal=false
Hidden=true
X-GNOME-Autostart-enabled=false
EOF
if command -v update-desktop-database >/dev/null; then
  update-desktop-database "$(dirname "$APPS")" || true
fi
echo "Hand Tracking is in the Veynor menu. Login start is installed and turned off."
