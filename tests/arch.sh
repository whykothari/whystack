#!/bin/bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
baseline="$root/tests/arch-baseline.txt"
cd "$root"
sources() { git ls-files "$@" | grep -E '\.rs$' | grep -vE '(^|/)tests(\.rs|/)'; }
unread() { echo "arch: cannot read $1" >&2; exit 2; }
current() {
	for f in $(sources crates/engine/src crates/projects/src crates/health/src crates/stack/src | grep -v '/adapters/'); do
		text="$(sed -E 's/([a-z0-9])(Claude|Codex|Cursor|Co[Pp]ilot|Anti[Gg]ravity|Agy|Grok|Open[Cc]ode|Gemini)/\1 \2/g; s/([Cc]laude|[Cc]odex|[Cc]ursor|[Cc]o[Pp]ilot|[Aa]nti[Gg]ravity|[Aa]gy|[Gg]rok|[Oo]pen[Cc]ode|[Gg]emini)([A-Z])/\1 \2/g' "$f")" || unread "$f"
		n="$(printf '%s\n' "$text" | grep -ciE '(^|[^a-z0-9])(claude|codex|cursor|copilot|antigravity|agy|grok|opencode|gemini)([^a-z0-9]|$)')" || [ "$?" = 1 ] || unread "$f"
		[ "$n" -gt 0 ] && printf 'agent-name %s %s\n' "$n" "$f"
	done
	for f in $(sources crates | grep -vE '^crates/(engine|base)/'); do
		text="$(awk '/^[[:space:]]*(pub )?use / && /\{/ && !/\}/ { buf = $0; j = 1; next } j { buf = buf " " $0; if (/\}/) { print buf; j = 0 } next } { print }' "$f")" || unread "$f"
		n="$(printf '%s\n' "$text" | grep -ciE '(fs::write|fs::rename|fs::remove_file|fs::remove_dir|fs::remove_dir_all|fs::copy|fs::create_dir|fs::create_dir_all|unix::fs::symlink|safe_write::write|File::create|File::create_new|OpenOptions|fs::\{[^}]*\b(write|rename|remove_file|remove_dir|remove_dir_all|copy|create_dir|create_dir_all|symlink))\b')" || [ "$?" = 1 ] || unread "$f"
		[ "$n" -gt 0 ] && printf 'write %s %s\n' "$n" "$f"
	done
	true
}
if [ "${1:-}" = "--update" ]; then
	current >"$baseline"
	echo "arch: baseline updated, $(grep -c . "$baseline" || true) files hold old exceptions"
	exit 0
fi
[ -f "$baseline" ] || : >"$baseline"
now="$(current)"
fail=0
set -f
IFS='
'
for row in $now; do
	IFS=' '
	set -- $row
	rule="$1" n="$2" f="$3"
	allowed="$(awk -v r="$rule" -v f="$f" '$1 == r && $3 == f { print $2 }' "$baseline")"
	allowed="${allowed:-0}"
	if [ "$n" -gt "$allowed" ]; then
		case "$rule" in
		agent-name) echo "arch: $f names an agent $n times, the limit is $allowed. Put agent knowledge in an adapters/ file." >&2 ;;
		write) echo "arch: $f writes or removes files $n times, the limit is $allowed. Only Engine and base write files: call an Engine job." >&2 ;;
		esac
		fail=1
	fi
done
IFS=' 	
'
set +f
if [ "$fail" = 0 ] && [ "$now" != "$(cat "$baseline")" ]; then
	echo "arch: an old exception got smaller. Run tests/arch.sh --update and commit the new baseline." >&2
	fail=1
fi
edges="$(cargo tree --workspace --locked --offline --all-features --no-dedupe -e normal,build,dev --target all --depth 1 --prefix depth --format '{p}' 2>/dev/null || cargo tree --workspace --locked --all-features --no-dedupe -e normal,build,dev --target all --depth 1 --prefix depth --format '{p}')" || { echo "arch: cargo tree failed, so the crate layers cannot be read" >&2; exit 2; }
layers="base stack projects providers engine health"
before=""
for c in $layers cli mcp ui; do
	uses="$(printf '%s\n' "$edges" | awk -v c="whystack-$c" '/^0/ { cur = substr($1, 2) } /^1whystack-/ && cur == c { print substr($1, 11) }' | sort -u)"
	for d in $uses; do
		case " $before " in
		*" $d "*) ;;
		*) echo "arch: crates/$c uses whystack-$d. A crate uses only the crates before it: $layers, then cli, mcp, ui." >&2; fail=1 ;;
		esac
	done
	case " $layers " in *" $c "*) before="$before $c" ;; esac
done
[ "$fail" = 0 ] && echo "arch: crate layers hold, no new agent name outside adapters, and no new file write outside Engine and base"
exit "$fail"
