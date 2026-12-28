#!/bin/bash
# Veynor OS installer for Debian 12/13 and Ubuntu 22.04 or newer (64-bit PC).
#
#   bash veynor-install.sh              install or update (asks before changing anything)
#   bash veynor-install.sh --webcam     also set up webcam hand tracking without asking
#   bash veynor-install.sh --ai         also set up the on-device AI for workflows without asking
#   bash veynor-install.sh --check      only run the safety checks; change nothing
#   bash veynor-install.sh --uninstall  put the computer's desktop back (your files stay)
#
# Safety: installing never changes which desktop you get at login. After installing, log into
# Veynor once, run `veynor-selftest` in its terminal, and only then `veynor-make-default`.
# Way back at any time: `veynor-make-default --undo`, or from a text console `sh ~/veynor-rescue.sh`.
#
# Run it as your normal user from the unpacked download, not as root. It asks for your password
# once (sudo) to install Debian/Ubuntu packages. Nothing on the disk is wiped: Veynor installs
# next to what is there, and you pick "Xfce Session" on the login screen to use it.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
FILES="$HERE/files"
VER=$(cat "$HERE/VERSION" 2>/dev/null || echo dev)
U="$HOME/.local/share/universal-veynor"
REL="$HOME/.local/share/veynor-release/$VER"
LIN="$HOME/.local/share/veynor-linux"
HAND="$HOME/.local/share/veynor-hand"
CFG="$HOME/.config"
TS=$(date +%Y%m%d-%H%M%S)
BK="$HOME/veynor-backups/install-$TS"
WEBCAM=ask
AI=ask
CHECK_ONLY=no
USER_ONLY=no
OSR=${VEYNOR_OS_RELEASE:-/etc/os-release}
say() { printf '\n\033[1m%s\033[0m\n' "$*"; }
die() { printf '\nVeynor install stopped: %s\nNothing else was changed.\n' "$*" >&2; exit 1; }
ask() { local a; read -r -p "$1 [y/N] " a </dev/tty || a=n; [[ "$a" =~ ^[Yy] ]]; }

case "${1:-}" in
  '') ;;
  --webcam) WEBCAM=yes ;;
  --ai) AI=yes ;;
  --check) CHECK_ONLY=yes ;;
  # Used by the Veynor USB image (linux/image), where the packages are already in the system.
  # It only fills in this user's home folder: no internet, no password, no questions.
  --user-files) USER_ONLY=yes; WEBCAM=no; AI=no ;;
  --uninstall)
    say "Removing Veynor from this desktop (your files, notes and settings stay)."
    [ -x "$LIN/veynor-make-default" ] && bash "$LIN/veynor-make-default" --undo || true
    LAST=$(ls -d "$HOME"/veynor-backups/install-* 2>/dev/null | sort | tail -1 || true)
    [ -n "$LAST" ] && [ -f "$LAST/old-current" ] && ln -sfn "$(cat "$LAST/old-current")" "$U/current" || true
    rm -f "$CFG/autostart/veynor-first-login.desktop" "$CFG/veynor/host-mode"
    if [ -f /etc/apparmor.d/veynor-workspace ]; then
      sudo apparmor_parser -R /etc/apparmor.d/veynor-workspace 2>/dev/null || true
      sudo rm -f /etc/apparmor.d/veynor-workspace
    fi
    sudo rm -f /usr/local/lib/veynor/veynor-password-policy
    # Background reminders, and the on-device AI (about 0.9 GB) if it was set up.
    [ -x "$LIN/veynor-alerts" ] && "$LIN/veynor-alerts" clear || true
    rm -f "$CFG/autostart/veynor-alerts.desktop"
    if [ -d "$HOME/.local/share/veynor-ai" ] && [ -x "$LIN/veynor-ai" ]; then bash "$LIN/veynor-ai" remove || true; fi
    # Night light: stop it, normal screen colours, then its three files.
    if [ -x "$LIN/veynor-nightlight" ]; then
      systemctl --user stop veynor-nightlight.service 2>/dev/null || true
      "$LIN/veynor-nightlight" reset || true
    fi
    rm -f "$CFG/autostart/veynor-nightlight.desktop" "$CFG/systemd/user/veynor-nightlight.service" "$LIN/veynor-nightlight"
    systemctl --user daemon-reload 2>/dev/null || true
    export VEYNOR_PANEL_RESTART=no   # several panel changes, one restart at the end
    [ -x "$LIN/veynor-dock" ] && sh "$LIN/veynor-dock" --undo || true
    [ -x "$LIN/veynor-fullscreen" ] && sh "$LIN/veynor-fullscreen" --undo || true
    [ -x "$LIN/veynor-keys" ] && sh "$LIN/veynor-keys" --undo || true
    [ -x "$LIN/veynor-web" ] && sh "$LIN/veynor-web" --undo || true
    [ -x "$LIN/veynor-look" ] && sh "$LIN/veynor-look" --undo || true
    L=$(ls -d "$HOME"/veynor-backups/launchers-* 2>/dev/null | sort | tail -1 || true)
    [ -n "$L" ] && [ -f "$REL/rollback-launchers.py" ] && python3 "$REL/rollback-launchers.py" "$L" || true
    if pgrep -u "$(id -u)" -x xfce4-panel >/dev/null; then xfce4-panel -r || true; fi
    echo "Done. Debian/Ubuntu packages (Xfce, NetworkManager, BlueZ...) were left installed."
    exit 0 ;;
  *) echo "Usage: bash veynor-install.sh [--webcam | --ai | --check | --uninstall]"; exit 2 ;;
esac

# ── 1. Checks: nothing changes until these pass ──
[ "$(id -u)" -ne 0 ] || die "run it as your normal user, not root (it uses sudo when needed)."
[ "$(uname -m)" = x86_64 ] || die "Veynor needs a 64-bit Intel or AMD PC (this is $(uname -m))."
[ -f "$OSR" ] || die "this does not look like Debian or Ubuntu."
. "$OSR"
case "${ID:-} ${ID_LIKE:-}" in
  *debian*|*ubuntu*) ;;
  *) die "Veynor installs on Debian or Ubuntu (this is ${PRETTY_NAME:-unknown})." ;;
esac
SUPPORTED=no
case "$ID" in
  debian) [[ "${VERSION_ID:-0}" =~ ^(12|13)$ ]] && SUPPORTED=yes ;;
  ubuntu) [ "${VERSION_ID%%.*}" -ge 22 ] 2>/dev/null && SUPPORTED=yes ;;
esac
if [ "$USER_ONLY" = no ]; then
command -v sudo >/dev/null || die "sudo is missing. As root run: apt install sudo && adduser $USER sudo, then log in again."
(cd "$HERE" && sha256sum -c --quiet SHA256SUMS) || die "the download is damaged (checksums do not match). Download it again."
# Connection test before touching anything: packages come from the internet.
getent hosts deb.debian.org >/dev/null 2>&1 || getent hosts archive.ubuntu.com >/dev/null 2>&1 ||
  die "no internet (names do not resolve). Connect to Wi-Fi or a cable first."
curl -fsS -o /dev/null --max-time 15 https://deb.debian.org/ 2>/dev/null ||
  curl -fsS -o /dev/null --max-time 15 https://archive.ubuntu.com/ 2>/dev/null ||
  die "secure websites do not load. Check the internet connection (or a captive Wi-Fi login page)."
ROOT_FREE=$(df -Pk / | awk 'NR==2 {print $4}')
HOME_FREE=$(df -Pk "$HOME" | awk 'NR==2 {print $4}')
[ "$ROOT_FREE" -gt 3145728 ] || die "less than 3 GB free on the system disk; packages would not fit."
[ "$HOME_FREE" -gt 1048576 ] || die "less than 1 GB free in your home folder."
# A way back must exist before we add anything: the desktop you use now stays on the login screen.
OTHER=$(ls /usr/share/xsessions/*.desktop /usr/share/wayland-sessions/*.desktop 2>/dev/null | grep -v '/xfce[^/]*\.desktop$' | head -1 || true)
if [ "$CHECK_ONLY" = yes ]; then
  echo "Checks passed: ${PRETTY_NAME}, internet OK, disk space OK, sudo present."
  [ -n "$OTHER" ] && echo "Your current desktop stays available: $(basename "$OTHER" .desktop)" ||
    echo "No other desktop found; a text console login stays available as the way back."
  echo "Nothing was changed."
  exit 0
fi

say "Veynor OS $VER installer"
cat <<EOF
This will:
  • install the Xfce desktop, NetworkManager (Wi-Fi), BlueZ (Bluetooth), the Software store
    and what Veynor needs, from ${PRETTY_NAME}'s own package servers
  • install Veynor (apps, Settings, Smart Search, dock with pinned apps and open windows)
    into your home folder, backing up anything it replaces to ~/veynor-backups
  • NOT erase your disk, files or other desktops. Undo with: bash veynor-install.sh --uninstall
EOF
[ "$SUPPORTED" = yes ] || echo "  ! ${PRETTY_NAME} is not tested. Debian 12/13 and Ubuntu 22.04+ are."
ask "Continue?" || { echo "Nothing was changed."; exit 0; }
if [ "$WEBCAM" = ask ]; then
  echo
  echo "Webcam hand tracking lets you point and pinch to click. The camera stays off until you"
  echo "turn on Gesture Control, and the video never leaves this computer. It downloads ~150 MB."
  ask "Set up webcam hand tracking?" && WEBCAM=yes || WEBCAM=no
fi

if [ "$AI" = ask ] && [ -f "$HOME/.local/share/veynor-ai/model.gguf" ]; then
  AI=no   # an update keeps the one you already have
elif [ "$AI" = ask ]; then
  echo
  echo "Workflow AI turns a goal into steps you check before they run. It is free and works only on"
  echo "this computer. It is a 0.8 GB download, and you can add or delete it later"
  echo "in Settings. The model is Llama 3.2 by Meta, under Meta's own licence."
  ask "Set up workflow AI?" && AI=yes || AI=no
fi

# ── 2. Packages (sudo asks for your password here) ──
say "Installing packages (enter your password if asked)"
sudo DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=600 update
NEED=(xfce4 xfce4-terminal thunar xfce4-appfinder xfce4-notifyd network-manager bluez lxpolkit
      python3 python3-gi gir1.2-gtk-3.0 gir1.2-webkit2-4.1 librsvg2-bin curl xdg-utils
      flatpak gnome-software libglib2.0-bin libgomp1
      cups cups-client cups-ipp-utils cups-filters cups-pk-helper avahi-daemon libnss-mdns ipp-usb)
HAD_BROWSED=$(dpkg-query -W -f='${Status}' cups-browsed 2>/dev/null | grep -c "ok installed" || true)
sudo DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=600 install -y "${NEED[@]}" || die "the packages could not be installed (see the messages above)."
# The printing packages can bring a helper that adds every printer on the network by itself, also a stranger's.
# You add printers in Settings. A computer that already had the helper keeps it as it was.
if [ "$HAD_BROWSED" = 0 ] && systemctl list-unit-files cups-browsed.service 2>/dev/null | grep -q cups-browsed; then
  sudo systemctl disable --now cups-browsed >/dev/null 2>&1 || echo "  (could not turn off cups-browsed: printers may show up by themselves)"
fi
# Nice to have: each may be missing on older releases, so one failure does not stop the install.
for p in xfce4-docklike-plugin xfce4-pulseaudio-plugin pavucontrol gnome-software-plugin-flatpak \
         wireplumber pulseaudio-utils network-manager-gnome fonts-inter; do
  sudo DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=600 install -y "$p" >/dev/null 2>&1 || echo "  (skipped $p: not available here)"
done
[ "$ID" = debian ] && { sudo DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=600 install -y firefox-esr >/dev/null 2>&1 || true; }
if ! systemctl list-unit-files display-manager.service 2>/dev/null | grep -q display-manager; then
  sudo DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=600 install -y lightdm lightdm-gtk-greeter || die "no login screen could be installed."
fi
# With no other desktop (Ubuntu Server, say), LightDM still looks for its usual default ("ubuntu"),
# finds nothing and refuses every login. Xfce is the only desktop there is, so make it the default.
if [ -z "$OTHER" ] && [ -d /etc/lightdm ]; then
  sudo install -d -m 755 /etc/lightdm/lightdm.conf.d
  printf '# Veynor: Xfce is the only desktop on this computer.\n[Seat:*]\nuser-session=xfce\n' | sudo tee /etc/lightdm/lightdm.conf.d/60-veynor-session.conf >/dev/null
fi
# Wi-Fi in Settings goes through NetworkManager: make sure it manages the Wi-Fi adapter.
sudo systemctl enable --now NetworkManager >/dev/null 2>&1 || true
sudo systemctl enable --now bluetooth >/dev/null 2>&1 || true
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo >/dev/null 2>&1 || true

fi   # end of the steps --user-files skips

# ── 3. Veynor files (backed up first) ──
say "Installing Veynor"
umask 022
mkdir -p "$BK" "$U" "$REL" "$LIN" "$HOME/.local/bin" "$CFG/autostart" "$CFG/veynor"
if [ -L "$U/current" ]; then readlink "$U/current" > "$BK/old-current"; fi
for f in vhand vhand-send veynor-workspace; do
  [ -f "$HOME/.local/bin/$f" ] && cp -p "$HOME/.local/bin/$f" "$BK/" || true
done
NEW="veynor-$VER-$TS"
mkdir -p "$U/$NEW"
cp -a "$FILES/web" "$U/$NEW/web"
install -m 644 "$FILES/serve.py" "$U/$NEW/serve.py"
ln -sfn "$NEW" "$U/current"
cp -a "$FILES/." "$REL/"
rm -rf "$REL/web"
install -m 755 "$FILES/vhand" "$HOME/.local/bin/vhand"
install -m 755 "$FILES/vhand-send" "$HOME/.local/bin/vhand-send"
install -m 755 "$FILES/veynor-workspace" "$HOME/.local/bin/veynor-workspace"
# Ubuntu 24.04+ blocks user namespaces, which WebKit's sandbox needs, unless an AppArmor profile
# names the program (Ubuntu does the same for its own WebKit browser). The profile names a
# root-owned copy, so nothing running as you can borrow it; the sandbox itself stays on.
if [ "$USER_ONLY" = no ] && [ "$(cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns 2>/dev/null)" = 1 ]; then
  sudo install -d -m 755 /usr/local/lib/veynor
  sudo install -m 755 -o root -g root "$FILES/veynor-workspace" /usr/local/lib/veynor/veynor-workspace
  sudo tee /etc/apparmor.d/veynor-workspace >/dev/null <<'AA'
# Veynor OS: lets the Veynor window host start WebKit's sandbox (like Ubuntu's epiphany profile).
abi <abi/4.0>,
include <tunables/global>

profile veynor-workspace /usr/local/lib/veynor/veynor-workspace flags=(unconfined) {
  userns,

  include if exists <local/veynor-workspace>
}
AA
  sudo apparmor_parser -r /etc/apparmor.d/veynor-workspace || die "the AppArmor profile for Veynor windows could not be loaded."
  WRAP='#!/bin/sh
# Runs the root-owned Veynor window host that AppArmor lets use WebKit'"'"'s sandbox.
exec /usr/local/lib/veynor/veynor-workspace "$@"'
  printf '%s\n' "$WRAP" > "$HOME/.local/bin/veynor-workspace"
  chmod 755 "$HOME/.local/bin/veynor-workspace"
  printf '%s\n' "$WRAP" > "$REL/veynor-workspace"   # install-launchers.py copies this one
fi
for f in veynor-dock veynor-fullscreen veynor-keys veynor-web veynor-look veynor-hand-local veynor-first-login veynor-selftest veynor-make-default veynor-ai veynor-alerts veynor-nightlight; do
  install -m 755 "$FILES/$f" "$LIN/$f"
done
# Settings runs this one as admin, so it lives where only an admin can change it (not in your home folder).
if [ "$USER_ONLY" = no ]; then
  sudo install -d -o root -g root -m 755 /usr/local/lib/veynor
  sudo install -o root -g root -m 755 "$FILES/veynor-password-policy" /usr/local/lib/veynor/veynor-password-policy
fi
rm -f "$LIN/veynor-password-policy"
ln -sfn "$LIN/veynor-selftest" "$HOME/.local/bin/veynor-selftest"
ln -sfn "$LIN/veynor-make-default" "$HOME/.local/bin/veynor-make-default"
# The wallpaper pictures are made here, before anybody logs in. After an update the desktop looks for the picture at once;
# when it is not there yet, the background stays black until the next login.
rm -rf "$LIN/look.new"; cp -R "$FILES/look" "$LIN/look.new"
for w in dark light; do
  rsvg-convert -w 2560 -h 1440 "$LIN/look.new/wallpapers/veynor-$w.svg" -o "$LIN/look.new/wallpapers/veynor-$w.png" 2>/dev/null || rm -f "$LIN/look.new/wallpapers/veynor-$w.png"
done
rm -rf "$LIN/look"; mv "$LIN/look.new" "$LIN/look"
# The way back, short enough to type on a text console (Ctrl+Alt+F3) if the screen ever breaks.
cat > "$HOME/veynor-rescue.sh" <<'EOF'
#!/bin/sh
# Veynor rescue: puts back the login desktop you had before veynor-make-default. Your files stay.
# From a text console: press Ctrl+Alt+F3, log in, type: sh ~/veynor-rescue.sh  then: sudo reboot
bash "$HOME/.local/share/veynor-linux/veynor-make-default" --undo
EOF
chmod 755 "$HOME/veynor-rescue.sh"
MARK="$FILES/look/icons/hicolor/scalable/apps/veynor.svg"   # the red V, like the other icons in the dock
rsvg-convert -w 256 -h 256 "$MARK" -o "$LIN/mark.png" 2>/dev/null || cp "$MARK" "$LIN/mark.png"
echo local > "$CFG/veynor/host-mode"

# Gesture link on this PC: tracker and daemon both on 127.0.0.1, signed with a fresh key.
mkdir -p "$CFG/veynor-hand"
chmod 700 "$CFG/veynor-hand"
if [ ! -s "$CFG/veynor-hand/link.key" ]; then
  (umask 077; head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$CFG/veynor-hand/link.key")
fi
[ -f "$CFG/veynor-hand/settings.json" ] && cp -p "$CFG/veynor-hand/settings.json" "$BK/hand-settings.json"
python3 - "$CFG/veynor-hand/settings.json" <<'PY'
import json, sys, os
p = sys.argv[1]
try:
    s = json.load(open(p))
except (OSError, ValueError):
    s = {}
s.update(link_sender='127.0.0.1', link_listen='127.0.0.1:5005')
fd = os.open(p, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
with os.fdopen(fd, 'w') as f:
    json.dump(s, f, indent=1)
PY

# Xfce starts with the normal two panels (no "which layout?" question), then the first login
# adds the Veynor menu, dock and full-screen apps once.
XP="$CFG/xfce4/xfconf/xfce-perchannel-xml/xfce4-panel.xml"
if [ ! -f "$XP" ] && [ -f /etc/xdg/xfce4/panel/default.xml ]; then
  mkdir -p "$(dirname "$XP")"
  cp /etc/xdg/xfce4/panel/default.xml "$XP"
fi
cat > "$CFG/autostart/veynor-first-login.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Veynor first-login setup
Exec=/bin/sh $LIN/veynor-first-login $REL
OnlyShowIn=XFCE;
NoDisplay=true
EOF

# Night light (Settings, Display & power): warmer screen colours. The service runs only while it is on. However it ends,
# systemd runs "reset" after it, which gives the screen its normal colours back.
mkdir -p "$CFG/systemd/user"
cat > "$CFG/systemd/user/veynor-nightlight.service" <<EOF
[Unit]
Description=Veynor night light
StartLimitIntervalSec=60
StartLimitBurst=5

[Service]
Type=notify
ExecStart=$LIN/veynor-nightlight run
ExecReload=/bin/kill -HUP \$MAINPID
ExecStopPost=-$LIN/veynor-nightlight reset
Restart=on-failure
RestartSec=2
TimeoutStopSec=15
Nice=10
EOF
cat > "$CFG/autostart/veynor-nightlight.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Veynor night light
Exec=$LIN/veynor-nightlight login
OnlyShowIn=XFCE;
NoDisplay=true
EOF
# An update while it is on: go on with the new version. Fails quietly when nothing runs yet, which is fine.
{ systemctl --user daemon-reload && systemctl --user try-restart veynor-nightlight.service; } >/dev/null 2>&1 || true

# Reminders and timers with every window closed: look once at login for what came due meanwhile.
cat > "$CFG/autostart/veynor-alerts.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Veynor reminders
Exec=$LIN/veynor-alerts next
OnlyShowIn=XFCE;
NoDisplay=true
EOF

[ "$USER_ONLY" = no ] || { echo "Veynor OS $VER is set up for $USER."; exit 0; }

# ── 4. Webcam hand tracking (optional) ──
if [ "$WEBCAM" = yes ]; then
  say "Setting up webcam hand tracking"
  sudo DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=600 install -y python3-venv libgl1 >/dev/null || true
  mkdir -p "$HAND"
  install -m 644 "$FILES/tracker.py" "$HAND/tracker.py"
  PYMINOR=$(python3 -c 'import sys; print(sys.version_info.minor)')
  ok=no
  if [ "$PYMINOR" -le 12 ]; then
    python3 -m venv "$HAND/venv" && "$HAND/venv/bin/pip" install --quiet "mediapipe==0.10.21" && ok=yes
  else
    # MediaPipe has no build for this Python yet: fetch a private Python 3.12 with uv.
    python3 -m venv "$HAND/uv" && "$HAND/uv/bin/pip" install --quiet uv \
      && "$HAND/uv/bin/uv" venv -q -p 3.12 --python-preference only-managed "$HAND/venv" \
      && "$HAND/uv/bin/uv" pip install -q --python "$HAND/venv/bin/python" "mediapipe==0.10.21" && ok=yes
  fi
  if [ "$ok" = yes ] && "$HAND/venv/bin/python" -c "import mediapipe, cv2" 2>/dev/null; then
    echo "Webcam tracking ready. Turn it on in Gesture Control."
  else
    echo "Webcam tracking could not be set up (the rest of Veynor is fine). Try later: bash veynor-install.sh --webcam"
  fi
fi

# ── 5. Workflow AI (optional) ──
if [ "$AI" = yes ]; then
  say "Setting up workflow AI"
  bash "$LIN/veynor-ai" setup || echo "Workflow AI could not be set up (the rest of Veynor is fine). Try later in Settings, Connected services."
fi

say "Checking the install"
PATH="$HOME/.local/bin:$PATH" bash "$LIN/veynor-selftest" || true
say "Veynor OS $VER is installed. Your login desktop has NOT been changed."
cat <<EOF
Try it first:
  1. Log out. On the login screen pick "Xfce Session" (session menu, often a gear icon), log in.
  2. Veynor sets up its dock and menu (a few seconds). Try Wi-Fi, Bluetooth, apps.
  3. In Veynor's terminal run:  veynor-selftest
  4. If it passes and you like it:  veynor-make-default
Way back at any time:  veynor-make-default --undo
If the screen ever breaks:  Ctrl+Alt+F3, log in, type  sh ~/veynor-rescue.sh  then  sudo reboot
Remove Veynor:  bash veynor-install.sh --uninstall      Backups: $BK
EOF
