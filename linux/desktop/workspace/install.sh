#!/bin/sh
# Back up Workspace data, export its localStorage for WebKit, install the window launcher.
# Does NOT touch the dock; run switch-dock.sh after verifying. Prints counts only, never values.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
U="$HOME/.local/share/universal-veynor"
TS=$(date +%Y%m%d-%H%M%S)
BK="$HOME/veynor-backups/workspace-$TS"
if pgrep -f "$U/firefox" >/dev/null; then echo "close the Firefox Workspace window first"; exit 1; fi
umask 077
mkdir -p "$BK" "$U/webkit" "$HOME/.local/bin"
tar -C "$U" --exclude=firefox/cache2 -czf "$BK/universal-veynor.tar.gz" firefox
cp "$HOME/.local/share/applications/universal-veynor.desktop" "$BK/"
cp "$HOME/.config/xfce4/panel/launcher-81/universal-veynor.desktop" "$BK/launcher-81.desktop"
xfconf-query -c xfce4-panel -p /plugins/plugin-81/items > "$BK/plugin-81.items"
( cd "$BK" && sha256sum universal-veynor.tar.gz > SHA256SUMS )
python3 - "$U/firefox/storage/default/http+++127.0.0.1+47653/ls/data.sqlite" "$U/webkit/import.json" <<'PY'
import sqlite3, sys, json, os
src, out = sys.argv[1:]
if not os.path.exists(src): print('export: no localStorage'); sys.exit()
c = sqlite3.connect('file:%s?mode=ro' % src, uri=True)
items = {}
for k, conv, comp, v in c.execute('select key, conversion_type, compression_type, value from data'):
    if comp != 0: sys.exit('export: compressed value, stopping (no data changed)')
    items[k] = v.decode('utf-8') if conv == 1 else v.decode('utf-16-le')
items = {k: v for k, v in items.items() if k.startswith(('veynor:', 'veynor-vault:'))}
if os.path.exists(os.path.dirname(out) + '/import.done.json') or os.path.exists(os.path.dirname(out) + '/data'):
    print('export: WebKit store already exists, skipping import'); sys.exit()
fd = os.open(out, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
with os.fdopen(fd, 'w') as f: json.dump(items, f)
print('export: %d keys' % len(items))
PY
install -m 755 "$HERE/veynor-workspace" "$HOME/.local/bin/veynor-workspace"
install -m 644 "$HERE/veynor-workspace.desktop" "$HOME/.local/share/applications/veynor-workspace.desktop"
echo "backup: $BK"
cat "$BK/SHA256SUMS"
