#!/bin/bash
set -euo pipefail
case "${1:-}" in
  ''|--web-only) ;;
  *) echo "Usage: $0 [--web-only]" >&2; exit 2 ;;
esac

here=$(cd -- "$(dirname -- "$0")" && pwd)
bash "$here/chrome/install.sh"
bash "$here/software/setup.sh"
bash "$here/ai/install.sh" "$@"

bash "$here/probro/install.sh"
