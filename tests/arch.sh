#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
baseline="$root/tests/arch-baseline.txt"
cd "$root"
sources() { git ls-files "$@" | grep -E '\.rs$' | grep -vE '(^|/)tests(\.rs|/)'; }
count() { grep -ciE "$1" "$2" || true; }
ids="$(sed -nE 's/^ *id: "([a-z-]+)",$/\1/p' crates/providers/src/agents/adapters/*.rs | paste -sd '|' -)"
current() {
	for f in $(sources crates/base/src crates/engine/src crates/projects/src crates/health/src crates/stack/src | grep -v '/adapters/'); do
		text="$(sed -E 's/([a-z0-9])(Claude|Codex|Cursor|Co[Pp]ilot|Anti[Gg]ravity|Agy|Grok|Open[Cc]ode|Gemini)/\1 \2/g; s/([Cc]laude|[Cc]odex|[Cc]ursor|[Cc]o[Pp]ilot|[Aa]nti[Gg]ravity|[Aa]gy|[Gg]rok|[Oo]pen[Cc]ode|[Gg]emini)([A-Z])/\1 \2/g' "$f")"
		n="$(printf '%s\n' "$text" | grep -ciE '(^|[^a-z0-9])('"$ids"'|agy|gemini)([^a-z0-9]|$)' || true)"
		[ "$n" -gt 0 ] && printf 'agent-name %s %s\n' "$n" "$f"
	done
	for f in $(sources crates | grep -vE '^crates/(engine|base)/'); do
		n="$(count '(fs::write|fs::rename|fs::remove_file|fs::remove_dir|fs::remove_dir_all|fs::copy|fs::create_dir|fs::create_dir_all|unix::fs::symlink|safe_write::write|File::create|OpenOptions)\b' "$f")"
		[ "$n" -gt 0 ] && printf 'write %s %s\n' "$n" "$f"
	done
	true
}
total() { echo "$(grep -c . "$baseline" || true) files hold old exceptions"; }
over() {
	case "$4" in
	agent-name) echo "arch: $1 names an agent $2 times, the limit is $3. Put agent knowledge in an adapters/ file." ;;
	write) echo "arch: $1 writes or removes files $2 times, the limit is $3. Only Engine and base write files: call an Engine job." ;;
	esac
}
. tests/ratchet.sh
ratchet arch 0 "an old exception got smaller" "${1:-}"
layers="base stack projects providers engine health"
before=""
for c in $layers cli mcp ui; do
	for d in $(sed -nE 's/^whystack-([a-z]+) *(=|\.).*/\1/p; s/^\[(dev-|build-)?dependencies\.whystack-([a-z]+)\].*/\2/p' "crates/$c/Cargo.toml" | sort -u); do
		case " $before " in
		*" $d "*) ;;
		*) echo "arch: crates/$c uses whystack-$d. A crate uses only the crates before it: $layers, then cli, mcp, ui." >&2; fail=1 ;;
		esac
	done
	case " $layers " in *" $c "*) before="$before $c" ;; esac
done
[ "$fail" = 0 ] && echo "arch: crate layers hold, no new agent name outside adapters, and no new file write outside Engine and base"
exit "$fail"
