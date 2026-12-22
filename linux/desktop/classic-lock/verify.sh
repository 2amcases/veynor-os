#!/bin/bash
set -euo pipefail
systemctl is-active --quiet lightdm
dpkg-query -W -f='${db:Status-Status}' light-locker | grep -qx installed
pgrep -u "$UID" -x light-locker >/dev/null
[[ -s /usr/local/share/veynor-classic-lock/aurora.png ]]
[[ -s /etc/lightdm/lightdm-gtk-greeter.conf.d/90-veynor-classic.conf ]]
printf '%s\n' 'LightDM, Light Locker and the classic theme are present. The password prompt and unlock still require a hands-on lock test in the guest.'

