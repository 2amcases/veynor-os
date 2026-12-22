#!/bin/bash
# Run in the Debian desktop user's terminal. APT verifies Google's repository
# in a temporary index before sudo installs the resulting local package.
set -euo pipefail
. /etc/os-release
[[ $ID == debian && $VERSION_ID == 13 && $(dpkg --print-architecture) == amd64 && $EUID != 0 ]] || {
    echo 'Run as the desktop user on Debian 13 amd64.' >&2
    exit 1
}
files=$(cd -- "$(dirname -- "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
mkdir -m 700 gnupg lists lists/partial sources
export GNUPGHOME="$tmp/gnupg"
if ! command -v gpg >/dev/null; then
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends gpg
fi
wget --https-only -qO google.pub https://dl.google.com/linux/linux_signing_key.pub
fingerprint=EB4C1BFD4F042F6DDDCCEC917721F63BD38B4796
actual=$(gpg --batch --show-keys --with-colons google.pub |
    awk -F: '$1=="pub" { primary=1 } $1=="fpr" && primary { print $10; primary=0 }')
[[ $actual == "$fingerprint" ]] || { echo 'Google signing key mismatch.' >&2; exit 1; }
gpg --batch --dearmor --output google.gpg google.pub
printf 'deb [arch=amd64 signed-by=%s/google.gpg] https://dl.google.com/linux/chrome/deb/ stable main\n' "$tmp" > google.list
apt_opts=(-o "Dir::Etc::sourcelist=$tmp/google.list" -o "Dir::Etc::sourceparts=$tmp/sources"
          -o "Dir::State::lists=$tmp/lists" -o 'Dir::Cache::pkgcache=' -o 'Dir::Cache::srcpkgcache=')
apt-get "${apt_opts[@]}" -o APT::Update::Error-Mode=any update
apt-get "${apt_opts[@]}" download google-chrome-stable:amd64
debs=(./google-chrome-stable_*_amd64.deb)
[[ ${#debs[@]} == 1 && $(dpkg-deb -f "${debs[0]}" Package) == google-chrome-stable ]]
printf 'Verified Google stable package %s from dl.google.com. Installing locally.\n' "${debs[0]}"
# The APT download worker needs to read this verified local archive.
chmod 0711 "$tmp"
chmod 0644 "${debs[0]}"
sudo apt-get -y --no-install-recommends install "${debs[0]}"
/usr/bin/google-chrome-stable --version
sudo install -m 0755 "$files/veynor-chrome" /usr/local/bin/veynor-chrome
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
install -d "$data/applications"
install -m 0644 "$files/veynor-chrome.desktop" "$data/applications/"
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$data/applications"
fi
