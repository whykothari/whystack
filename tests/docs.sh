#!/bin/bash
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
usage="$(sed -n '/^const USAGE/,/^"#;/p' "$repo/crates/cli/src/main.rs")"
commands="$(printf '%s\n' "$usage" | sed -nE 's/^  ([a-z][a-z-]*)( .*)?$/\1/p' | sort -u)"
[ -n "$commands" ] || { echo "docs: found no command in the CLI usage text" >&2; exit 1; }
rows="$(awk 'function cells(s, x) { gsub(/\\\|/, "", s); sub(/^ *\|/, "", s); sub(/\| *$/, "", s); return split(s, x, "|") } function rule(s, x, n, i) { gsub(/\\\|/, "", s); sub(/^ *\|/, "", s); sub(/\| *$/, "", s); n = split(s, x, "|"); for (i = 1; i <= n; i++) if (x[i] !~ /^ *:?-+:? *$/) return 0; return n } { line = $0; sub(/[ \t]+$/, "", line) } /^## / { on = (line == "## Commands"); t = 0; prev = ""; next } on && !t && /^ ? ? ?\| *:?-+/ && prev ~ /^ ? ? ?\| *Command *\|/ && rule($0) == cells(prev) { t = 1; next } on && !t { prev = $0; next } on && t && !/^ ? ? ?\|/ { on = 0 } on && t && /^ ? ? ?\|/ { gsub(/\\\|/, ""); sub(/^ */, ""); split($0, cell, "|"); c = cell[2]; gsub(/^ +| +$/, "", c); print c }' "$repo/README.md")"
missing=""
for c in $commands; do
  printf '%s\n' "$rows" | grep -qE "\`whystack $c[\` ]" || missing="$missing $c"
done
if [ -n "$missing" ]; then
  echo "docs: README.md has no Commands row for:$missing" >&2
  exit 1
fi
echo "docs: README.md has a Commands row for each of the $(printf '%s\n' "$commands" | wc -l | tr -d ' ') CLI commands"
