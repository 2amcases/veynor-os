#!/bin/bash
# Verify installed launcher definitions without using a browser, a real profile or a network.
set -euo pipefail
dir=$(cd -- "$(dirname -- "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/bin"
cat > "$tmp/bin/google-chrome-stable" <<'BROWSER'
#!/bin/sh
printf '%s\n' "$@"
BROWSER
chmod 0755 "$tmp/bin/google-chrome-stable"
export PATH="$tmp/bin:$PATH" XDG_DATA_HOME="$tmp/data with spaces"
for spec in 'chatgpt|ChatGPT|https://chatgpt.com/' 'claude|Claude|https://claude.ai/' 'grok|Grok|https://grok.com/' 'gemini|Gemini|https://gemini.google.com/'; do
  IFS='|' read -r id name url <<< "$spec"
  entry="$dir/applications/veynor-web-$id.desktop"
  grep -Fqx "Name=$name (Web)" "$entry"
  grep -Fqx "Exec=/usr/local/bin/veynor-web-app $id" "$entry"
  grep -Fqx 'TryExec=google-chrome-stable' "$entry"
  if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$entry"; fi
  profile="$XDG_DATA_HOME/veynor-linux/web-profiles/$id"
  printf '%s\n' "--user-data-dir=$profile" --no-first-run --no-default-browser-check "--app=$url" > "$tmp/expected"
  "$dir/veynor-web-app" "$id" > "$tmp/actual"
  diff -u "$tmp/expected" "$tmp/actual"
  [[ -d $profile ]]
done
if "$dir/veynor-web-app" 'https://example.com' >/dev/null 2>&1; then exit 1; fi
echo 'All four menu definitions and isolated Chrome window arguments passed.'
