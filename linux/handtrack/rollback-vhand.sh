#!/bin/bash
# Stop Veynor Hand and remove the daemon, the login starter, and the menu entry.
# Keeps ~/.config/veynor-hand (settings and the link key) and every rollback build.
set -euo pipefail
pkill -x vhand || true
rm -f "$HOME/.local/bin/vhand" \
  "$HOME/.config/autostart/vhand.desktop" \
  "$HOME/.local/share/applications/veynor-vhand.desktop"
if command -v update-desktop-database >/dev/null; then
  update-desktop-database "$HOME/.local/share/applications" || true
fi
echo "vhand stopped and removed. Settings and the link key were kept in ~/.config/veynor-hand."
