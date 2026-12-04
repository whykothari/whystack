#!/bin/bash
set -euo pipefail
exec </dev/null

repo="$(cd "$(dirname "$0")/../.." && pwd -P)"
real_claude="$(command -v claude || true)"
work="$(mktemp -d "${TMPDIR:-/tmp}/whystack-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT
work="$(cd "$work" && pwd -P)"
mkdir -p "$work/share/whystack"
mkdir -p "$work/share/whystack/app"
cp -R "$repo/app/bin" "$repo/.claude-plugin" "$repo/.agents" "$work/share/whystack/"
cp -R "$repo/app/plugin" "$work/share/whystack/app/"
whystack="$work/share/whystack/bin/whystack"
[ -d "$repo/stack/roles" ] || { echo "cli.sh needs the stack: git clone https://github.com/whykothari/whystack-default.git $repo/stack"; exit 1; }
export WHYSTACK_DEFAULT_STACK="$repo/stack"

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
row() { sqlite3 "$HOME/.whystack/state/whystack.db" "SELECT json_extract(data, '\$.$2') FROM projects WHERE dir = '$1'" 2>/dev/null || true; }
has_row() { [ -n "$(sqlite3 "$HOME/.whystack/state/whystack.db" "SELECT 1 FROM projects WHERE dir = '$1'" 2>/dev/null)" ]; }
row_set() { sqlite3 "$HOME/.whystack/state/whystack.db" "UPDATE projects SET data = json_set(data, '\$.$2', json('$3')) WHERE dir = '$1'"; }

mkdir -p "$work/bin"
cargo build --quiet --manifest-path "$repo/Cargo.toml" -p whystack-cli
cp "$repo/target/debug/whystack-cli" "$work/bin/whystack-cli"
ln -s "$whystack" "$work/bin/whystack"
export WHYSTACK_VAULT=off
for tool in claude codex; do
	cat >"$work/bin/$tool" <<EOF
#!/bin/bash
printf '%s\n' "\$*" >>"$work/$tool.log"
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
}
new_repo() {
	mkdir -p "$1"
	git -C "$1" init -q
	git -C "$1" config user.email test@example.com
	git -C "$1" config user.name test
}

. "$repo/app/tests/cli-home.sh"
. "$repo/app/tests/cli-files.sh"
. "$repo/app/tests/cli-modes.sh"
. "$repo/app/tests/cli-health.sh"

[ "$fails" -eq 0 ] || { printf '%s checks failed\n' "$fails"; exit 1; }
echo "all checks pass"
