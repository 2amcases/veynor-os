#!/bin/bash
# Safety tests for the Veynor installer, self-test and make-default/rescue. Runs on the Mac or Linux
# with fake system tools in a throwaway home folder; touches nothing real.
#   bash linux/install/test-install.sh
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
T=${KEEP_T:-$(mktemp -d)}; [ -n "${KEEP_T:-}" ] || trap 'rm -rf "$T"' EXIT
PASSED=0; FAILED=0
ok()   { PASSED=$((PASSED + 1)); echo "ok   $1"; }
bad()  { FAILED=$((FAILED + 1)); echo "FAIL $1"; }
check() { local name=$1; shift; if "$@"; then ok "$name"; else bad "$name"; fi; }
REALPY=$(command -v python3)

# ── fake system tools ──
B="$T/bin"; mkdir -p "$B"
fake() { printf '#!/bin/bash\n%s\n' "$2" > "$B/$1"; chmod +x "$B/$1"; }
fake getent     '[ "${NET:-up}" = up ] && echo "1.2.3.4 $2" || exit 2'
fake curl       '[ "${NET:-up}" = up ]'
fake systemctl  'echo enabled'
fake nmcli      'case "$*" in *RUNNING*) echo running;; *TYPE,STATE*) echo "${WIFI:-wifi:connected}";; *) echo ok;; esac'
fake bluetoothctl 'echo "Controller AA:BB:CC:DD:EE:FF"'
fake wpctl      'exit 0'
fake rfkill     'exit 0'
fake sudo       '"$@"'
fake id         'if [ "$1" = -u ]; then echo "${FAKE_UID:-1000}"; elif [ "$1" = -nG ]; then echo "user sudo"; else /usr/bin/id "$@"; fi'
fake uname      '[ "$1" = -m ] && echo x86_64 || /usr/bin/uname "$@"'
command -v sha256sum >/dev/null || fake sha256sum 'if [ "$1" = -c ]; then shift; [ "$1" = --quiet ] && shift; shasum -a 256 -c --quiet "$@"; else shasum -a 256 "$@"; fi'
fake python3    'for a in "$@"; do case "$a" in *require_version*) exit 0;; esac; done; exec '"$REALPY"' "$@"'
export PATH="$B:$PATH"

# ── a fake home with Veynor installed ──
newhome() {
  H="$T/home$1"; rm -rf "$H"; mkdir -p "$H"
  U="$H/.local/share/universal-veynor"; LIN="$H/.local/share/veynor-linux"
  mkdir -p "$U/veynor-0.1.0-x/web" "$LIN" "$H/.local/bin" "$H/.config/veynor-hand" "$T/xs$1" "$T/acc$1"
  cp "$ROOT/linux/desktop/workspace/serve.py" "$U/veynor-0.1.0-x/"
  echo '<html><script src="/a.js"></script></html>' > "$U/veynor-0.1.0-x/web/index.html"
  ln -s veynor-0.1.0-x "$U/current"
  touch "$H/.local/bin/veynor-workspace" "$H/.local/bin/vhand"; chmod +x "$H/.local/bin/"*
  install -m 755 "$HERE/veynor-make-default" "$HERE/veynor-selftest" "$LIN/"
  printf '#!/bin/sh\nbash "$HOME/.local/share/veynor-linux/veynor-make-default" --undo\n' > "$H/veynor-rescue.sh"
  touch "$T/xs$1/xfce.desktop" "$T/xs$1/gnome.desktop"
  printf '[User]\nLanguage=en_US\nSession=gnome\n' > "$T/acc$1/user$1"
}
run() { HOME="$H" USER="user$1" VEYNOR_XSESSIONS="$T/xs$1" VEYNOR_WSESSIONS="$T/none" VEYNOR_ACCOUNTS="$T/acc$1" VEYNOR_SUDO= "${@:2}"; }

echo "── self-test"
newhome 1
run 1 bash "$LIN/veynor-selftest" --quiet >/dev/null; check "self-test passes on a healthy machine" [ $? -eq 0 ]
check "it records the pass for this version" grep -q "^PASS .* veynor-0.1.0-x$" "$LIN/selftest-result"
NET=down run 1 bash "$LIN/veynor-selftest" --quiet >/dev/null; r=$?
check "no internet fails the self-test" [ $r -eq 1 ]
check "a failed self-test replaces the old pass" grep -q "^FAIL" "$LIN/selftest-result"
WIFI=wifi:unmanaged run 1 bash "$LIN/veynor-selftest" --quiet >/dev/null; check "an ignored Wi-Fi adapter fails the self-test" [ $? -eq 1 ]
newhome 2; rm "$T/xs2/xfce.desktop"
run 2 bash "$LIN/veynor-selftest" --quiet >/dev/null; check "a missing Xfce session fails the self-test" [ $? -eq 1 ]
newhome 3; rm "$H/veynor-rescue.sh"
run 3 bash "$LIN/veynor-selftest" --quiet >/dev/null; check "a missing rescue script fails the self-test" [ $? -eq 1 ]
newhome 4; echo 'oops' > "$U/veynor-0.1.0-x/web/index.html"
run 4 bash "$LIN/veynor-selftest" --quiet >/dev/null; check "a broken web build fails the self-test" [ $? -eq 1 ]

newhome 9
fake timeout 't=$1; shift; exec perl -e "alarm shift; exec @ARGV" "$t" "$@"'
fake bluetoothctl 'exec sleep 30'
start=$(date +%s); run 9 bash "$LIN/veynor-selftest" --quiet >/dev/null; r=$?; took=$(( $(date +%s) - start ))
check "a hung Bluetooth tool cannot freeze the self-test ($took s)" [ "$took" -lt 40 ]
check "...and a missing Bluetooth adapter is only a warning" [ $r -eq 0 ]
fake bluetoothctl 'echo "Controller AA:BB:CC:DD:EE:FF"'
true

newhome 11; printf '#!/bin/sh\n[ "$1" = --sandbox-check ] && exit 1\n' > "$H/.local/bin/veynor-workspace"
run 11 bash "$LIN/veynor-selftest" --quiet >/dev/null; check "windows that cannot start their sandbox fail the self-test (Ubuntu 24.04 bug)" [ $? -eq 1 ]
check "the installer gives Ubuntu's sandbox exemption only to a root-owned copy" bash -c "grep -q 'profile veynor-workspace /usr/local/lib/veynor/' '$HERE/veynor-install.sh' && ! grep -q 'profile .*\\.local' '$HERE/veynor-install.sh'"

echo "── make-default gates"
newhome 5
out=$(run 5 bash "$LIN/veynor-make-default" 2>&1); check "refused without a self-test" grep -q "run veynor-selftest" <<<"$out"
run 5 bash "$LIN/veynor-selftest" --quiet >/dev/null
out=$(run 5 bash "$LIN/veynor-make-default" 2>&1); check "refused before the first Veynor login" grep -q "log into Veynor once" <<<"$out"
check "login choice untouched so far" grep -q "Session=gnome" "$T/acc5/user5"
touch "$LIN/first-login-done"
echo "PASS $(( $(date +%s) - 90000 )) veynor-0.1.0-x" > "$LIN/selftest-result"
out=$(run 5 bash "$LIN/veynor-make-default" 2>&1); check "refused with a self-test older than a day" grep -q "Not yet" <<<"$out"
echo "PASS $(date +%s) veynor-0.0.9-old" > "$LIN/selftest-result"
out=$(run 5 bash "$LIN/veynor-make-default" 2>&1); check "refused with a self-test of another version" grep -q "Not yet" <<<"$out"
NET=down run 5 bash "$LIN/veynor-selftest" --quiet >/dev/null
out=$(run 5 bash "$LIN/veynor-make-default" 2>&1); check "refused after a failed self-test" grep -q "Not yet" <<<"$out"
run 5 bash "$LIN/veynor-selftest" --quiet >/dev/null
VEYNOR_ANSWER=n run 5 bash "$LIN/veynor-make-default" >/dev/null 2>&1
check "answering no changes nothing" grep -q "Session=gnome" "$T/acc5/user5"

echo "── make default, then the way back"
cp "$T/acc5/user5" "$T/before"; echo '[Desktop]
Session=gnome' > "$H/.dmrc"; cp "$H/.dmrc" "$T/dmrc-before"
VEYNOR_ANSWER=y run 5 bash "$LIN/veynor-make-default" >/dev/null 2>&1
check "Veynor becomes the login desktop" grep -q "^Session=xfce" "$T/acc5/user5"
check "other account settings are kept" grep -q "Language=en_US" "$T/acc5/user5"
check ".dmrc points at Veynor" grep -q "Session=xfce" "$H/.dmrc"
run 5 sh "$H/veynor-rescue.sh" >/dev/null 2>&1
check "rescue restores the exact old account file" cmp -s "$T/before" "$T/acc5/user5"
check "rescue restores the old .dmrc" cmp -s "$T/dmrc-before" "$H/.dmrc"
out=$(run 5 sh "$H/veynor-rescue.sh" 2>&1); check "running rescue twice is harmless" grep -q "nothing to undo" <<<"$out"
newhome 6; rm "$T/acc6/user6"; run 6 bash "$LIN/veynor-selftest" --quiet >/dev/null; touch "$LIN/first-login-done"
VEYNOR_ANSWER=y run 6 bash "$LIN/veynor-make-default" >/dev/null 2>&1
check "works when there was no account file" grep -q "Session=xfce" "$T/acc6/user6"
run 6 bash "$LIN/veynor-make-default" --undo >/dev/null 2>&1
check "undo removes the file it created" [ ! -e "$T/acc6/user6" ]
check "undo removes the .dmrc it created" [ ! -e "$H/.dmrc" ]

echo "── login settings readable only with sudo (like real Debian)"
newhome 10; run 10 bash "$LIN/veynor-selftest" --quiet >/dev/null; touch "$LIN/first-login-done"
printf '[org.freedesktop.DisplayManager.AccountsService]\nBackgroundFile=x\n\n[User]\nSession=\nIcon=/home/u/.face\n' > "$T/acc10/user10"
cp "$T/acc10/user10" "$T/acc10-before"; chmod 000 "$T/acc10"
printf '#!/bin/bash\nchmod 700 "%s"; "$@"; r=$?; chmod 000 "%s"; exit $r\n' "$T/acc10" "$T/acc10" > "$B/rootsudo"; chmod +x "$B/rootsudo"
HOME="$H" USER=user10 VEYNOR_ACCOUNTS="$T/acc10" VEYNOR_SUDO=rootsudo VEYNOR_ANSWER=y bash "$LIN/veynor-make-default" >/dev/null 2>&1
chmod 700 "$T/acc10"
check "a root-only account file keeps its other settings" grep -q "Icon=/home/u/.face" "$T/acc10/user10"
check "...and gets Session=xfce" grep -q "^Session=xfce" "$T/acc10/user10"
chmod 000 "$T/acc10"
HOME="$H" USER=user10 VEYNOR_ACCOUNTS="$T/acc10" VEYNOR_SUDO=rootsudo bash "$LIN/veynor-make-default" --undo >/dev/null 2>&1
chmod 700 "$T/acc10"
check "rescue puts the root-only file back exactly (not deleted)" cmp -s "$T/acc10-before" "$T/acc10/user10"

echo "── installer refuses unsafe situations before changing anything"
R="$T/rel"; mkdir -p "$R/files"; cp "$HERE/veynor-install.sh" "$R/"; echo 0.1.0 > "$R/VERSION"; echo x > "$R/files/a"
(cd "$R" && find . -type f ! -name SHA256SUMS | sort | xargs sha256sum > SHA256SUMS)
printf 'ID=debian\nVERSION_ID="13"\nPRETTY_NAME="Debian 13"\n' > "$T/debian"
printf 'ID=fedora\nVERSION_ID="40"\nPRETTY_NAME="Fedora 40"\n' > "$T/fedora"
newhome 7
inst() { HOME="$H" VEYNOR_OS_RELEASE="$T/$1" bash "$R/veynor-install.sh" "${@:2}" </dev/null 2>&1; }
snap() { (cd "$H" && find . | sort); }
before=$(snap)
out=$(FAKE_UID=0 inst debian --check); check "refuses to run as root" grep -q "not root" <<<"$out"
out=$(inst fedora --check); check "refuses a non-Debian system" grep -q "Debian or Ubuntu" <<<"$out"
out=$(NET=down inst debian --check); check "refuses with no internet" grep -q "no internet" <<<"$out"
echo y >> "$R/files/a"; out=$(inst debian --check); check "refuses a damaged download" grep -q "damaged" <<<"$out"
echo x > "$R/files/a"
out=$(inst debian --check); check "--check passes on a good system" grep -q "Checks passed" <<<"$out"
check "--check and every refusal changed nothing" [ "$before" = "$(snap)" ]
out=$(inst debian); check "a real install stops at the question when nobody answers" grep -q "Nothing was changed" <<<"$out"
check "...and changed nothing" [ "$before" = "$(snap)" ]
check "the installer never changes the login desktop itself" bash -c "! grep -q 'Session=xfce\|AccountsService' '$HERE/veynor-install.sh'"

check "every apt call runs without questions" bash -c "! grep 'apt-get' '$HERE/veynor-install.sh' | grep -v 'DEBIAN_FRONTEND=noninteractive' | grep -q ."
check "every apt call waits for the package lock (Ubuntu updates itself on first boot)" bash -c "! grep 'apt-get' '$HERE/veynor-install.sh' | grep -v 'Lock::Timeout' | grep -q ."
echo "── scripts parse"
for f in veynor-install.sh veynor-selftest veynor-make-default build-release.sh; do check "$f syntax" bash -n "$HERE/$f"; done
check "veynor-first-login syntax" sh -n "$HERE/veynor-first-login"
check "veynor-hand-local syntax" sh -n "$ROOT/linux/handtrack/veynor-hand-local"
check "veynor-dock syntax" sh -n "$ROOT/linux/desktop/workspace/veynor-dock"

echo "── first login"
# Overlapping "xfce4-panel -r" calls pop up "Failed to restart the panel", so there must be exactly one.
newhome 11; P="$T/bin11"; REL11="$T/rel11"; mkdir -p "$P" "$REL11" "$H/.config/autostart"; : > "$T/restarts11"
W="$ROOT/linux/desktop/workspace"
cp "$W/veynor-dock" "$W/veynor-fullscreen" "$W/veynor-keys" "$W/veynor-web" "$W/veynor-look" "$LIN/"
printf 'import os, subprocess\nif os.environ.get("VEYNOR_PANEL_RESTART") != "no": subprocess.run(["xfce4-panel", "-r"])\n' > "$REL11/install-launchers.py"
fake11() { printf '#!/bin/bash\n%s\n' "$2" > "$P/$1"; chmod +x "$P/$1"; }
fake11 sleep 'exit 0'
fake11 pgrep 'exit 0'
fake11 dpkg 'exit 1'
fake11 apt-cache 'exit 0'
fake11 notify-send 'exit 0'
fake11 xfce4-panel 'echo "$*" >> "'"$T/restarts11"'"'
fake11 xfconf-query 'case "$*" in *" -s "*) exit 0;; *" -l"*) printf "/panels/panel-1/x\n/panels/panel-2/x\n";; *plugin-ids) printf "Value is an array with 1 items:\n\n5\n";; *plugin-5) echo launcher;; *) exit 1;; esac'
mkdir -p "$H/.local/bin"; printf '#!/bin/sh\necho "$*" >> "%s"\n' "$T/opened11" > "$H/.local/bin/veynor-workspace"; chmod +x "$H/.local/bin/veynor-workspace"
HOME="$H" PATH="$P:$PATH" sh "$HERE/veynor-first-login" "$REL11"; sleep 1
check "a new computer opens Settings once, where the welcome tour starts" [ "$(cat "$T/opened11")" = settings ]
check "first login sets up the dock" grep -q "Dock updated" "$H"/veynor-backups/first-login-*.log
check "first login lets apps use the whole screen" grep -q "whole screen now" "$H"/veynor-backups/first-login-*.log
check "first login restarts the panel exactly once" [ "$(grep -c -- -r "$T/restarts11")" -eq 1 ]
check "first login is marked done" [ -s "$LIN/first-login-done" ]
mkdir -p "$H/.local/share/universal-veynor/webkit/data"; HOME="$H" PATH="$P:$PATH" sh "$HERE/veynor-first-login" "$REL11"; sleep 1
check "an update of a used Veynor opens nothing" [ "$(cat "$T/opened11")" = settings ]
for f in install-launchers.py rollback-launchers.py; do check "$f leaves the restart to first login and uninstall" grep -q VEYNOR_PANEL_RESTART "$W/$f"; done

echo "── windows and locking"
check "Lock turns the camera off, and closed apps let go of their memory" "$REALPY" "$ROOT/linux/desktop/workspace/test_workspace.py"

echo "── workflow AI and background reminders"
check "background reminders: due, Focus, privacy" "$REALPY" "$ROOT/linux/ai/test_alerts.py"
AIB="$ROOT/linux/ai/veynor-ai"; H="$T/homeai"; AI="$H/.local/share/veynor-ai"; mkdir -p "$H" "$T/aibin"
ai() { HOME="$H" PATH="$T/aibin:$PATH" bash "$AIB" "$@"; }
aifake() { printf '#!/bin/bash\n%s\n' "$2" > "$T/aibin/$1"; chmod +x "$T/aibin/$1"; }
aifake curl 'exit 1'; aifake systemctl 'exit 1'
aifake df 'echo h; echo "x x 9 99999999 1% /"'
command -v timeout >/dev/null || aifake timeout 'shift; exec "$@"'
says() { [[ "$(ai status)" == *"$1"* ]]; }
check "status before setup says not installed" says '"installed": false, "model": false, "running": false'
echo "not the real file" > "$T/fake.tgz"
VEYNOR_AI_RUNNER="$T/fake.tgz" ai setup >/dev/null 2>&1; r=$?
check "a file that is not the real AI runner is refused and deleted" [ $r -ne 0 -a ! -e "$AI/runner.tar.gz.part" -a ! -e "$AI/bin" ]
mkdir -p "$AI/bin"; touch "$AI/bin/libggml-cpu-icelake.so" "$AI/bin/libggml-cpu-haswell.so"
printf '#!/bin/bash\n[ ! -e "$(dirname "$0")/libggml-cpu-icelake.so" ] || kill -ILL $$\n' > "$AI/bin/llama-server"; chmod +x "$AI/bin/llama-server"
VEYNOR_AI_MODEL="$T/fake.tgz" ai setup >/dev/null 2>&1; r=$?
check "a file that is not the real model is refused and deleted" [ $r -ne 0 -a ! -e "$AI/model.gguf.part" -a ! -e "$AI/model.gguf" ]
check "processor code that crashes is set aside, the rest stays" [ ! -e "$AI/bin/libggml-cpu-icelake.so" -a -e "$AI/unused/libggml-cpu-icelake.so" -a -e "$AI/bin/libggml-cpu-haswell.so" ]
touch "$AI/model.gguf"
check "status after setup says ready and off" says '"installed": true, "model": true, "running": false'
aifake curl 'exit 0'; aifake systemctl 'case "$*" in *MainPID*) echo 4242;; *) exit 0;; esac'; echo key > "$AI/key"
aifake systemd-run 'exit 0'; aifake seq 'echo 1'
aifake ss 'echo "LISTEN 0 512 127.0.0.1:47654 0.0.0.0:* users:((\"llama-server\",pid=4242,fd=3))"'
check "our own AI runner on the port is used" ai start
aifake ss 'echo "LISTEN 0 512 127.0.0.1:47654 0.0.0.0:*"'
ai start; r=$?; check "another user's program on the AI port never gets the key" [ $r -ne 0 ]
aifake curl 'exit 1'; aifake systemctl 'exit 1'
touch "$H/keep.txt"; ai remove >/dev/null
check "remove deletes only the AI folder" [ ! -e "$AI" -a -e "$H/keep.txt" ]
check "the AI needs a key, listens on this computer only, stays offline and has a 2 GB limit" bash -c 'grep -q -- "--host 127.0.0.1" "$1" && grep -q -- "--api-key-file" "$1" && grep -q -- "--offline" "$1" && grep -q "MemoryMax=2G" "$1" && ! grep -q "0\.0\.0\.0" "$1"' _ "$AIB"
for f in veynor-ai veynor-alerts; do check "$f is in the download and gets installed" bash -c 'grep -q "linux/ai/$1" "$2/build-release.sh" && grep -q "$1" "$2/veynor-install.sh"' _ "$f" "$HERE"; done

check "with no other desktop, the login screen starts Xfce (only then)" bash -c 'grep -A3 "^if \[ -z \"\$OTHER\" \]" "$1" | grep -q "user-session=xfce"' _ "$HERE/veynor-install.sh"

check "the file Settings runs as admin is installed for root only, and the old copy goes" bash -c 'grep -q "sudo install -o root -g root -m 755 .*veynor-password-policy\" /usr/local/lib/veynor/" "$1" && grep -q "rm -f \"\$LIN/veynor-password-policy\"" "$1"' _ "$HERE/veynor-install.sh"

echo "── Half-screen window keys"
K="$T/bin12"; mkdir -p "$K"
# A pretend xfconf: one file with "path value" lines ($STORE), and a log of every change in the order it came.
cat > "$K/xfconf-query" <<'X'
#!/bin/bash
[ -z "${XF_BROKEN:-}" ] || { echo "Failed to init libxfconf: no answer" >&2; exit 1; }
do=read
while [ $# -gt 0 ]; do case "$1" in -p) p=$2; shift;; -s) do=set; v=$2; shift;; -r) do=reset;; -l) do=list;; -c|-t) shift;; esac; shift; done
has() { grep -qF -- "$p " "$STORE"; }
# XF_STOP=3: the third change and everything after it fails.
if [ $do = set ] || [ $do = reset ]; then [ -z "${XF_STOP:-}" ] || [ "$(wc -l < "$STORE.log")" -lt $((XF_STOP - 1)) ] || exit 1; fi
without() { grep -vF -- "$p " "$STORE" > "$STORE.next"; cat "$STORE.next" > "$STORE"; }
case $do in
  list)  [ -s "$STORE" ] || { echo 'Channel "xfce4-keyboard-shortcuts" does not exist.' >&2; exit 1; }
         while read -r path value; do printf '%-45s %s\n' "$path" "$value"; done < "$STORE" ;;
  reset) has || exit 1; without; echo "- $p" >> "$STORE.log" ;;
  set)   without; echo "$p $v" >> "$STORE"; echo "+ $p $v" >> "$STORE.log" ;;
  read)  has && grep -F -- "$p " "$STORE" | cut -d' ' -f2- ;;
esac
X
chmod +x "$K/xfconf-query"
keys() { HOME="$H" XDG_CONFIG_HOME= STORE="$XF" PATH="$K:$PATH" "$SH12" "$ROOT/linux/desktop/workspace/veynor-keys" "$@"; }
N12=0; W=/xfwm4/custom
# Every case has its own home and its own keys. Give the keys Xfce starts with as "key action".
desk() { N12=$((N12 + 1)); H="$T/home12-$N12"; NOTES="$H/.config/veynor"; XF="$T/xf12-$N12"; mkdir -p "$NOTES"; : > "$XF"; : > "$XF.log"; for k in "$@"; do echo "$k" >> "$XF"; done; }
ours() { printf '%s\n' '<Super>Left tile_left_key' '<Super>Right tile_right_key' > "$NOTES/keys"; sed "s|^|$W/|" "$NOTES/keys" >> "$XF"; }
is() { [ "$(grep -F -- "$1 " "$XF" | cut -d' ' -f2-)" = "$2" ]; }   # is <path> <value>, or '' for not there
now12() { sort "$XF"; }
halves() { is "$W/<Super>Left" tile_left_key && is "$W/<Super>Right" tile_right_key && [ "$(grep -cE '^/xfwm4/custom/.* tile_(left|right)_key$' "$XF")" = 2 ]; }
notes() { [ "$(cat "$NOTES/$1" 2>/dev/null)" = "$2" ]; }
PAD=("$W/<Super>KP_Left tile_left_key" "$W/<Super>KP_Right tile_right_key" "$W/<Super>KP_Home tile_up_left_key")
GONE="- $W/<Super>KP_Left
- $W/<Super>KP_Right"
OURS="+ $W/<Super>Left tile_left_key
+ $W/<Super>Right tile_right_key"
for SH12 in sh $(command -v dash); do   # Debian's sh is dash
desk; keys >/dev/null; keys >/dev/null
check "$SH12: Windows key + arrows put a window on half the screen" halves
check "$SH12: running it twice notes each key once" notes keys '<Super>Left tile_left_key
<Super>Right tile_right_key'
STORE="$XF" "$K/xfconf-query" -p "$W/<Super>Right" -s close_window_key; keys --undo >/dev/null
check "$SH12: undo takes only Veynor's own key away" [ "$(now12)" = "$W/<Super>Right close_window_key" ]

desk "${PAD[@]}"; before=$(now12); keys >/dev/null
check "$SH12: a new desktop: only the arrows have the two actions" halves
check "$SH12: other number pad keys stay" is "$W/<Super>KP_Home" tile_up_left_key
check "$SH12: ours are written after the number pad keys are gone" [ "$(cat "$XF.log")" = "$GONE
$OURS" ]
was=$(cat "$XF.log"); keys >/dev/null
check "$SH12: a second run changes nothing" [ "$(cat "$XF.log")" = "$was" ]
check "$SH12: and notes the freed keys once" notes keys-freed '<Super>KP_Left tile_left_key
<Super>KP_Right tile_right_key'
keys --undo >/dev/null
check "$SH12: undo puts everything back exactly" [ "$(now12)" = "$before" -a ! -e "$NOTES/keys" -a ! -e "$NOTES/keys-freed" ]
keys --undo >/dev/null; check "$SH12: a second undo changes nothing" [ "$(now12)" = "$before" ]

desk "${PAD[@]}"; ours; keys >/dev/null
check "$SH12: update from 0.2.9 to 0.8.0: ours go, number pad keys go, ours are written again" [ "$(cat "$XF.log")" = "- $W/<Super>Left
- $W/<Super>Right
$GONE
$OURS" ]
check "$SH12: and both arrows work" halves
was=$(cat "$XF.log"); keys >/dev/null; check "$SH12: only once" [ "$(cat "$XF.log")" = "$was" ]
keys --undo >/dev/null; check "$SH12: undo after an update puts Xfce's keys back" [ "$(now12)" = "$before" ]

r=0
for n in 1 2 3 4 5 6; do
  desk "${PAD[@]}"; ours; XF_STOP=$n keys >/dev/null 2>&1 && r="$n did not stop"
  keys >/dev/null; halves || r="$n: not repaired"
  keys --undo >/dev/null; [ "$(now12)" = "$before" ] || r="$n: undo"
done
check "$SH12: an update that stops at any step is finished by the next run ($r)" [ "$r" = 0 ]
r=0
for n in 1 2 3 4; do
  desk "${PAD[@]}"; keys >/dev/null; : > "$XF.log"; XF_STOP=$n keys --undo >/dev/null 2>&1 && r="$n did not stop"
  keys --undo >/dev/null; [ "$(now12)" = "$before" -a ! -e "$NOTES/keys" -a ! -e "$NOTES/keys-freed" ] || r="$n: not finished"
done
check "$SH12: an undo that stops at any step can be run again ($r)" [ "$r" = 0 ]

OWN="$W/<Primary><Alt>Left tile_left_key"
desk "${PAD[@]}" "$OWN"; keys >/dev/null
check "$SH12: an own key for the same action stays, and nothing on that side changes" [ "$(grep -c ' tile_left_key$' "$XF")" = 2 -a "$(grep -cF "$W/<Super>Left " "$XF")" = 0 ]
check "$SH12: the other side is set as always" [ "$(grep ' tile_right_key$' "$XF")" = "$W/<Super>Right tile_right_key" ]
desk "${PAD[@]}" "$OWN"; ours; keys >/dev/null
check "$SH12: update with an own key: ours makes room for it" [ "$(grep -cF "$W/<Super>Left " "$XF")" = 0 -a "$(grep -cF "$OWN" "$XF")" = 1 -a "$(cat "$NOTES/keys")" = '<Super>Right tile_right_key' ]
desk "${PAD[@]}"; keys >/dev/null; echo "$OWN" >> "$XF"; keys --undo >/dev/null
check "$SH12: undo does not bring back a number pad key that would break an own key" [ "$(grep ' tile_left_key$' "$XF")" = "$OWN" -a "$(grep ' tile_right_key$' "$XF")" = "$W/<Super>KP_Right tile_right_key" ]

desk "${PAD[@]}" "/commands/custom/<Super>Left firefox" "$W/<Super>Right close_window_key"; before2=$(now12); keys >/dev/null
check "$SH12: keys someone already uses stay theirs, the number pad too" [ "$(now12)" = "$before2" -a ! -s "$XF.log" -a ! -e "$NOTES/keys-freed" ]
desk "$W/<Super>KP_Left maximize_window_key"; keys >/dev/null
check "$SH12: a number pad key with another job stays" is "$W/<Super>KP_Left" maximize_window_key
check "$SH12: and the arrow is set" is "$W/<Super>Left" tile_left_key
desk "${PAD[@]}" "$W/<Super>Left tile_left_key"; keys >/dev/null
check "$SH12: Super+Left set by the person is not Veynor's: nothing changes there" [ "$(grep -c ' tile_left_key$' "$XF")" = 2 -a "$(cat "$NOTES/keys")" = '<Super>Right tile_right_key' ]
desk "${PAD[@]}"; ours; before2=$(now12); XF_BROKEN=1 keys >/dev/null 2>&1; r=$?; XF_BROKEN=1 keys --undo >/dev/null 2>&1
check "$SH12: no answer from Xfce changes nothing and forgets nothing" [ $r -ne 0 -a "$(now12)" = "$before2" -a "$(wc -l < "$NOTES/keys" | tr -d ' ')" = 2 ]
done
check "the keys are in the download, set at first login and removed again" bash -c 'grep -q veynor-keys "$1/build-release.sh" && grep -q "veynor-keys\"$" "$1/veynor-first-login" && grep -q "veynor-keys\" --undo" "$1/veynor-install.sh"' _ "$HERE"
# Web links: our browser only when the computer has none, and never instead of one someone chose.
D13=$(mktemp -d); mkdir -p "$D13/bin" "$D13/none"; for c in sh cat grep sed mkdir dirname rm; do ln -s "$(command -v $c)" "$D13/bin/$c"; done
printf '#!/bin/sh\necho "$*" >> "%s/xdg"\n' "$D13" > "$D13/bin/xdg-mime"; chmod 755 "$D13/bin/xdg-mime"
web() { HOME="$D13" XDG_CONFIG_HOME= XDG_DATA_HOME= PATH="$D13/bin" sh "$ROOT/linux/desktop/workspace/veynor-web" "$@"; }
web >/dev/null; web >/dev/null
check "no browser: the globe opens Veynor Browser" bash -c '[ "$(grep -c "^WebBrowser=veynor-browser$" "$1/.config/xfce4/helpers.rc")" = 1 ] && grep -q "browser \"%s\"" "$1/.local/share/xfce4/helpers/veynor-browser.desktop" && grep -q "x-scheme-handler/https" "$1/xdg"' _ "$D13"
ln -s /bin/sh "$D13/bin/firefox"; rm -rf "$D13/.config" "$D13/.local"; web >/dev/null
check "Firefox stays the browser when it is there" [ ! -e "$D13/.config/xfce4/helpers.rc" ]
rm "$D13/bin/firefox"; mkdir -p "$D13/.config/xfce4"; echo WebBrowser=custom-WebBrowser > "$D13/.config/xfce4/helpers.rc"; web >/dev/null
check "a browser chosen in Default Applications stays" [ "$(cat "$D13/.config/xfce4/helpers.rc")" = WebBrowser=custom-WebBrowser ]
rm -rf "$D13/.config"; mkdir -p "$D13/.local/share/applications"; touch "$D13/.local/share/applications/librewolf.desktop"
printf '#!/bin/sh\n[ "$1" = query ] && echo librewolf.desktop || echo "$*" >> "%s/xdg2"\n' "$D13" > "$D13/bin/xdg-mime"; web >/dev/null
check "a default browser we don't know by name stays" [ ! -e "$D13/xdg2" -a ! -e "$D13/.config/xfce4/helpers.rc" ]
rm "$D13/.local/share/applications/librewolf.desktop"; web >/dev/null
check "a default browser that was uninstalled does not block web links" grep -q "x-scheme-handler/https" "$D13/xdg2"
# The look: only over what Xfce starts with, never over someone's own choice, and all of it can be undone.
D14=$(mktemp -d); mkdir -p "$D14/bin" "$D14/.local/share/veynor-linux/look/themes/Veynor-dark/xfwm4" "$D14/.local/share/veynor-linux/look/themes/Veynor-light/xfwm4" "$D14/.local/share/veynor-linux/look/icons/Veynor-dark" "$D14/.local/share/veynor-linux/look/icons/Veynor-light" "$D14/.local/share/veynor-linux/look/icons/hicolor/scalable/apps" "$D14/.local/share/veynor-linux/look/wallpapers" "$D14/set"
L14="$D14/.local/share/veynor-linux"; for t in dark light; do echo 'Inherits=@INHERITS@' > "$L14/look/icons/Veynor-$t/index.theme"; done; echo '<svg/>' > "$L14/look/icons/hicolor/scalable/apps/veynor.svg"; echo x > "$L14/look/wallpapers/veynor-dark.png"; echo x > "$L14/look/wallpapers/veynor-light.png"
cat > "$D14/bin/xfconf-query" <<'X'
#!/bin/sh
# A small stand-in: one file per setting.
while [ $# -gt 0 ]; do case "$1" in -c) c=$2; shift 2;; -p) p=$2; shift 2;; -s) v=$2; s=1; shift 2;; -t) shift 2;; -n) shift;; -r) r=1; shift;; -l) l=1; shift;; *) shift;; esac; done
f="$STORE/$c$(printf %s "$p" | tr / _)"
if [ -n "$l" ]; then for x in "$STORE/$c"_*; do [ -f "$x" ] && sed -n 2p "$x"; done; exit 0; fi
if [ -n "$r" ]; then rm -f "$f"; exit 0; fi
if [ -n "$s" ]; then printf '%s\n%s\n' "$v" "$p" > "$f"; exit 0; fi
[ -f "$f" ] && sed -n 1p "$f"
X
printf '#!/bin/sh\n:\n' > "$D14/bin/fc-list"; printf '#!/bin/sh\ncat "$STORE/../screens" 2>/dev/null\n' > "$D14/bin/xrandr"; printf '#!/bin/sh\nexit 1\n' > "$D14/bin/rsvg-convert"
printf '#!/bin/sh\n[ "$1" = -i ] && shift\nf=$2; /usr/bin/sed "$1" "$f" > "$f.n" && mv "$f.n" "$f"\n' > "$D14/bin/sedi"; chmod 755 "$D14/bin/"*
sed 's/^  sed -i /  sedi -i /' "$ROOT/linux/desktop/workspace/veynor-look" > "$D14/look.sh"
look() { HOME="$D14" XDG_DATA_HOME= STORE="$D14/set" PATH="$D14/bin:$PATH" sh "$D14/look.sh" "$@"; }
xq() { STORE="$D14/set" "$D14/bin/xfconf-query" "$@"; }
W14=/backdrop/screen0/monitorA/workspace0/last-image; M14=/backdrop/screen0/monitorB/workspace0/last-image
xq -c xfwm4 -p /general/theme -s Default; xq -c xfce4-desktop -p $W14 -s /usr/share/backgrounds/xfce/xfce-shapes.svg; xq -c xfce4-desktop -p $M14 -s /home/me/dog.png
look >/dev/null; look >/dev/null
check "the look turns on: theme, icons and wallpaper" [ "$(xq -c xsettings -p /Net/ThemeName) $(xq -c xfwm4 -p /general/theme) $(xq -c xsettings -p /Net/IconThemeName) $(basename "$(xq -c xfce4-desktop -p $W14)")" = "Veynor-dark Veynor-dark Veynor-dark veynor-dark.png" ]
check "someone's own wallpaper stays" [ "$(xq -c xfce4-desktop -p $M14)" = /home/me/dog.png ]
look light >/dev/null
check "Settings switches the desktop to light" [ "$(xq -c xfwm4 -p /general/theme) $(basename "$(xq -c xfce4-desktop -p $W14)")" = "Veynor-light veynor-light.png" ]
look --undo >/dev/null
check "undo puts back what was there" [ "$(xq -c xfwm4 -p /general/theme)|$(xq -c xsettings -p /Net/ThemeName)|$(xq -c xfce4-desktop -p $W14)" = "Default||/usr/share/backgrounds/xfce/xfce-shapes.svg" ]
look dark >/dev/null
check "turned off stays off" [ "$(xq -c xfwm4 -p /general/theme)" = Default ]
xq -c xsettings -p /Net/ThemeName -s Arc-Dark; look >/dev/null
check "a theme someone chose stays" [ "$(xq -c xsettings -p /Net/ThemeName)" = Arc-Dark ]
look --undo >/dev/null; rm -f "$D14/set/"*; printf '#!/bin/sh\necho Inter\n' > "$D14/bin/fc-list"
xq -c xfwm4 -p /general/title_font -s "Comic Neue 11"; look >/dev/null
check "a title font someone chose stays" [ "$(xq -c xfwm4 -p /general/title_font)|$(xq -c xsettings -p /Gtk/FontName)" = "Comic Neue 11|Inter 10" ]
xq -c xsettings -p /Gtk/FontName -s "Lato 12"; xq -c xfce4-panel -p /panels/panel-2/size -s 48; look >/dev/null
check "an update does not resize a dock someone set back" [ "$(xq -c xfce4-panel -p /panels/panel-2/size)" = 48 ]
printf '#!/bin/sh\nexit 1\n' > "$D14/bin/off"; mv "$D14/bin/xfconf-query" "$D14/bin/on"; mv "$D14/bin/off" "$D14/bin/xfconf-query"; chmod 755 "$D14/bin/xfconf-query"
look --undo >/dev/null; mv "$D14/bin/on" "$D14/bin/xfconf-query"
check "undo without a desktop keeps its notes and files" [ -s "$L14/look-before" -a -d "$D14/.local/share/themes/Veynor-dark" ]
look --undo >/dev/null
check "undo leaves a font changed later, and puts back the rest" [ "$(xq -c xsettings -p /Gtk/FontName)|$(xq -c xfce4-panel -p /panels/panel-1/size)|$(xq -c xfwm4 -p /general/button_layout)|$([ -e "$L14/look-before" ] && echo left)" = "Lato 12|||" ]
# Debian's own defaults name screens that do not exist. The real one has no entry yet.
debian14() { look --undo >/dev/null; rm -f "$D14/set/"* "$L14/look-before" "$L14/look-after"; for m in 0 1; do xq -c xfce4-desktop -p /backdrop/screen0/monitor$m/last-image -s /usr/share/images/desktop-base/default; done
  printf 'Screen 0: minimum 320 x 200\nVirtual-1 connected primary 1280x800+0+0\n   1280x800 60.00*+\nHDMI-1 disconnected (normal)\n' > "$D14/screens"; }
V14=/backdrop/screen0/monitorVirtual-1/workspace0/last-image
pic() { xq -c xfce4-desktop -p "$1"; }
debian14; look >/dev/null; look >/dev/null
check "Debian: the wallpaper reaches the screen that is really connected" [ "$(basename "$(pic $V14)") $(basename "$(pic /backdrop/screen0/monitor0/last-image)")" = "veynor-dark.png veynor-dark.png" ]
check "...each screen once, and none that is not connected" [ "$(grep -c "monitorVirtual-1" "$L14/look-before")$(grep -c HDMI "$L14/look-before")" = 10 ]
look light >/dev/null; check "...and Settings switches it to light" [ "$(basename "$(pic $V14)")" = veynor-light.png ]
look --undo >/dev/null
check "...undo leaves that screen without an entry again, and Debian's own picture back" [ "$(pic $V14)|$(pic /backdrop/screen0/monitor0/last-image)|$(pic /backdrop/screen0/monitor1/last-image)" = "|/usr/share/images/desktop-base/default|/usr/share/images/desktop-base/default" ]
debian14; xq -c xfce4-desktop -p $V14 -s /home/me/dog.png; look >/dev/null; look light >/dev/null
check "Debian: someone's own picture on the real screen stays" [ "$(pic $V14)" = /home/me/dog.png ]
look --undo >/dev/null; check "...also after undo" [ "$(pic $V14)" = /home/me/dog.png ]
rm -f "$D14/screens"
check "the look is in the download, set at first login and removed again" bash -c 'grep -q "linux-look.vey" "$1/build-release.sh" && grep -q "veynor-look\"" "$1/veynor-first-login" && grep -q "veynor-look\" --undo" "$1/veynor-install.sh"' _ "$HERE"
check "the browser setup is in the download, set at first login and removed again" bash -c 'grep -q veynor-web "$1/build-release.sh" && grep -q "veynor-web\"$" "$1/veynor-first-login" && grep -q "veynor-web\" --undo" "$1/veynor-install.sh"' _ "$HERE"

echo "── night light: installed for everyone, and gone again with normal colours"
newhome 15; R15="$T/rel15"; LOG15="$T/calls15"; mkdir -p "$R15/files/web" "$R15/files/look/icons/hicolor/scalable/apps" "$T/bin15"
cp "$HERE/veynor-install.sh" "$R15/"; echo 0.1.0 > "$R15/VERSION"; echo x > "$R15/files/look/icons/hicolor/scalable/apps/veynor.svg"
for f in serve.py vhand vhand-send veynor-workspace veynor-dock veynor-fullscreen veynor-keys veynor-web veynor-look veynor-hand-local veynor-first-login veynor-selftest veynor-make-default veynor-ai veynor-alerts rollback-launchers.py; do printf '#!/bin/sh\nexit 0\n' > "$R15/files/$f"; done
printf '#!/bin/sh\necho "nightlight $*" >> "%s"\n' "$LOG15" > "$R15/files/veynor-nightlight"
printf '#!/bin/sh\necho "systemctl $*" >> "%s"\n' "$LOG15" > "$T/bin15/systemctl"
printf '#!/bin/sh\nexit 1\n' > "$T/bin15/rsvg-convert"; printf '#!/bin/sh\nexit 1\n' > "$T/bin15/pgrep"; chmod +x "$T/bin15/"*
inst15() { HOME="$H" USER=user15 PATH="$T/bin15:$PATH" VEYNOR_OS_RELEASE="$T/debian" bash "$R15/veynor-install.sh" "$@" </dev/null; }
UNIT15="$H/.config/systemd/user/veynor-nightlight.service"; AUTO15="$H/.config/autostart/veynor-nightlight.desktop"
inst15 --user-files > "$T/out15" 2>&1; check "--user-files (the USB image) finishes" grep -q "is set up for user15" "$T/out15"
check "...with the program, its service and its start at login" [ -x "$LIN/veynor-nightlight" -a -f "$UNIT15" -a -f "$AUTO15" ]
check "the service gives normal colours back however it ends, and starts again after a crash" bash -c 'grep -qx "ExecStopPost=-$2/veynor-nightlight reset" "$1" && grep -qx "Restart=on-failure" "$1" && grep -qx "Type=notify" "$1" && grep -qx "ExecReload=/bin/kill -HUP \$MAINPID" "$1"' _ "$UNIT15" "$LIN"
check "it starts at login only in Xfce, and only through its own check" bash -c 'grep -qx "OnlyShowIn=XFCE;" "$1" && grep -qx "Exec=$2/veynor-nightlight login" "$1"' _ "$AUTO15" "$LIN"
check "nothing turns it on by itself" bash -c '! grep -Eq "systemctl.* (start|enable|restart) " "$1" && [ ! -e "$2/.config/veynor/night-light.json" ]' _ "$LOG15" "$H"
echo '{"mode":"on"}' > "$H/.config/veynor/night-light.json"; inst15 --user-files >/dev/null 2>&1
check "an update keeps the setting" grep -q '"on"' "$H/.config/veynor/night-light.json"
mkdir -p "$R15/files/look/wallpapers"; echo '<svg/>' > "$R15/files/look/wallpapers/veynor-dark.svg"; echo '<svg/>' > "$R15/files/look/wallpapers/veynor-light.svg"
printf '#!/bin/sh\nwhile [ $# -gt 0 ]; do [ "$1" = -o ] && echo png > "$2"; shift; done\n' > "$T/bin15/rsvg-convert"; inst15 --user-files >/dev/null 2>&1
check "the wallpaper pictures are there before the first login" [ -s "$LIN/look/wallpapers/veynor-dark.png" -a -s "$LIN/look/wallpapers/veynor-light.png" -a ! -e "$LIN/look.new" ]
printf '#!/bin/sh\nexit 1\n' > "$T/bin15/rsvg-convert"
: > "$LOG15"; inst15 --uninstall > "$T/out15" 2>&1
check "uninstall stops it first, then puts normal colours back" [ "$(grep -n "stop veynor-nightlight.service\|nightlight reset" "$LOG15" | cut -d: -f2- | tr '\n' '|')" = "systemctl --user stop veynor-nightlight.service|nightlight reset|" ]
check "...and removes all three files" [ ! -e "$LIN/veynor-nightlight" -a ! -e "$UNIT15" -a ! -e "$AUTO15" ]
inst15 --uninstall > "$T/out15" 2>&1; check "uninstalling twice is harmless" grep -q "^Done" "$T/out15"
check "the night light is in the download" grep -q 'veynor-nightlight" "$F/"' "$HERE/build-release.sh"

echo "── Xfce Wayland is not a way back"
newhome 8; rm "$T/xs8/gnome.desktop"; mkdir -p "$T/ws8"; touch "$T/ws8/xfce-wayland.desktop"
fake systemctl 'case "$*" in *getty*) echo masked;; *) echo enabled;; esac'
HOME="$H" USER=user8 VEYNOR_XSESSIONS="$T/xs8" VEYNOR_WSESSIONS="$T/ws8" bash "$LIN/veynor-selftest" --quiet >/dev/null
check "only Xfce sessions and no console: self-test fails" [ $? -eq 1 ]
fake systemctl 'echo enabled'

echo; echo "$PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
