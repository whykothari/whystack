#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
command -v node >/dev/null || { echo "pages: this check needs Node. Install it with: brew install node"; exit 1; }
work="$(mktemp -d "${TMPDIR:-/tmp}/whystack-pages.XXXXXX")"
trap 'rm -rf "$work"' EXIT
cp "$root"/crates/ui/web/*.js "$work/"
echo '{"type":"module"}' >"$work/package.json"
cd "$work"
printf '%s\0' *.js | xargs -0 -n 1 -P 8 node --check 2>errors.txt || {
	sed "s|file://||; s|.*$(basename "$work")/|crates/ui/web/|" errors.txt
	echo "pages: a page file has a syntax error"
	exit 1
}
echo "pages: each page file in crates/ui/web parses"
