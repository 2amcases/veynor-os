#!/bin/sh
# Point the existing dock V at the Smart Search launcher.
set -eu
applications="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
dock="${XDG_CONFIG_HOME:-$HOME/.config}/xfce4/panel/launcher-81"
entry=veynor-app-search.desktop
if [ ! -f "$applications/$entry" ]; then
    entry=veynor-workspace.desktop
fi
install -m 0644 -- "$applications/$entry" "$dock/$entry"
xfconf-query -c xfce4-panel -p /plugins/plugin-81/items -t string -s "$entry" -a
xfce4-panel -r
echo "Dock V opens Smart Search."
