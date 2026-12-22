#!/bin/sh
# Install a gesture build bundle in the Veynor OS VM. Backs up first; vhand starts paused.
#   sh deploy-gesture.sh <dir with the unpacked bundle>
# The bundle holds: vhand, veynor-workspace, install-launchers.py, rollback-launchers.py,
# linux-launchers.json, web/ and SHA256SUMS. Every file is checked before anything changes.
# Undo: sh ~/veynor-backups/gesture-<time>/rollback.sh
set -eu
SRC=$(cd "$1" && pwd)
U="$HOME/.local/share/universal-veynor"
TS=$(date +%Y%m%d-%H%M%S)
BK="$HOME/veynor-backups/gesture-$TS"
NEW="gesture-$TS"
(cd "$SRC" && sha256sum -c --quiet SHA256SUMS) || { echo "Checksums do not match; nothing changed."; exit 1; }
[ -L "$U/current" ] && [ -f "$U/current/serve.py" ] || { echo "No current web build at $U/current; nothing changed."; exit 1; }
umask 077
mkdir -p "$BK/launchers"
OLD=$(readlink "$U/current")
echo "$OLD" > "$BK/old-current"
for f in vhand veynor-workspace; do
  if [ -f "$HOME/.local/bin/$f" ]; then cp -p "$HOME/.local/bin/$f" "$BK/$f"; fi
done
cp -p "$SRC/rollback-launchers.py" "$BK/rollback-launchers.py"
cat > "$BK/rollback.sh" <<RB
#!/bin/sh
# Put back the build from before $TS. The new build folder and all settings are kept.
set -eu
pkill -x vhand || true
pkill -f "\$HOME/.local/bin/veynor-workspace" || true
if [ -f "$BK/vhand" ]; then install -m 755 "$BK/vhand" "\$HOME/.local/bin/vhand"; fi
if [ -f "$BK/veynor-workspace" ]; then install -m 755 "$BK/veynor-workspace" "\$HOME/.local/bin/veynor-workspace"; fi
ln -sfn "$OLD" "$U/current"
if [ -f "$BK/launchers/manifest.json" ]; then python3 "$BK/rollback-launchers.py" "$BK/launchers"; fi
echo "Rolled back to $OLD. Open Veynor Workspace again from the dock."
RB
chmod 700 "$BK/rollback.sh"
# New web build: a copy of the current folder (serve.py and the rest), new web files on top.
umask 022
cp -a "$U/current/." "$U/$NEW/"
# serve.py serves from its own folder's web/ subfolder, so the new files go there.
if [ -d "$U/$NEW/web" ]; then WEBDIR="$U/$NEW/web"; else WEBDIR="$U/$NEW"; fi
cp -a "$SRC/web/." "$WEBDIR/"
grep -q 'Allow short passwords' "$WEBDIR"/assets/SettingsPanel-*.js || { echo "The new web build did not land in $WEBDIR. Nothing was switched."; exit 1; }
pkill -x vhand || true
pkill -f "$HOME/.local/bin/veynor-workspace" || true
sleep 1
install -m 755 "$SRC/vhand" "$HOME/.local/bin/vhand"
install -m 755 "$SRC/veynor-workspace" "$HOME/.local/bin/veynor-workspace"
if [ -f "$SRC/veynor-fullscreen" ]; then
  mkdir -p "$HOME/.local/share/veynor-linux"
  install -m 755 "$SRC/veynor-fullscreen" "$HOME/.local/share/veynor-linux/veynor-fullscreen"
  sh "$HOME/.local/share/veynor-linux/veynor-fullscreen" || echo "Full-screen panels: not changed."
fi
if [ -f "$SRC/veynor-password-policy" ]; then
  mkdir -p "$HOME/.local/share/veynor-linux"
  install -m 755 "$SRC/veynor-password-policy" "$HOME/.local/share/veynor-linux/veynor-password-policy"
fi
ln -sfn "$NEW" "$U/current"
python3 "$SRC/install-launchers.py" "$SRC/linux-launchers.json" "$BK/launchers"
echo "Installed. Web build $NEW (was $OLD). vhand is stopped; Gesture Control starts it paused."
echo "Backup and undo: sh $BK/rollback.sh"
