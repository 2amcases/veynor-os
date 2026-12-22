#!/bin/sh
# Roll the guest back from the single-desktop build to the build listed in
# rollback-single.env. The notes vault is switched back to the Veynor passcode
# first, because older builds have no device key. If that does not happen,
# nothing is changed.
set -eu
U="$HOME/.local/share/universal-veynor"
D="$U/webkit"
. "$U/webkit-src/rollback-single.env"   # sets OLD (build folder name) and RB (saved launcher folder)
[ -d "$U/$OLD" ] && [ -f "$RB/veynor-workspace" ] || { echo "Rollback files missing; nothing changed."; exit 1; }
rm -f "$D/passcode-restored"
pkill -f "$HOME/.local/bin/veynor-workspace" || true
sleep 1
"$HOME/.local/bin/veynor-workspace" restore-passcode &
echo "Switching the notes vault back to your Veynor passcode (a window may ask for it)..."
i=0
while [ ! -f "$D/passcode-restored" ]; do
  sleep 1; i=$((i + 1))
  if [ "$i" -ge 300 ]; then
    pkill -f "$HOME/.local/bin/veynor-workspace" || true
    echo "The vault was not switched back, so the rollback stopped. Nothing else changed."
    exit 1
  fi
done
sleep 2
pkill -f "$HOME/.local/bin/veynor-workspace" || true
sleep 1
rm -f "$D/passcode-restored"
install -m 755 "$RB/veynor-workspace" "$HOME/.local/bin/veynor-workspace"
ln -sfn "$OLD" "$U/current"
echo "Vault uses your Veynor passcode again. current -> $OLD"
