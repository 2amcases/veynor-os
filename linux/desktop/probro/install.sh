#!/bin/sh
set -eu
[ "$(uname -s)" = Linux ] && [ "$(id -u)" != 0 ] || { echo 'Run as the Veynor Linux desktop user (no sudo).' >&2; exit 1; }
base=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
case "$data" in /*) ;; *) echo 'XDG_DATA_HOME must be absolute.' >&2; exit 1;; esac
case "$data" in *[!a-zA-Z0-9./_\ -]*) echo 'Unsupported desktop data path.' >&2; exit 1;; esac
dest=$data/veynor-probro
apps=$data/applications
mkdir -p -- "$dest" "$apps"
install -m 0755 -- "$base/probro" "$dest/probro"
for file in start.html start.css focus.js probro.svg; do
  install -m 0644 -- "$base/$file" "$dest/$file"
done
tmp=$(mktemp -d "$apps/.probro.XXXXXX")
entry=$tmp/veynor-probro.desktop
trap 'rm -f -- "$entry"; rmdir -- "$tmp"' EXIT
cat >"$entry" <<EOF
[Desktop Entry]
Version=1.0
Type=Application
Name=ProBro Browser
Comment=Night.inc productivity browser for Veynor
Exec="$dest/probro"
Icon=$dest/probro.svg
Terminal=false
Categories=Network;WebBrowser;
EOF
if command -v desktop-file-validate >/dev/null 2>&1; then desktop-file-validate "$entry"; fi
chmod 0644 -- "$entry"
mv -f -- "$entry" "$apps/veynor-probro.desktop"
echo 'ProBro installed. Open Veynor menu > Internet > ProBro Browser.'

