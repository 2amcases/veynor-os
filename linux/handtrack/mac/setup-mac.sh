#!/bin/bash
# One-time Mac setup for Veynor Hand (track on the Mac, act in the Linux VM). No sudo.
#  - Python 3.12 venv in mac/.venv with MediaPipe 0.10.21 (the last release with an Intel-Mac build)
#  - builds vhand-send (Rust, release)
#  - creates the link key ~/.config/veynor-hand/link.key (owner-only) if missing
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
PY=$(command -v python3.12 || true)
[ -n "$PY" ] || { echo "Python 3.12 is needed (python.org or: brew install python@3.12)"; exit 1; }
[ -x "$HERE/.venv/bin/python" ] || "$PY" -m venv "$HERE/.venv"
"$HERE/.venv/bin/pip" install --quiet --upgrade pip
"$HERE/.venv/bin/pip" install --quiet "mediapipe==0.10.21"
"$HERE/.venv/bin/python" -c "import mediapipe, cv2; print('mediapipe', mediapipe.__version__, '| opencv', cv2.__version__)"

# Prefer rustup's toolchain when Homebrew's rustc would shadow it.
T="$HOME/.rustup/toolchains/stable-$(uname -m)-apple-darwin/bin"
if [ -x "$T/cargo" ]; then CARGO="$T/cargo"; export RUSTC="$T/rustc"; else CARGO=cargo; fi
(cd "$HERE/../rust" && "$CARGO" build --release -p vhand-send)

KEY="$HOME/.config/veynor-hand/link.key"
if [ ! -s "$KEY" ]; then
  mkdir -p "$(dirname "$KEY")"
  (umask 077; head -c 32 /dev/urandom | xxd -p -c 64 > "$KEY")
  echo "New link key: $KEY (the Linux side needs the same file)"
fi
chmod 600 "$KEY"
echo "Mac side ready. Start tracking with: bash mac/run-mac.sh"
