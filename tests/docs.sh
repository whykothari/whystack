#!/bin/bash
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
usage="$(sed -n '/^const USAGE/,/^"#;/p' "$repo/crates/cli/src/main.rs")"
commands="$(printf '%s\n' "$usage" | sed -nE 's/^  ([a-z][a-z-]*)( .*)?$/\1/p' | sort -u)"
[ -n "$commands" ] || { echo "docs: found no command in the CLI usage text" >&2; exit 1; }
missing=""
for c in $commands; do
  grep -q "^|.*\`whystack $c[\` ]" "$repo/README.md" || missing="$missing $c"
done
if [ -n "$missing" ]; then
  echo "docs: README.md has no Commands row for:$missing" >&2
  exit 1
fi
echo "docs: README.md has a Commands row for each of the $(printf '%s\n' "$commands" | wc -l | tr -d ' ') CLI commands"
