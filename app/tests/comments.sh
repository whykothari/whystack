#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
baseline="$root/app/tests/comments-baseline.txt"
cd "$root"

count() {
	case "$1" in
	*.rs | *.js) style=slash ;;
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
	git ls-files app | grep -E '\.(rs|js|css|html|sh)$|^app/bin/whystack$|^app/release/pack-default$' | grep -v '^app/ui/target/'
}

current() {
	files | while IFS= read -r f; do
		n="$(count "$f")"
		if [ "$n" -gt 0 ]; then printf '%s %s\n' "$n" "$f"; fi
	done
}

if [ "${1:-}" = "--update" ]; then
	current >"$baseline"
	echo "comments: baseline updated, $(awk '{ s += $1 } END { print s + 0 }' "$baseline") comment lines left"
	exit 0
fi

[ -f "$baseline" ] || : >"$baseline"
now="$(current)"
fail=0
while IFS= read -r row; do
	[ -n "$row" ] || continue
	n="${row%% *}"
	f="${row#* }"
	allowed="$(awk -v f="$f" '$2 == f { print $1 }' "$baseline")"
	allowed="${allowed:-0}"
	if [ "$n" -gt "$allowed" ]; then
		echo "comments: $f has $n comment lines, the limit is $allowed. Delete the new comments, or move a decision into app/adr/." >&2
		fail=1
	fi
done <<EOF
$now
EOF
if [ "$fail" = 0 ] && [ "$now" != "$(cat "$baseline")" ]; then
	echo "comments: fewer comments than the baseline. Run app/tests/comments.sh --update and commit the new baseline." >&2
	fail=1
fi
if [ "$fail" = 0 ]; then
	echo "comments: $(printf '%s\n' "$now" | awk 'NF { s += $1 } END { print s + 0 }') comment lines, none above the baseline"
fi
exit "$fail"
