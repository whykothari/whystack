#!/bin/bash
set -uo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
logs="$(mktemp -d "${TMPDIR:-/tmp}/whystack-all.XXXXXX")"
trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$logs"' EXIT
failed=""
count=0
step() {
	count=$((count + 1))
	printf '%s\n' "$*" >"$logs/$count.name"
	"$@" >"$logs/$count.txt" 2>&1 &
	echo "$!" >"$logs/$count.pid"
}
step cargo fmt --all --check
step bash tests/comments.sh
step bash tests/bash32.sh
step bash tests/lines.sh
step bash tests/arch.sh
step bash tests/public.sh
step bash tests/docs.sh
step bash tests/pages.sh
step bash tests/dependencies.sh
step cargo test --workspace --locked
step bash tests/cli.sh
if command -v cargo-deny >/dev/null; then step cargo deny check; else failed="$failed
  cargo deny check: install cargo-deny"; fi
for n in $(seq 1 "$count"); do
	code=0
	wait "$(cat "$logs/$n.pid")" || code=$?
	printf '\n== %s\n' "$(cat "$logs/$n.name")"
	cat "$logs/$n.txt"
	[ "$code" = 0 ] || failed="$failed
  $(cat "$logs/$n.name")"
done
if [ -n "$failed" ]; then
	printf '\nall: these checks failed:%s\n' "$failed"
	exit 1
fi
printf '\nall: every check passed\n'
