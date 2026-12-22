#!/bin/bash
set -euo pipefail
export LC_ALL=C
# The UTM preview's DHCP interface can be managed outside NetworkManager.
# Select GLib's kernel monitor for these two processes in that case.
[[ $(nmcli -t -f STATE general 2>/dev/null || true) == disconnected ]] || exit 0
[[ -n $(ip -4 route show default) || -n $(ip -6 route show default) ]] || exit 0
here=$(cd -- "$(dirname -- "$0")" && pwd)
dest=/etc/systemd/system/packagekit.service.d/veynor-network-monitor.conf
brand=${XDG_DATA_HOME:-$HOME/.local/share}/veynor-linux

if ! cmp -s "$here/packagekit-netlink.conf" "$dest"; then
    # Never stop a PackageKit operation in flight.
    transactions=$(busctl call org.freedesktop.PackageKit /org/freedesktop/PackageKit \
        org.freedesktop.PackageKit GetTransactionList)
    [[ $transactions == 'ao 0' ]] || {
        echo 'Finish the active Software package operation, then rerun this step.' >&2
        exit 1
    }
    sudo install -D -m 0644 "$here/packagekit-netlink.conf" "$dest"
    sudo systemctl daemon-reload
    sudo systemctl try-restart packagekit.service
fi

# The preview dock and menu already point at this helper. Preserve its existing
# behavior and icon, and leave other user launchers alone.
launcher="$brand/software"
if [[ -f $launcher ]] && grep -Eq '^ *(/usr/bin/gnome-software|exec /usr/bin/gnome-software) --mode=overview' "$launcher" &&
   ! grep -q GIO_USE_NETWORK_MONITOR "$launcher"; then
    cp -pn "$launcher" "$launcher.before-network-monitor"
    sed -i '1a export GIO_USE_NETWORK_MONITOR=netlink' "$launcher"
fi
echo 'Software now uses the guest kernel network monitor. Quit and reopen Software.'
