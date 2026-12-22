#!/bin/bash
set -euo pipefail
LC_ALL=C flatpak --user remotes --columns=name,url,options |
  awk -F '\t' '
    $1 == "flathub" && $2 ~ /^https:\/\/dl\.flathub\.org\/repo\/?$/ && $3 !~ /no-gpg-verify|disabled|no-enumerate/ { ok=1 }
    END { if (!ok) { print "Check the Flathub address, GPG verification and enabled status in Software Repositories." > "/dev/stderr"; exit 1 } }
  '
