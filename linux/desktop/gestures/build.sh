#!/bin/bash
set -euo pipefail
if [[ $# != 1 || $1 != /*.deb ]]; then
  echo "Usage: $0 /absolute/path/veynor-gestures_0.1.0_all.deb" >&2
  exit 2
fi
output=$1
if [[ -e $output ]]; then
  echo "Choose a new package path: $output already exists." >&2
  exit 1
fi
here=$(cd -- "$(dirname -- "$0")" && pwd)
cd "$here/../../.."
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
payload=$stage/data/usr/lib/veynor-gestures
mkdir -p "$payload" "$stage/data/usr/share/applications" "$stage/control" "$stage/package"
./node_modules/.bin/vite build --config "$here/vite.config.ts" --outDir "$payload/web" --emptyOutDir
install -d "$payload/web/models" "$payload/web/mediapipe/wasm"
install -m 0644 public/models/hand_landmarker.task "$payload/web/models/"
# Use the runtime from the same installed MediaPipe release as the JS bundle.
install -m 0644 node_modules/@mediapipe/tasks-vision/wasm/* "$payload/web/mediapipe/wasm/"
install -m 0755 "$here/desktop-gestures.py" "$payload/"
install -m 0644 "$here/veynor-gestures.desktop" "$stage/data/usr/share/applications/"
install -m 0644 "$here/control" "$stage/control/"

if tar --version | head -n 1 | grep -q bsdtar; then
  owner=(--uid 0 --gid 0 --uname root --gname root --no-xattrs --no-acls --no-fflags)
  archive=(tar --format arsvr4 "${owner[@]}" -cf)
else
  owner=(--owner=0 --group=0)
  archive=(ar -cr)
fi
chmod -R u=rwX,go=rX "$stage/data" "$stage/control"
export COPYFILE_DISABLE=1
tar --format ustar "${owner[@]}" -czf "$stage/package/control.tar.gz" -C "$stage/control" .
tar --format ustar "${owner[@]}" -czf "$stage/package/data.tar.gz" -C "$stage/data" .
printf '2.0\n' > "$stage/package/debian-binary"
(cd "$stage/package" && "${archive[@]}" veynor-gestures.deb debian-binary control.tar.gz data.tar.gz)
cp -n "$stage/package/veynor-gestures.deb" "$output"
printf '%s\n' "$output"
