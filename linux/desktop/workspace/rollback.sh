#!/bin/sh
# Put the dock's V back on the Firefox launcher. The old .desktop file and Firefox profile
# were never modified, and the WebKit data in ~/.local/share/universal-veynor/webkit is kept.
set -eu
D="$HOME/.config/xfce4/panel/launcher-81"
pkill -f "$HOME/.local/bin/veynor-workspace" || true
# The panel deletes launcher files it no longer lists, so put the Firefox one back first.
install -m 600 "$HOME/.local/share/applications/universal-veynor.desktop" "$D/universal-veynor.desktop"
xfconf-query -c xfce4-panel -p /plugins/plugin-81/items -t string -s universal-veynor.desktop -a
rm -f "$D/veynor-workspace.desktop"
xfce4-panel -r
echo "dock V -> universal-veynor.desktop (Firefox)"
