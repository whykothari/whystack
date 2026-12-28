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
total() { echo "$(grep -c . "$baseline" || true) files over $limit lines"; }
over() { echo "lines: $1 has $2 lines, the limit is $3. Split it into files of $limit lines or fewer."; }
. tests/ratchet.sh
ratchet lines "$limit" "a file in the baseline got shorter" "${1:-}"
[ "$fail" = 0 ] && echo "lines: no source file grew past $limit lines or past its baseline"
exit "$fail"
