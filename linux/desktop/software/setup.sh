#!/bin/bash
set -euo pipefail

source /etc/os-release
if [[ $ID != debian || $VERSION_ID != 13 || $(dpkg --print-architecture) != amd64 || $EUID == 0 || -z ${DISPLAY:-} || -z ${DBUS_SESSION_BUS_ADDRESS:-} ]]; then
  echo 'Run this in Terminal as the signed-in Debian 13 amd64 desktop user.' >&2
  exit 1
fi
here=$(cd -- "$(dirname -- "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
export LC_ALL=C
sudo apt-get -o APT::Update::Error-Mode=any update
sudo apt-get install --no-install-recommends gnome-software gnome-software-plugin-deb \
  packagekit gnome-software-plugin-flatpak flatpak appstream apt-config-icons \
  iso-codes at-spi2-core lxpolkit gdebi zenity attr desktop-file-utils xdg-utils wmctrl
# A newly installed AppStream config requests additional Debian catalogue indexes.
sudo apt-get -o APT::Update::Error-Mode=any update

flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
"$here/check-flathub.sh"
flatpak --user update --appstream flathub
sudo install -m 0755 "$here/open-deb.sh" /usr/local/bin/veynor-open-deb
install -d "$data/applications"
install -m 0644 "$here/veynor-local-deb.desktop" "$data/applications/"
# Retain the branded icon and the existing dock item on configured desktops.
if [[ ! -e "$data/applications/veynor-native-software.desktop" ]]; then
  install -m 0644 "$here/veynor-native-software.desktop" "$data/applications/"
fi
update-desktop-database "$data/applications"
xdg-mime default veynor-local-deb.desktop application/vnd.debian.binary-package
# The package provides XDG autostart on future sign-ins.
if ! pgrep -xu "$UID" lxpolkit >/dev/null; then
  nohup /usr/bin/lxpolkit </dev/null >/dev/null 2>&1 &
fi
"$here/configure-network-monitor.sh"
"$here/verify.sh" setup
