#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
baseline="$root/tests/lines-baseline.txt"
cd "$root"
limit=400
current() {
	git ls-files bin tests crates plugins | grep -E '\.(rs|js|ts|css|html|sh)$|^bin/whystack$' | grep -v '^crates/ui/web/vendor/' | while IFS= read -r f; do
		n="$(wc -l <"$f" | tr -d ' ')"
		if [ "$n" -gt "$limit" ]; then printf '%s %s\n' "$n" "$f"; fi
	done
}
if [ "${1:-}" = "--update" ]; then
	current >"$baseline"
	echo "lines: baseline updated, $(grep -c . "$baseline" || true) files over $limit lines"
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
	allowed="${allowed:-$limit}"
	if [ "$n" -gt "$allowed" ]; then
		echo "lines: $f has $n lines, the limit is $allowed. Split it into files of $limit lines or fewer." >&2
		fail=1
	fi
done <<EOF2
$now
EOF2
if [ "$fail" = 0 ] && [ "$now" != "$(cat "$baseline")" ]; then
	echo "lines: a file in the baseline got shorter. Run tests/lines.sh --update and commit the new baseline." >&2
	fail=1
fi
[ "$fail" = 0 ] && echo "lines: no source file grew past $limit lines or past its baseline"
exit "$fail"
