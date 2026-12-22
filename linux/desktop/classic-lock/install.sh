#!/bin/bash
set -euo pipefail
[[ $(uname -s) == Linux && $EUID != 0 ]] || { echo 'Run as your Veynor guest user.' >&2; exit 1; }
. /etc/os-release
[[ $ID == debian && $VERSION_ID == 13 && ${XDG_CURRENT_DESKTOP^^} == *XFCE* ]] || { echo 'Expected the Debian 13 XFCE guest.' >&2; exit 1; }
systemctl is-active --quiet lightdm
dpkg-query -W -f='${db:Status-Status}' lightdm-gtk-greeter | grep -qx installed
base=$(cd -- "$(dirname -- "$0")" && pwd)
conf=/etc/lightdm/lightdm-gtk-greeter.conf.d/90-veynor-classic.conf
if [[ -e $conf ]] && ! cmp -s "$conf" "$base/90-veynor-classic.conf"; then
  echo "A different $conf already exists. Left it unchanged." >&2
  exit 1
fi
sudo -v
sudo apt-get install --no-install-recommends light-locker
sudo install -d -m 0755 /etc/lightdm/lightdm-gtk-greeter.conf.d /usr/local/share/veynor-classic-lock
sudo install -m 0644 "$base/aurora.png" /usr/local/share/veynor-classic-lock/aurora.png
sudo install -m 0644 "$base/90-veynor-classic.conf" "$conf"
# Don't restart LightDM, alter PAM, change passwords, or lock an active session.
printf '%s\n' 'Classic theme installed. Save your work and sign out/in to let the locker autostart. Then run verify.sh before the lock/unlock test.'

