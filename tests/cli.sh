#!/bin/bash
set -euo pipefail
exec </dev/null

parts="home spaces files dry modes versions worktrees registries health"
part="${1:-}"
repo="$(cd "$(dirname "$0")/.." && pwd -P)"
work="$(mktemp -d "${TMPDIR:-/tmp}/whystack-test.XXXXXX")"
trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$work"' EXIT
work="$(cd "$work" && pwd -P)"
mkdir -p "$work/bin"
built="${2:-}"
if [ -z "$built" ]; then
	cargo build --quiet --manifest-path "$repo/Cargo.toml" -p whystack-cli -p whystack-mcp -p whystack-ui
	built="$repo/target/debug"
fi
cp "$built/whystack-cli" "$built/whystack-mcp" "$work/bin/"
server="$built/page-server"
[ -f "$server" ] || server="$built/whystack-ui"
cp "$server" "$work/bin/page-server"

if [ -z "$part" ]; then
	failed=""
	for p in $parts; do
		bash "$repo/tests/cli.sh" "$p" "$work/bin" >"$work/$p.txt" 2>&1 &
		echo "$!" >"$work/$p.pid"
	done
	for p in $parts; do
		wait "$(cat "$work/$p.pid")" || failed="$failed $p"
		printf '%s:\n' "$p"
		cat "$work/$p.txt"
	done
	[ -z "$failed" ] || { printf 'these parts failed:%s. Run one part with: bash tests/cli.sh <part>\n' "$failed"; exit 1; }
	echo "all checks pass"
	exit 0
fi
case " $parts " in *" $part "*) ;; *) echo "cli.sh has no part $part. The parts are: $parts"; exit 2 ;; esac

mkdir -p "$work/share/whystack"
cp -R "$repo/bin" "$repo/.claude-plugin" "$repo/.agents" "$repo/plugins" "$work/share/whystack/"
whystack="$work/share/whystack/bin/whystack"
[ -d "$repo/registry/roles" ] || { echo "cli.sh needs the registry: git clone https://github.com/whykothari/whystack-registry.git $repo/registry"; exit 1; }
export WHYSTACK_DEFAULT_STACK="$repo/registry"

fails=0
pass() { printf 'ok   %s\n' "$1"; }
fail() { printf 'FAIL %s\n' "$1"; fails=$((fails + 1)); }
expect() {
	local name="$1"
	shift
	if "$@" >"$work/out" 2>&1; then pass "$name"; else fail "$name"; sed 's/^/     /' "$work/out"; fi
}
refuse() {
	local name="$1"
	shift
	if "$@" >"$work/out" 2>&1; then fail "$name"; sed 's/^/     /' "$work/out"; else pass "$name"; fi
}
has() { grep -qF -- "$2" "$1"; }
row() { sqlite3 "$HOME/.whystack/state/whystack.db" "SELECT json_extract(data, '\$.$2') FROM project_modes WHERE dir = '$1'" 2>/dev/null || true; }
has_row() { [ -n "$(sqlite3 "$HOME/.whystack/state/whystack.db" "SELECT 1 FROM project_modes WHERE dir = '$1'" 2>/dev/null)" ]; }
row_set() { sqlite3 "$HOME/.whystack/state/whystack.db" "UPDATE project_modes SET data = jsonb_set(data, '\$.$2', json('$3')) WHERE dir = '$1'"; }

ln -s "$whystack" "$work/bin/whystack"
export WHYSTACK_VAULT=off
for tool in claude codex; do
	cat >"$work/bin/$tool" <<EOF
#!/bin/bash
printf '%s\n' "\$*" >>"$work/$tool.log"
if [ -f "$work/fail-run" ] && [[ "\$*" == *"\$(cat "$work/fail-run")"* ]]; then exit 1; fi
case "\$*" in
	*"plugin list --json"*) cat "$work/claude-list" 2>/dev/null || echo '[]' ;;
	*"list --json"*) echo '[]' ;;
	*"marketplace add $work/share/whystack"*) [ ! -f "$work/fail-add" ] || exit 1 ;;
esac
exit 0
EOF
	chmod +x "$work/bin/$tool"
done

fresh() {
	export HOME="$work/$1" XDG_CONFIG_HOME="$work/$1/.config" XDG_STATE_HOME="$work/$1/.local/state"
	unset WHYSTACK_HOME
	mkdir -p "$HOME"
	export PATH="$work/bin:$PATH"
	connect "$XDG_STATE_HOME/whystack" "$HOME/.whystack/state"
}
connect() {
	local all='["claude","codex","cursor","copilot","antigravity"]' dir
	for dir in "$@"; do
		mkdir -p "$dir"
		printf '{"connected":%s,"seen":%s,"events":[],"moved":[]}\n' "${CONNECTED:-$all}" "$all" >"$dir/connected.json"
	done
}
new_repo() {
	mkdir -p "$1"
	git -C "$1" init -q
	git -C "$1" config user.email test@example.com
	git -C "$1" config user.name test
}

tree_sum() {
	python3 - "$1" <<'EOF'
import hashlib, os, stat, sys
for top, dirs, files in os.walk(sys.argv[1]):
    dirs.sort()
    for name in sorted(dirs + files):
        path = os.path.join(top, name)
        mode = os.lstat(path).st_mode
        if stat.S_ISREG(mode):
            print(path, hashlib.sha256(open(path, "rb").read()).hexdigest())
        else:
            print(path, os.readlink(path) if stat.S_ISLNK(mode) else "")
EOF
}
claude_with_servers() {
	printf '#!/bin/bash\n' >"$work/bin/claude"
	cat >>"$work/bin/claude" <<'EOF2'
printf '%s\n' "$*" >>"${CLAUDE_CONFIG_DIR:-$HOME}/claude.log"
f="${CLAUDE_CONFIG_DIR:-$HOME}/.claude.json"
[ -f "$f" ] || echo '{}' >"$f"
case "$*" in
	*"list --json"*) echo '[]' ;;
	"mcp remove --scope local "*)
		jq --arg d "$PWD" --arg s "$5" 'del(.projects[$d].mcpServers[$s])' "$f" >"$f.t" && mv "$f.t" "$f" ;;
esac
exit 0
EOF2
	chmod +x "$work/bin/claude"
}

. "$repo/tests/cli-$part.sh"

[ "$fails" -eq 0 ] || { printf '%s checks failed\n' "$fails"; exit 1; }
echo "every $part check passes"
