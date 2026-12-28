#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
baseline="$root/tests/comments-baseline.txt"
cd "$root"

count() {
	case "$1" in
	*.rs | *.js | *.ts) style=slash ;;
	*.css) style=block ;;
	*.html) style=html ;;
	*) style=hash ;;
	esac
	awk -v style="$style" '
		{ line = $0; sub(/^[ \t]+/, "", line) }
		style == "slash" && inblock { n++; if (line ~ /\*\//) inblock = 0; next }
		style == "slash" && line ~ /^\/\// && line !~ /^\/\/ eslint/ { n++; next }
		style == "slash" && line ~ /^\/\*/ { n++; if (line !~ /\*\//) inblock = 1; next }
		style == "block" && inblock { n++; if (line ~ /\*\//) inblock = 0; next }
		style == "block" && line ~ /^\/\*/ { n++; if (line !~ /\*\//) inblock = 1; next }
		style == "html" && inblock { n++; if (line ~ /-->/) inblock = 0; next }
		style == "html" && line ~ /^<!--/ { n++; if (line !~ /-->/) inblock = 1; next }
		style == "hash" && line ~ /^#/ && !(NR == 1 && line ~ /^#!/) && line !~ /^# shellcheck/ { n++ }
		END { print n + 0 }
	' "$1"
}

files() {
	git ls-files bin tests crates plugins | grep -E '\.(rs|js|ts|css|html|sh|toml)$|^bin/whystack$' | grep -v '^crates/ui/web/vendor/'
}

current() {
	files | while IFS= read -r f; do
		n="$(count "$f")"
		if [ "$n" -gt 0 ]; then printf '%s %s\n' "$n" "$f"; fi
	done
}

total() { awk '{ s += $1 } END { print s + 0, "comment lines left" }' "$baseline"; }
over() { echo "comments: $1 has $2 comment lines, the limit is $3. Delete the new comments."; }
. tests/ratchet.sh
ratchet comments 0 "fewer comments than the baseline" "${1:-}"
[ "$fail" = 0 ] && echo "comments: $(awk '{ s += $1 } END { print s + 0 }' "$baseline") comment lines, none above the baseline"
exit "$fail"
