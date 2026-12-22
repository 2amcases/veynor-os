#!/bin/bash
set -euo pipefail
here=$(cd -- "$(dirname -- "$0")" && pwd)
installed() {
  [[ $(dpkg-query -W -f='${Status}' "$1" 2>/dev/null) == 'install ok installed' ]]
}

case "${1:-setup}" in
  setup)
    for package in gnome-software gnome-software-plugin-deb gnome-software-plugin-flatpak flatpak gdebi packagekit lxpolkit; do
      installed "$package" || { echo "Missing installed package: $package" >&2; exit 1; }
    done
    "$here/check-flathub.sh"
    flatpak --user remote-info flathub org.gnome.Calculator >/dev/null
    [[ -x /usr/local/bin/veynor-open-deb ]]
    [[ $(xdg-mime query default application/vnd.debian.binary-package) == veynor-local-deb.desktop ]]
    desktop-file-validate "${XDG_DATA_HOME:-$HOME/.local/share}/applications/veynor-local-deb.desktop"
    ;;
  before|removed)
    if installed gnome-calculator || [[ -x /usr/bin/gnome-calculator ]]; then
      echo 'Debian GNOME Calculator is present.' >&2; exit 1
    fi
    ;;
  running)
    installed gnome-calculator
    # Bind a visible X11 window to the executable provided by the Debian package.
    windows=$(wmctrl -lp)
    found=false
    while read -r wid desktop pid rest; do
      if [[ $(readlink "/proc/$pid/exe" || true) == /usr/bin/gnome-calculator ]]; then
        printf 'Window %s from /usr/bin/gnome-calculator (PID %s)\n' "$wid" "$pid"
        found=true
      fi
    done <<< "$windows"
    "$found"
    dpkg-query -W gnome-calculator
    ;;
  *) echo 'Usage: verify.sh setup|before|running|removed' >&2; exit 2 ;;
esac
echo "Passed: ${1:-setup}"
