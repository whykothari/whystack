#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
ledger=crates/ui/DEPENDENCIES.md
members="$(cargo tree --workspace --locked --offline --depth 0 --prefix none --format '{p}' 2>/dev/null || cargo tree --workspace --locked --depth 0 --prefix none --format '{p}')" || exit 1
members="$(printf '%s\n' "$members" | awk 'NF' | sort -u)"
[ -n "$members" ] || { echo "dependencies: cargo tree listed no workspace crate" >&2; exit 1; }
built="$(for t in aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-musl aarch64-unknown-linux-musl; do
	cargo tree --workspace --locked --offline --all-features -e normal,build,dev --target "$t" --prefix none --format '{p}' 2>/dev/null || cargo tree --workspace --locked --all-features -e normal,build,dev --target "$t" --prefix none --format '{p}' || exit 1
done | sed 's/ (\*)$//' | grep -vxF "$members" | awk '{ print $1 }' | sort -u)"
rows="$(awk -F'|' '/^\| *Crate *\|/ { c = 1; next } !/^\|/ { c = 0 } c && $2 !~ /^ *-+ *$/ { gsub(/ /, "", $2); print $2 }' "$ledger" | sort -u)"
locked="$(awk 'BEGIN { RS = "" } { match($0, /name = "[^"]+"/); print substr($0, RSTART + 8, RLENGTH - 9) }' Cargo.lock | sort -u)"
fail=0
unlisted="$(comm -23 <(printf '%s\n' "$built") <(printf '%s\n' "$rows"))" || { echo "dependencies: comm failed on the build list" >&2; exit 1; }
stale="$(comm -13 <(printf '%s\n' "$locked") <(printf '%s\n' "$rows"))" || { echo "dependencies: comm failed on Cargo.lock" >&2; exit 1; }
for c in $unlisted; do
	echo "dependencies: the build uses the crate $c, but $ledger has no row for it. Ask before you add a crate, then add its row." >&2
	fail=1
done
for c in $stale; do
	echo "dependencies: $ledger has a row for the crate $c, which is not in Cargo.lock. Remove the row." >&2
	fail=1
done
[ "$fail" = 0 ] && echo "dependencies: each of the $(printf '%s\n' "$built" | grep -c .) crates in the build and the tests has a row in $ledger"
exit "$fail"
