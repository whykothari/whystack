#!/bin/bash
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
usage="$(sed -n '/^const USAGE/,/^"#;/p' "$repo/crates/cli/src/main.rs")"
commands="$(printf '%s\n' "$usage" | sed -nE 's/^  ([a-z][a-z-]*)( .*)?$/\1/p' | sort -u)"
[ -n "$commands" ] || { echo "docs: found no command in the CLI usage text" >&2; exit 1; }
rows="$(awk 'match($0, /^ ? ? ?(```+|~~~+)/) { m = substr($0, RSTART, RLENGTH); sub(/^ +/, "", m); if (fence == "") { fence = m; if (t) on = 0 } else if (substr(m, 1, 1) == substr(fence, 1, 1) && length(m) >= length(fence) && $0 ~ /^ *[`~]+ *$/) fence = ""; next } fence != "" { next } /^## / { on = ($0 == "## Commands"); h = 0; t = 0; next } on && !t && /^\| *Command *\| *What it does *\|$/ { h = 1; next } on && h && !t && /^\| *-+ *\| *-+ *\|$/ { t = 1; next } on && !t { h = 0; next } on && t && !/^\|/ { on = 0 } on && t && /^\| `whystack / { gsub(/\\\|/, "\001"); split($0, cell, "|"); print "|" cell[2] }' "$repo/README.md")"
missing=""
for c in $commands; do
  printf '%s\n' "$rows" | grep -q "^| \`whystack $c[\` ]\|, \`whystack $c[\` ]" || missing="$missing $c"
done
if [ -n "$missing" ]; then
  echo "docs: README.md has no Commands row for:$missing" >&2
  exit 1
fi
echo "docs: README.md has a Commands row for each of the $(printf '%s\n' "$commands" | wc -l | tr -d ' ') CLI commands"
