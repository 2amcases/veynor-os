#!/bin/bash
# Track your hand on this Mac and send it to the Linux VM.
#   bash mac/run-mac.sh                 one hand, lite model (fastest)
#   bash mac/run-mac.sh --two-hands     enable two-hand zoom
#   bash mac/run-mac.sh --preview       also show the camera with the skeleton
#   bash mac/run-mac.sh --install       write a login helper that does NOT start the camera
#   bash mac/run-mac.sh --uninstall     remove that helper (keeps the link key)
#   VM=192.168.64.2 bash mac/run-mac.sh
# Also shares read-only Mac status with Veynor Settings while it runs.
# Stop with Ctrl+C (the camera turns off). macOS asks once whether Terminal may use the camera.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
VM=${VM:-192.168.64.2}
PLIST="$HOME/Library/LaunchAgents/inc.mambru.veynor-hand.plist"
if [ "${1:-}" = "--install" ]; then
  mkdir -p "$(dirname "$PLIST")"
  cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>inc.mambru.veynor-hand</string>
  <key>ProgramArguments</key>
  <array>
    <string>/bin/bash</string>
    <string>$HERE/run-mac.sh</string>
  </array>
  <key>RunAtLoad</key>
  <false/>
  <key>KeepAlive</key>
  <false/>
</dict>
</plist>
EOF
  echo "LaunchAgent written at $PLIST. It does not start the camera. Ask to turn it on before login."
  exit 0
fi
if [ "${1:-}" = "--uninstall" ]; then
  rm -f "$PLIST"
  echo "LaunchAgent removed. The link key and settings were kept."
  exit 0
fi
SEND="$HERE/../rust/target/release/vhand-send"
[ -x "$SEND" ] && [ -x "$HERE/.venv/bin/python" ] || { echo "Run bash mac/setup-mac.sh first"; exit 1; }
# Share read-only Mac status (Wi-Fi, Bluetooth, battery, sound) with Veynor Settings.
# It stops on its own when this script's process (the tracker, after exec) ends.
python3 "$HERE/host-status.py" --parent $$ &
exec "$SEND" --to "$VM:5005" -- "$HERE/.venv/bin/python" -u "$HERE/tracker.py" "$@"
