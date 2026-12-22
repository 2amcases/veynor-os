#!/bin/bash
# Update the Workspace executable and add XFCE menu entries. Keep its existing profile.
set -euo pipefail
umask 077
here=$(cd -- "$(dirname -- "$0")" && pwd)
appdir=${XDG_DATA_HOME:-$HOME/.local/share}/applications
bin=$HOME/.local/bin
launcher=$bin/veynor-workspace
backup=${1:?Pass an empty backup directory}
mkdir -p -- "$backup" "$bin" "$appdir"
[[ -z $(find "$backup" -mindepth 1 -maxdepth 1 -print -quit) ]]
[[ ! $launcher =~ [\"\$\`\\%] ]]
stage=$(mktemp -d)
trap 'rm -f -- "$stage"/*.desktop; rmdir -- "$stage"' EXIT

entry() {
  local action=$1 name=$2 description=$3 icon=$4
  local file=$stage/veynor-workspace-$action.desktop
  printf '[Desktop Entry]\nType=Application\nName=%s\nComment=%s\nExec="%s" %s\nIcon=%s\nTerminal=false\nCategories=Utility;\nStartupNotify=true\nStartupWMClass=veynor-workspace\n' \
    "$name" "$description" "$launcher" "$action" "$icon" > "$file"
  if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$file"; fi
}

entry search 'Veynor Smart Search' 'Search Workspace apps and settings' system-search
entry notes 'Veynor Notes' 'Open the Workspace Notes and journal' accessories-text-editor
entry gesture-lab 'Veynor Gesture Lab' 'Open Workspace gesture settings' input-mouse
entry settings 'Veynor Workspace Settings' 'Open the settings for Workspace' preferences-system

if [[ -f $launcher ]]; then cp -p -- "$launcher" "$backup/veynor-workspace"; fi
mkdir -- "$backup/installed"
cp -- "$here/veynor-workspace" "$stage"/*.desktop "$backup/installed/"
for file in "$stage"/*.desktop; do
  previous=$appdir/${file##*/}
  if [[ -f $previous ]]; then cp -p -- "$previous" "$backup/"; fi
done
for file in "$stage"/*.desktop; do
  install -m 0644 -- "$file" "$appdir/"
done
next=$(mktemp "$bin/.workspace.XXXXXX")
install -m 0755 -- "$here/veynor-workspace" "$next"
mv -f -- "$next" "$launcher"
printf 'Native Workspace menu entries installed. Launcher backup at %s\n' "$backup"
