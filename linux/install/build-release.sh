#!/bin/bash
# Build the Veynor OS download on the Mac: veynor-os-<version>.tar.gz with the installer inside.
#   bash linux/install/build-release.sh 0.1.0  [out dir, default ~/veynor-builds/release]
# Needs: node/npm (web build), rustup stable with the x86_64-unknown-linux-musl target.
set -euo pipefail
VER=${1:?usage: build-release.sh <version> [out dir]}
[[ "$VER" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "version must look like 0.1.0"; exit 2; }
OUT=${2:-$HOME/veynor-builds/release}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
STAGE="$WORK/veynor-os-$VER"
F="$STAGE/files"
mkdir -p "$F" "$OUT"
grep -qF "export const OS_VERSION = '$VER'" "$ROOT/src/kernel/releaseCheck.vey" || { echo "set OS_VERSION in src/kernel/releaseCheck.vey to $VER first, or Settings will offer the wrong updates"; exit 1; }

echo "1/5 tests"
(cd "$ROOT" && npm run check >/dev/null)
(cd "$ROOT" && node --experimental-strip-types --no-warnings --import ./lang/register.ts --test test/hostStatus.test.vey test/linuxPassword.test.vey >/dev/null)
bash "$ROOT/linux/install/test-install.sh" >/dev/null

echo "2/5 web build"
(cd "$ROOT" && npx vite build --outDir "$F/web" --emptyOutDir >/dev/null)
(cd "$ROOT" && node --experimental-strip-types --no-warnings --import ./lang/register.ts tools/linux-launchers.vey > "$F/linux-launchers.json")
(cd "$ROOT" && node --experimental-strip-types --no-warnings --import ./lang/register.ts tools/linux-look.vey "$F/look")

echo "3/5 Linux programs (vhand, vhand-send)"
T="$HOME/.rustup/toolchains/stable-x86_64-apple-darwin"
(cd "$ROOT/linux/handtrack/rust" && RUSTC="$T/bin/rustc" CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
  RUSTFLAGS="-C link-self-contained=yes -C linker-flavor=ld.lld --remap-path-prefix=$HOME=/build" PATH="$T/lib/rustlib/x86_64-apple-darwin/bin:$PATH" \
  "$T/bin/cargo" build --release -q -p vhand -p vhand-send --target x86_64-unknown-linux-musl --target-dir "$WORK/rt")
cp "$WORK/rt/x86_64-unknown-linux-musl/release/vhand" "$WORK/rt/x86_64-unknown-linux-musl/release/vhand-send" "$F/"

echo "4/5 desktop pieces"
D="$ROOT/linux/desktop/workspace"
cp "$D/serve.py" "$D/veynor-workspace" "$D/install-launchers.py" "$D/rollback-launchers.py" \
   "$D/veynor-dock" "$D/veynor-fullscreen" "$D/veynor-keys" "$D/veynor-web" "$D/veynor-look" "$D/veynor-nightlight" "$F/"
cp "$ROOT/linux/desktop/password/veynor-password-policy" "$ROOT/linux/ai/veynor-ai" "$ROOT/linux/ai/veynor-alerts" "$F/"
cp "$ROOT/linux/handtrack/mac/tracker.py" "$ROOT/linux/handtrack/veynor-hand-local" "$F/"
I="$ROOT/linux/install"
cp "$I/veynor-first-login" "$I/veynor-selftest" "$I/veynor-make-default" "$ROOT/public/icon.svg" "$F/"
cp "$I/veynor-install.sh" "$I/README.txt" "$STAGE/"
echo "$VER" > "$STAGE/VERSION"
# GPL-3.0: the licence, the credits and where to get the source travel with every copy.
cp "$ROOT/LICENSE" "$ROOT/THIRD_PARTY_LICENSES.md" "$STAGE/"
(cd "$ROOT/linux/handtrack/rust" && RUSTC="$T/bin/rustc" "$T/bin/cargo" metadata --locked --format-version 1 \
  --filter-platform x86_64-unknown-linux-musl > "$WORK/crates.json")
node "$I/collect-licenses.mjs" "$WORK/crates.json" "$STAGE/THIRD_PARTY_NOTICES.txt"
grep -q "Look for networks" "$F"/web/assets/SettingsPanel-*.js || { echo "web build is missing the Wi-Fi page"; exit 1; }

echo "5/5 checksums and archive"
! grep -rqaF "$HOME" "$STAGE" || { echo "a file still contains this computer's home folder path"; exit 1; }
(cd "$STAGE" && find . -type f ! -name SHA256SUMS | sort | xargs shasum -a 256 > SHA256SUMS)
COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata --uid 0 --gid 0 --uname root --gname root -C "$WORK" -czf "$OUT/veynor-os-$VER.tar.gz" "veynor-os-$VER"
(cd "$OUT" && shasum -a 256 "veynor-os-$VER.tar.gz" > "veynor-os-$VER.tar.gz.sha256")
ls -lh "$OUT/veynor-os-$VER.tar.gz"
cat "$OUT/veynor-os-$VER.tar.gz.sha256"
