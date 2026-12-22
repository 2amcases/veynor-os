#!/bin/bash
set -euo pipefail
if (( EUID == 0 || $# != 1 )) || [[ ! -f $1 || $1 != *.deb ]]; then
  zenity --error --text='Open one local .deb file from Files as your desktop user.'
  exit 1
fi
file=$(realpath -- "$1")
export LC_ALL=C
# Review and install the same bytes even if Downloads is updated in the interim.
snapshot=$(mktemp -d)
trap 'rm -f -- "$snapshot/package.deb"; rmdir -- "$snapshot"' EXIT
cp --reflink=auto -- "$file" "$snapshot/package.deb"
if ! info=$(dpkg-deb --show --showformat='${Package} ${Version} (${Architecture})' "$snapshot/package.deb"); then
  zenity --error --text='The selected file could not be read as a Debian package.'
  exit 1
fi
source_url=$(getfattr --only-values -n user.xdg.origin.url -- "$file" 2>/dev/null || true)
# Suppress URL queries and fragments, which may contain download tokens.
source_url=${source_url%%\?*}
source_url=${source_url%%\#*}
case "$source_url" in
  https://*|http://*) ;;
  *) source_url='No download URL recorded. Check the publisher before continuing.' ;;
esac
hash=$(sha256sum <"$snapshot/package.deb")
zenity --question --no-markup --default-cancel --width=620 \
  --title='Review local Debian package' --ok-label='Review in GDebi' --cancel-label='Cancel' \
  --text="Package: $info
File: $file
Recorded download source: $source_url
SHA-256: ${hash%% *}

Compare the checksum or signature with the publisher. GDebi will show package details and request administrator authorization when you choose Install Package." || exit 0
/usr/bin/gdebi-gtk "$snapshot/package.deb"
