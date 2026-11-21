#!/bin/bash
# cli.sh: test the whystack command in a scratch HOME, with stand-in claude and codex commands.
# It covers init, link, mode, allow, and migrate. It never touches the real HOME.
# It needs git, jq, perl, python3 3.11 or later, and chezmoi. Written for the bash 3.2 that macOS ships.
set -euo pipefail

repo="$(cd "$(dirname "$0")/../.." && pwd -P)"
whystack="$repo/app/bin/whystack"
work="$(mktemp -d "${TMPDIR:-/tmp}/whystack-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT
work="$(cd "$work" && pwd -P)"

fails=0
pass() { printf 'ok   %s\n' "$1"; }
fail() { printf 'FAIL %s\n' "$1"; fails=$((fails + 1)); }
expect() { # expect <name> <command...>: the command must exit 0
	local name="$1"
	shift
	if "$@" >"$work/out" 2>&1; then pass "$name"; else fail "$name"; sed 's/^/     /' "$work/out"; fi
}
refuse() { # refuse <name> <command...>: the command must exit with an error
	local name="$1"
	shift
	if "$@" >"$work/out" 2>&1; then fail "$name"; sed 's/^/     /' "$work/out"; else pass "$name"; fi
}
has() { grep -qF -- "$2" "$1"; }

# The stand-ins log each call and answer the list commands with empty lists.
mkdir -p "$work/bin"
for tool in claude codex; do
	cat >"$work/bin/$tool" <<EOF
#!/bin/bash
printf '%s\n' "\$*" >>"$work/$tool.log"
case "\$*" in
	*"list --json"*) echo '[]' ;;
esac
exit 0
EOF
	chmod +x "$work/bin/$tool"
done

fresh() { # fresh <name>: a new scratch HOME
	export HOME="$work/$1" XDG_CONFIG_HOME="$work/$1/.config" XDG_STATE_HOME="$work/$1/.local/state"
	unset WHYSTACK_HOME
	mkdir -p "$HOME"
	export PATH="$work/bin:$PATH"
}
new_repo() { # new_repo <folder>: an empty git repo
	mkdir -p "$1"
	git -C "$1" init -q
	git -C "$1" config user.email test@example.com
	git -C "$1" config user.name test
}

# --- A new home -------------------------------------------------------------
fresh new
refuse "init with no terminal and no choice stops" "$whystack" init </dev/null
expect "init --default makes the home" "$whystack" init --default
[ -d "$HOME/.whystack/roles/core" ] && pass "the home has roles/core" || fail "the home has roles/core"
[ ! -d "$HOME/.whystack/.git" ] && pass "the home has no git" || fail "the home has no git"
expect "check passes in the home" "$whystack" check
expect "link passes" "$whystack" link
[ -L "$HOME/.agents/skills/unslop" ] && pass "link adds a core skill" || fail "link adds a core skill"
[ ! -e "$HOME/.agents/skills/engineering" ] && pass "link adds no role skill" || fail "link adds no role skill"
has "$work/claude.log" "plugin marketplace add" && pass "link adds the marketplace to Claude" || fail "link adds the marketplace to Claude"

# --- Modes ------------------------------------------------------------------
p="$work/project"
new_repo "$p"
mkdir -p "$p/sub"
expect "mode engineering from a sub-folder" "$whystack" mode engineering "$p/sub"
has "$p/.whystack/config.toml" 'mode = "engineering"' && pass "the pick is at the top of the repo" || fail "the pick is at the top of the repo"
jq -e '.enabledPlugins["engineering@whystack-home"] == true' "$p/.claude/settings.local.json" >/dev/null &&
	pass "Claude gets the engineering plugin" || fail "Claude gets the engineering plugin"
has "$p/.codex/config.toml" '"engineering@whystack-home"' && pass "Codex gets the engineering plugin" || fail "Codex gets the engineering plugin"
"$whystack" mode "$p" >"$work/out" 2>&1
has "$work/out" "uses the mode engineering" && pass "mode with a folder shows the mode" || fail "mode with a folder shows the mode"
refuse "mode with an unknown name stops" "$whystack" mode no-such-mode "$p"
expect "allow adds a domain" "$whystack" allow example.com "$p"
jq -e '.sandbox.network.allowedDomains | index("example.com")' "$p/.claude/settings.local.json" >/dev/null &&
	pass "the domain reaches Claude" || fail "the domain reaches Claude"

# A tracked project file with keys other than mode needs --yes, as it can come from someone else.
git -C "$p" add .whystack/config.toml
git -C "$p" commit -qm pick
printf '\n[claude]\nmodel = "x"\n' >>"$p/.whystack/config.toml"
refuse "a changed tracked file needs --yes" "$whystack" mode design "$p" </dev/null
has "$p/.whystack/config.toml" 'mode = "engineering"' && pass "a refused switch changes nothing" || fail "a refused switch changes nothing"
expect "--yes applies it" "$whystack" mode --yes design "$p" </dev/null
jq -e '.model == "x"' "$p/.claude/settings.local.json" >/dev/null && pass "the project key wins" || fail "the project key wins"
expect "mode none removes the mode" "$whystack" mode none "$p"
jq -e '.enabledPlugins // {} | has("design@whystack-home") | not' "$p/.claude/settings.local.json" >/dev/null &&
	pass "none takes out the plugins" || fail "none takes out the plugins"

# --- Migrate ----------------------------------------------------------------
# An older setup: the stack in a clone, the state in ~/.local/state/whystack, with a project state that has no dir file.
fresh old
o="$work/old-project"
new_repo "$o"
mkdir -p "$o/.agents"
printf '[network]\nallow = ["old.example"]\n' >"$o/.agents/stack.toml"
old="$XDG_STATE_HOME/whystack"
mkdir -p "$old/use/$(printf '%s' "$o" | tr '/' '_')" "$old/plugins" "$HOME/.config/whystack"
echo engineering >"$old/use/$(printf '%s' "$o" | tr '/' '_')/name"
echo "old line" >"$old/changelog"
echo x >"$old/plugins/whystack.engineering"
printf '%s\n' "$repo" >"$HOME/.config/whystack/repo"
printf '%s\n' "$work" >"$HOME/.config/whystack/workspaces"
refuse "migrate with no terminal needs --yes" "$whystack" migrate </dev/null
[ -d "$old/use" ] && pass "a refused migrate changes nothing" || fail "a refused migrate changes nothing"
expect "migrate --yes" "$whystack" migrate --yes </dev/null
h="$HOME/.whystack"
[ -d "$h/roles" ] && pass "migrate makes the home" || fail "migrate makes the home"
[ -f "$h/projects/$(printf '%s' "$o" | tr '/' '-')/name" ] && pass "migrate moves the project state" || fail "migrate moves the project state"
has "$h/state/changelog" "old line" && pass "migrate keeps the changelog" || fail "migrate keeps the changelog"
[ -d "$h/state/old/plugins" ] && pass "the old plugin hashes go to state/old" || fail "the old plugin hashes go to state/old"
[ -f "$h/state/workspaces" ] && pass "migrate moves the workspaces" || fail "migrate moves the workspaces"
[ ! -e "$old" ] && pass "the old state folder is gone" || fail "the old state folder is gone"
has "$o/.whystack/config.toml" "old.example" && pass "migrate copies the old domains" || fail "migrate copies the old domains"
jq -e '.enabledPlugins["engineering@whystack-home"] == true' "$o/.claude/settings.local.json" >/dev/null &&
	pass "migrate applies the mode again" || fail "migrate applies the mode again"
"$whystack" migrate </dev/null >"$work/out" 2>&1
has "$work/out" "Nothing to migrate" && pass "a second migrate does nothing" || fail "a second migrate does nothing"

[ "$fails" -eq 0 ] || { printf '%s checks failed\n' "$fails"; exit 1; }
echo "all checks pass"
