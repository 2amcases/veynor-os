#!/bin/bash
set -euo pipefail
mode=${1:-}
case "$mode" in
  before-restart|after-restart) ;;
  *) echo "Usage: $0 {before-restart|after-restart}" >&2; exit 2 ;;
esac
state=${XDG_STATE_HOME:-"$HOME/.local/state"}/veynor
boot=$(cat /proc/sys/kernel/random/boot_id)
[[ $(dpkg-query -W -f='${db:Status-Status} ${Architecture}' google-chrome-stable) == 'installed amd64' ]]
[[ -x /usr/local/bin/veynor-chrome ]]
entry=${XDG_DATA_HOME:-"$HOME/.local/share"}/applications/veynor-chrome.desktop
desktop-file-validate "$entry"
profile=${XDG_CONFIG_HOME:-"$HOME/.config"}/veynor-chrome-stable
[[ -L "$profile/SingletonLock" ]] || { echo 'Launch Google Chrome (Native) from the Veynor menu first.' >&2; exit 1; }
pid=$(readlink "$profile/SingletonLock")
pid=${pid##*-}
[[ $pid =~ ^[0-9]+$ && $(readlink "/proc/$pid/exe") == /opt/google/chrome/chrome ]] ||
    { echo 'The Veynor Chrome process is missing.' >&2; exit 1; }
[[ $(wmctrl -lp | awk -v pid="$pid" '$3==pid && /Example Domain/ { print; exit }') ]] ||
    { echo 'Load https://example.com/ visibly in the menu-launched Chrome window.' >&2; exit 1; }
if [[ $mode == before-restart ]]; then
    install -d -m 0700 "$state"
    printf '%s\n' "$boot" > "$state/chrome-test-boot"
else
    [[ -s "$state/chrome-test-boot" && $boot != "$(cat "$state/chrome-test-boot")" ]] ||
        { echo 'The guest has not restarted since the first check.' >&2; exit 1; }
fi
printf '%s passed on boot %s. ' "$mode" "$boot"
google-chrome-stable --version
