#!/bin/bash
# Download the Debian sl package via authenticated APT for a review-only test.
set -euo pipefail
downloads=$(xdg-user-dir DOWNLOAD)
[[ -n $downloads && $downloads != "$HOME" ]] || downloads=$HOME/Downloads
fixture=$downloads/veynor-deb-review
install -d "$fixture"
cd "$fixture"
apt-get download sl
packages=(sl_*_amd64.deb)
[[ ${#packages[@]} == 1 && -f ${packages[0]} ]]
# APT's package record provides the canonical source path. Record the Debian
# mirror URL only after the local file matches the signed index's digest.
version=$(dpkg-deb -f "${packages[0]}" Version)
record=$(apt-cache show "sl=$version")
path=$(awk '/^Filename: pool\// {print $2; exit}' <<< "$record")
hash=$(awk '/^SHA256:/ {print $2; exit}' <<< "$record")
[[ -n $path && ${#hash} == 64 ]]
printf '%s  %s\n' "$hash" "${packages[0]}" | sha256sum -c -
setfattr -n user.xdg.origin.url -v "https://deb.debian.org/debian/$path" "${packages[0]}"
printf 'Open %s/%s in Files.\n' "$fixture" "${packages[0]}"
