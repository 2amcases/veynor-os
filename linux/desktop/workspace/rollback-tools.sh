#!/bin/bash
# Restore the previous launcher and only the menu entries owned by this install.
set -euo pipefail
appdir=${XDG_DATA_HOME:-$HOME/.local/share}/applications
bin=$HOME/.local/bin
backup=${1:?Pass the integration backup directory}
launcher=$bin/veynor-workspace

if [[ -e $launcher ]] && ! cmp -s -- "$launcher" "$backup/installed/veynor-workspace" &&
   ! cmp -s -- "$launcher" "$backup/veynor-workspace"; then
  printf 'The Workspace launcher has since changed. Backup remains at %s\n' "$backup" >&2
  exit 1
fi
if [[ -f $backup/veynor-workspace ]]; then
  next=$(mktemp "$bin/.workspace.XXXXXX")
  install -m 0755 -- "$backup/veynor-workspace" "$next"
  mv -f -- "$next" "$launcher"
elif [[ -f $launcher ]]; then
  rm -- "$launcher"
fi
for file in "$backup/installed"/*.desktop; do
  name=${file##*/}
  dest=$appdir/$name
  if [[ -e $dest ]] && ! cmp -s -- "$file" "$dest"; then continue; fi
  if [[ -f $backup/$name ]]; then
    install -m 0644 -- "$backup/$name" "$dest"
  elif [[ -f $dest ]]; then
    rm -- "$dest"
  fi
done
