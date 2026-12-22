#!/bin/bash
set -euo pipefail
case "${1:-}" in
  ''|--web-only) ;;
  *) echo "Usage: $0 [--web-only]" >&2; exit 2 ;;
esac
[[ $(uname -s) == Linux && $EUID != 0 ]] || { echo 'Run as the Debian guest desktop user.' >&2; exit 1; }
. /etc/os-release
[[ $ID == debian && $VERSION_ID == 13 && $(dpkg --print-architecture) == amd64 ]] ||
  { echo 'This installer targets the Debian 13 amd64 guest.' >&2; exit 1; }
command -v google-chrome-stable >/dev/null || { echo 'Install Google Chrome Stable first.' >&2; exit 1; }
dir=$(cd -- "$(dirname -- "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
apps=$data/applications
mkdir -p -- "$apps"

# Old staging scripts created per-user launchers with these IDs. Save their
# original contents once on migration and install only the requested entries.
backup=''
save_previous() {
  local dest=$1
  [[ -f $dest ]] || return 0
  if [[ -z $backup ]]; then
    mkdir -p -- "$data/veynor-linux"
    backup=$(mktemp -d "$data/veynor-linux/ai-menu-backup.XXXXXXXX")
    printf 'Saved prior launcher files in %s\n' "$backup"
  fi
  cp -p -- "$dest" "$backup/"
}
sudo install -D -m 0755 -- "$dir/veynor-web-app" /usr/local/bin/veynor-web-app
for file in "$dir"/applications/veynor-web-*.desktop; do
  dest="$apps/${file##*/}"
  if ! cmp -s -- "$file" "$dest"; then
    save_previous "$dest"
    install -m 0644 -- "$file" "$dest"
  fi
done
[[ ${1:-} != --web-only ]] || exit 0

sudo apt-get install --no-install-recommends ca-certificates curl gpg
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir -m 0700 "$tmp/gnupg"
repo=https://downloads.claude.ai/claude-desktop/apt/stable
keyring=/usr/share/keyrings/claude-desktop-archive-keyring.asc
source_file=/etc/apt/sources.list.d/claude-desktop.list
curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
  https://downloads.claude.ai/claude-desktop/key.asc -o "$tmp/key.asc"
fingerprint=$(gpg --batch --homedir "$tmp/gnupg" --show-keys --with-colons "$tmp/key.asc" |
  awk -F: '$1=="pub" {primary=1} $1=="fpr" && primary {print $10; primary=0}')
[[ $fingerprint == 31DDDE24DDFAB679F42D7BD2BAA929FF1A7ECACE ]] ||
  { echo 'The signing key differs from the fingerprint published by Anthropic.' >&2; exit 1; }
printf 'deb [signed-by=%s] %s stable main\n' "$keyring" "$repo" > "$tmp/source.list"
if [[ -e $source_file ]] && ! cmp -s -- "$source_file" "$tmp/source.list"; then
  echo "The existing $source_file differs from the documented Anthropic source. Review it in the guest." >&2
  exit 1
fi
sudo install -m 0644 -- "$tmp/key.asc" "$keyring"
sudo install -m 0644 -- "$tmp/source.list" "$source_file"

# Resolve and authenticate this download using only Anthropic's signed index.
# Install dependencies normally using the guest's configured Debian repositories.
opts=(-o "Dir::Etc::sourcelist=$source_file" -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=0)
sudo apt-get "${opts[@]}" --error-on=any update
(cd "$tmp" && apt-get "${opts[@]}" download claude-desktop:amd64)
debs=("$tmp"/claude-desktop_*_amd64.deb)
[[ ${#debs[@]} == 1 && -f ${debs[0]} ]]
# The APT download worker needs to read this verified local archive.
chmod 0711 "$tmp"
chmod 0644 "${debs[0]}"
sudo apt-get install --no-install-recommends "${debs[0]}"
command -v claude-desktop >/dev/null

# Use Anthropic's desktop ID so Veynor's label replaces the package's entry.
# Keep the vendor's actions, icon, URI handlers and Exec fields intact.
vendor=$(dpkg-query -L claude-desktop | awk '/^\/usr\/share\/applications\/[^/]+\.desktop$/ {print; exit}')
[[ -n $vendor && -f $vendor ]] || { echo 'No vendor menu entry found.' >&2; exit 1; }
awk '/^\[/ {main=($0=="[Desktop Entry]")} main && /^Name\[/ {next}
     main && /^Name=/ {$0="Name=Claude Desktop (Native)"} {print}' "$vendor" > "$tmp/native.desktop"
dest="$apps/${vendor##*/}"
if ! cmp -s -- "$tmp/native.desktop" "$dest"; then
  save_previous "$dest"
  install -m 0644 -- "$tmp/native.desktop" "$dest"
fi
# Retire the old staging install-on-click entry only if it is that exact helper.
old="$apps/veynor-claude-native.desktop"
if [[ $old != "$dest" && -f $old ]] && grep -Fqx -- "Exec=xfce4-terminal --title=Claude-Desktop --hold -x $data/veynor-linux/claude-desktop-beta" "$old"; then
  save_previous "$old"
  rm -- "$old"
fi
printf 'Installed %s. Open Claude Desktop (Native) from the applications menu.\n' "$(dpkg-query -W claude-desktop)"
