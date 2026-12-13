#!/bin/bash
set -euo pipefail
exec </dev/null

repo="$(cd "$(dirname "$0")/../.." && pwd -P)"
real_claude="$(command -v claude || true)"
work="$(mktemp -d "${TMPDIR:-/tmp}/whystack-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT
work="$(cd "$work" && pwd -P)"
mkdir -p "$work/share/whystack"
cp -R "$repo/app/bin" "$repo/app/skeleton" "$work/share/whystack/"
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

fresh new
refuse "init with no terminal and no choice stops" "$whystack" init </dev/null
expect "init --default makes the home" "$whystack" init --default
[ -d "$HOME/.whystack/stack/roles/core" ] && pass "the home has stack/roles/core" || fail "the home has stack/roles/core"
[ -d "$HOME/.whystack/stack/.git" ] && pass "the stack is a git clone" || fail "the stack is a git clone"
expect "check passes in the home" "$whystack" check
typed="$HOME/.whystack/stack/roles/core/core/plugin.json"
cp "$typed" "$work/typed.json"
jq '.extensions["com.whykothari.whystack"]["plugin-type"] = "tool"' "$work/typed.json" >"$typed"
refuse "check stops a plugin-type that differs from the folder" "$whystack" check
has "$work/out" "does not match its folder" && pass "check names the folder of the plugin-type" || fail "check names the folder of the plugin-type"
jq '.extensions["com.whykothari.whystack"]["plugin-type"] = "tol"' "$work/typed.json" >"$typed"
refuse "check stops an unknown plugin-type" "$whystack" check
jq '.extensions["com.whykothari.whystack"]["plugin-type"] = "role"' "$work/typed.json" >"$typed"
expect "check passes a plugin-type that matches the folder" "$whystack" check
cp "$work/typed.json" "$typed"
expect "link passes" "$whystack" link
[ -L "$HOME/.agents/skills/unslop" ] && pass "link adds a core skill" || fail "link adds a core skill"
[ ! -e "$HOME/.agents/skills/engineering" ] && pass "link adds no role skill" || fail "link adds no role skill"
has "$work/claude.log" "plugin marketplace add" && pass "link adds the marketplace to Claude" || fail "link adds the marketplace to Claude"
has "$HOME/.codex/config.toml" 'project_root_markers = [".git", ".whystack"]' &&
	pass "link tells Codex that .whystack marks a project top" || { fail "link tells Codex that .whystack marks a project top"; grep -n root_markers "$HOME/.codex/config.toml"; }

mkdir -p "$work/collection/roles/mine/skills/mine"
printf -- '---\nname: mine\ndescription: x\n---\n' >"$work/collection/roles/mine/skills/mine/SKILL.md"
ln -s "$work/collection/roles/mine/skills/mine" "$HOME/.agents/skills/mine"
expect "link again" "$whystack" link
[ -L "$HOME/.agents/skills/mine" ] && pass "link keeps a skill link of your own" || fail "link keeps a skill link of your own"

st="$HOME/.whystack/stack"
case "$(readlink "$HOME/.agents/skills/unslop")" in */skills-registry/unslop) pass "a core skill links to skills-registry" ;; *) fail "a core skill links to skills-registry" ;; esac
[ -f "$st/roles/marketing/cmo/skills/cmo/SKILL.md" ] && [ ! -L "$st/roles/marketing/cmo/skills/cmo" ] && pass "link copies the skill of a sub-role into its own plugin" || fail "link copies the skill of a sub-role into its own plugin"
[ ! -e "$st/roles/marketing/marketing/skills/unslop" ] && pass "a role gets no skill that it does not list" || fail "a role gets no skill that it does not list"
jq -e '.plugins[] | select(.name == "cmo") | .source == "./roles/marketing/cmo" and (.dependencies | index("canva") != null)' "$st/.claude-plugin/marketplace.json" >/dev/null &&
	pass "a sub-role is a plugin with its own dependencies" || fail "a sub-role is a plugin with its own dependencies"
[ -z "$(git -C "$st" status --porcelain)" ] && pass "link makes the same copies that git keeps" || fail "link makes the same copies that git keeps: $(git -C "$st" status --porcelain)"
expect "refresh --check names no role after link" test -z "$("$whystack" refresh --check)"
printf '\nmore\n' >>"$st/skills-registry/logo/SKILL.md"
"$whystack" refresh --check >"$work/stale"
grep -qx marketing "$work/stale" && grep -qx cmo "$work/stale" && ! grep -qx engineering "$work/stale" &&
	pass "refresh --check names each mode whose copy is old" || fail "refresh --check names each mode whose copy is old"
expect "check warns about an old copy" "$whystack" check
has "$work/out" "mode cmo needs Refresh" && pass "the warning names the mode" || fail "the warning names the mode"
echo edit >>"$st/roles/marketing/cmo/skills/cmo/SKILL.md"
expect "refresh copies a mode" "$whystack" refresh cmo
cmp -s "$st/skills-registry/logo/SKILL.md" "$st/roles/marketing/cmo/skills/logo/SKILL.md" && pass "refresh copies the new text" || fail "refresh copies the new text"
! has "$st/roles/marketing/cmo/skills/cmo/SKILL.md" edit && pass "refresh overwrites an edited copy" || fail "refresh overwrites an edited copy"
! cmp -s "$st/skills-registry/logo/SKILL.md" "$st/roles/marketing/marketing/skills/logo/SKILL.md" && pass "refresh of a sub-role leaves its role" || fail "refresh of a sub-role leaves its role"
refuse "refresh stops on an unknown mode" "$whystack" refresh nope
refuse "refresh stops on core" "$whystack" refresh core
git -C "$st" checkout -q -- skills-registry
cmo_toml="$st/roles/marketing/cmo/cmo.toml"
cp "$cmo_toml" "$work/cmo.toml"
printf 'skills = ["cmo", "gone"]\n' >"$cmo_toml"
refuse "check stops on a skill that is not on the shelf" "$whystack" check
has "$work/out" "skill gone (not in skills-registry/)" && pass "check names the missing skill" || fail "check names the missing skill"
refuse "refresh stops on a skill that is not on the shelf" "$whystack" refresh cmo
printf 'skills = ["logo"]\n' >"$cmo_toml"
refuse "check stops when a mode does not list its own skill" "$whystack" check
has "$work/out" "skills must list cmo" && pass "check names the own skill" || fail "check names the own skill"
cp "$work/cmo.toml" "$cmo_toml"
mkdir -p "$st/roles/marketing/config"
refuse "check stops on the old config/ layout" "$whystack" check
has "$work/out" "this is the old layout" && pass "check names the old config/ folder" || fail "check names the old config/ folder"
rmdir "$st/roles/marketing/config"
mkdir -p "$st/roles/marketing/stray"
refuse "check stops on a mode folder with no TOML file" "$whystack" check
has "$work/out" "needs stray.toml" && pass "check names the TOML file of the folder" || fail "check names the TOML file of the folder"
rmdir "$st/roles/marketing/stray"
mkdir -p "$st/mcp-registry"
echo '{"$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json", "mcpServers": {"other": {"type": "streamable-http", "url": "https://mcp.example.com/mcp"}}}' >"$st/mcp-registry/srv.json"
refuse "check stops on a shelf server named unlike its file" "$whystack" check
has "$work/out" "must hold one server, named like the file" && pass "check names the shelf file" || fail "check names the shelf file"
rm -rf "$st/mcp-registry"
printf '\nmcp = ["nope"]\n' >>"$cmo_toml"
refuse "check stops on a server that is not on the shelf" "$whystack" check
has "$work/out" "MCP server nope (not in mcp-registry/)" && pass "check names the missing server" || fail "check names the missing server"
cp "$work/cmo.toml" "$cmo_toml"
expect "link copies the roles again" "$whystack" link

p="$work/project"
new_repo "$p"
mkdir -p "$p/sub"
expect "mode engineering from a sub-folder" "$whystack" mode engineering "$p/sub"
has "$p/.whystack/config.toml" 'mode = "engineering"' && pass "the pick is at the top of the repo" || fail "the pick is at the top of the repo"
jq -e '.enabledPlugins["engineering@whystack"] == true' "$p/.claude/settings.local.json" >/dev/null &&
	pass "Claude gets the engineering plugin" || fail "Claude gets the engineering plugin"
has "$p/.codex/config.toml" '"engineering@whystack"' && pass "Codex gets the engineering plugin" || fail "Codex gets the engineering plugin"
"$whystack" mode "$p" >"$work/out" 2>&1
has "$work/out" "uses the mode engineering" && pass "mode with a folder shows the mode" || fail "mode with a folder shows the mode"
refuse "mode with an unknown name stops" "$whystack" mode no-such-mode "$p"
expect "allow adds a domain" "$whystack" allow example.com "$p"
jq -e '.sandbox.network.allowedDomains | index("example.com")' "$p/.claude/settings.local.json" >/dev/null &&
	pass "the domain reaches Claude" || fail "the domain reaches Claude"

git -C "$p" add .whystack/config.toml
git -C "$p" commit -qm pick
printf '\n[claude]\nmodel = "x"\n' >>"$p/.whystack/config.toml"
refuse "a changed tracked file needs --yes" "$whystack" mode design "$p" </dev/null
has "$p/.whystack/config.toml" 'mode = "engineering"' && pass "a refused switch changes nothing" || fail "a refused switch changes nothing"
approval() { "$whystack" mode --check design "$p" 2>&1 | sed -n 's/^whystack: approval: //p'; }
sum="$(approval)"
[ -n "$sum" ] && pass "--check prints the approval sum" || fail "--check prints the approval sum"
printf '# later\n' >>"$p/.whystack/config.toml"
refuse "--yes-for stops when a file changed after the check" "$whystack" mode --yes-for "$sum" design "$p" </dev/null
has "$work/out" "approve: .whystack/config.toml" && pass "--yes-for names the changed file" || fail "--yes-for names the changed file"
expect "--yes-for applies the checked files" "$whystack" mode --yes-for "$(approval)" design "$p" </dev/null
expect "--yes applies it" "$whystack" mode --yes design "$p" </dev/null
jq -e '.model == "x"' "$p/.claude/settings.local.json" >/dev/null && pass "the project key wins" || fail "the project key wins"
expect "mode none removes the mode" "$whystack" mode none "$p"
jq -e '.enabledPlugins // {} | has("design@whystack") | not' "$p/.claude/settings.local.json" >/dev/null &&
	pass "none takes out the plugins" || fail "none takes out the plugins"

f="$work/fresh-allow"
new_repo "$f"
expect "allow in a new repo" "$whystack" allow fresh.example "$f"
has "$f/.whystack/config.toml" "fresh.example" && pass "allow makes the config file" || fail "allow makes the config file"

new_repo "$work/a-b/c"
new_repo "$work/a/b-c"
expect "mode in the first of two look-alike paths" "$whystack" mode engineering "$work/a-b/c"
expect "mode in the second of two look-alike paths" "$whystack" mode design "$work/a/b-c"
"$whystack" mode "$work/a-b/c" >"$work/out" 2>&1
has "$work/out" "uses the mode engineering" && pass "look-alike paths keep their own mode" || fail "look-alike paths keep their own mode"

c="$work/codex-tracked"
new_repo "$c"
mkdir -p "$c/.codex"
printf 'model = "x"\n' >"$c/.codex/config.toml"
git -C "$c" add .codex/config.toml
git -C "$c" commit -qm codex
refuse "a tracked Codex file needs --yes" "$whystack" mode engineering "$c" </dev/null
[ ! -f "$c/.whystack/config.toml" ] && pass "a refused trust changes nothing" || fail "a refused trust changes nothing"
expect "--yes trusts the repo" "$whystack" mode --yes engineering "$c" </dev/null
has "$HOME/.codex/config.toml" "$c" && pass "Codex trusts the repo" || fail "Codex trusts the repo"

u="$work/codex-untrusted"
new_repo "$u"
printf '\n[projects."%s"]\ntrust_level = "untrusted"\n' "$u" >>"$HOME/.codex/config.toml"
expect "mode in an untrusted repo" "$whystack" mode engineering "$u"
has "$work/out" "untrusted" && pass "mode says the repo stays untrusted" || fail "mode says the repo stays untrusted"
python3 -c 'import sys, tomllib; sys.exit(0 if tomllib.load(open(sys.argv[1], "rb"))["projects"][sys.argv[2]]["trust_level"] == "untrusted" else 1)' "$HOME/.codex/config.toml" "$u" &&
	pass "the repo stays untrusted" || fail "the repo stays untrusted"

b="$work/bad-codex"
new_repo "$b"
mkdir -p "$b/.codex"
printf 'not = [valid\n' >"$b/.codex/config.toml"
refuse "a broken Codex file stops the switch" "$whystack" mode engineering "$b"
[ ! -f "$b/.claude/settings.local.json" ] && pass "a stopped switch writes no Claude file" || fail "a stopped switch writes no Claude file"

printf '\n[network]\nallow = ["role.example"]\n' >>"$HOME/.whystack/stack/roles/engineering/engineering/engineering.toml"
sub="$(ls "$HOME/.whystack/stack/roles/engineering/" | grep -vx engineering | head -n 1)"
sub_toml="$HOME/.whystack/stack/roles/engineering/$sub/$sub.toml"
printf '\n[network]\nallow = ["sub.example"]\n' >>"$sub_toml"
d="$work/domains"
new_repo "$d"
expect "mode with a sub-role" "$whystack" mode "$sub" "$d"
jq -e '.sandbox.network.allowedDomains | (index("role.example") == null) and (index("sub.example") != null)' "$d/.claude/settings.local.json" >/dev/null &&
	pass "a sub-role gets no domain from its role" || fail "a sub-role gets no domain from its role"
jq -e --arg s "$sub@whystack" '.enabledPlugins[$s] == true and (.enabledPlugins | has("engineering@whystack") | not)' "$d/.claude/settings.local.json" >/dev/null &&
	pass "a sub-role turns on its own plugin, not the role plugin" || fail "a sub-role turns on its own plugin, not the role plugin"

{ echo 'tools = []'; cat "$sub_toml"; } >"$work/sub.toml"
mv "$work/sub.toml" "$sub_toml"
refuse "check fails on the tools key" "$whystack" check

fresh "space home"
expect "init in a HOME with a space" "$whystack" init --default
expect "link in a HOME with a space" "$whystack" link
[ -L "$HOME/.agents/skills/unslop" ] && pass "link adds core skills from a path with a space" || fail "link adds core skills from a path with a space"
expect "check in a HOME with a space" "$whystack" check

l="$work/linked"
new_repo "$l"
mkdir -p "$work/elsewhere"
ln -s "$work/elsewhere" "$l/.claude"
refuse "a linked .claude folder stops mode" "$whystack" mode engineering "$l"
[ ! -e "$work/elsewhere/settings.local.json" ] && pass "no write goes through the link" || fail "no write goes through the link"
refuse "a linked .claude folder stops allow" "$whystack" allow x.example "$l"

t="$work/two-tracked"
new_repo "$t"
mkdir -p "$t/.codex" "$t/.whystack"
printf 'model = "x"\n' >"$t/.codex/config.toml"
printf 'mode = "engineering"\n\n[claude]\nmodel = "y"\n' >"$t/.whystack/config.toml"
git -C "$t" add .codex/config.toml .whystack/config.toml
git -C "$t" commit -qm two
expect "--check passes with files to approve" "$whystack" mode --check design "$t" </dev/null
has "$work/out" ".codex/config.toml" && has "$work/out" "approve: .whystack/config.toml" && pass "--check names both files" || fail "--check names both files"
[ ! -e "$t/.claude" ] && ! has "$HOME/.codex/config.toml" "$t" && pass "--check changes nothing" || fail "--check changes nothing"
b="$work/bad-json"
new_repo "$b"
mkdir -p "$b/.claude"
printf '{' >"$b/.claude/settings.local.json"
refuse "--check stops on a file that whystack cannot read" "$whystack" mode --check design "$b" </dev/null

o="$work/only-mode"
new_repo "$o"
mkdir -p "$o/.whystack" "$o/.codex"
printf 'mode = "engineering"\n\n[claude]\nmodel = "theirs"\n' >"$o/.whystack/config.toml"
printf 'model = "x"\n' >"$o/.codex/config.toml"
git -C "$o" add .whystack/config.toml .codex/config.toml
git -C "$o" commit -qm theirs
expect "--check lists each setting" "$whystack" mode --check design "$o" </dev/null
has "$work/out" 'setting: claude.model = "theirs"' && pass "--check shows the value of a setting" || fail "--check shows the value of a setting"
expect "--only-mode needs no --yes" "$whystack" mode --only-mode design "$o" </dev/null
! jq -e '.model == "theirs"' "$o/.claude/settings.local.json" >/dev/null 2>&1 && pass "--only-mode skips their settings" || fail "--only-mode skips their settings"
has "$o/.whystack/config.toml" 'model = "theirs"' && has "$o/.whystack/config.toml" 'mode = "design"' &&
	pass "--only-mode keeps their lines in the file" || fail "--only-mode keeps their lines in the file"
! has "$HOME/.codex/config.toml" "$o" && has "$work/out" "does not trust it in Codex" &&
	pass "--only-mode does not trust their Codex files" || fail "--only-mode does not trust their Codex files"
expect "--only-mode with --mcp-off" "$whystack" mode --only-mode design "$o" --mcp-off '["pencil"]' </dev/null
! has "$o/.whystack/config.toml" mcp_off && pass "--only-mode writes no mcp_off in their file" || fail "--only-mode writes no mcp_off in their file"
"$whystack" mode design "$o" </dev/null >"$work/out" 2>&1 && fail "--only-mode approves nothing" || pass "--only-mode approves nothing"
"$whystack" mode design "$t" </dev/null >"$work/out" 2>&1 && fail "two tracked files need --yes" || pass "two tracked files need --yes"
has "$work/out" ".codex/config.toml" && has "$work/out" "approve: .whystack/config.toml" && pass "whystack names both files" || fail "whystack names both files"
expect "one --yes approves both" "$whystack" mode --yes design "$t" </dev/null
has "$HOME/.codex/config.toml" "$t" && pass "Codex trusts the repo after one --yes" || fail "Codex trusts the repo after one --yes"

w="$work/allow-comment"
new_repo "$w"
mkdir -p "$w/.whystack"
printf '[network] # per-project domains\n  allow = ["a.example"]\n' >"$w/.whystack/config.toml"
expect "allow with a comment on the table" "$whystack" allow b.example "$w"
python3 -c 'import sys, tomllib; sys.exit(0 if tomllib.load(open(sys.argv[1], "rb"))["network"]["allow"] == ["a.example", "b.example"] else 1)' "$w/.whystack/config.toml" &&
	pass "the file stays valid TOML with both domains" || fail "the file stays valid TOML with both domains"

m="$work/private-mode"
new_repo "$m"
mkdir -p "$m/.claude"
echo '{}' >"$m/.claude/settings.local.json"
chmod 600 "$m/.claude/settings.local.json"
(umask 022 && "$whystack" mode engineering "$m" >/dev/null 2>&1)
[ "$(stat -c %a "$m/.claude/settings.local.json" 2>/dev/null || stat -f %Lp "$m/.claude/settings.local.json")" = 600 ] &&
	pass "mode keeps a 0600 file at 0600" || fail "mode keeps a 0600 file at 0600"

echo 'not json' >"$m/.claude/settings.local.json"
refuse "mode none with a broken settings file stops" "$whystack" mode none "$m"
"$whystack" mode "$m" >"$work/out" 2>&1
has "$work/out" "uses the mode engineering" && pass "the undo state stays" || fail "the undo state stays"

n="$work/nested-codex"
new_repo "$n"
mkdir -p "$n/packages/api/.codex"
printf 'model = "x"\n' >"$n/packages/api/.codex/config.toml"
git -C "$n" add packages/api/.codex/config.toml
git -C "$n" commit -qm nested
refuse "a tracked nested Codex file needs --yes" "$whystack" mode engineering "$n" </dev/null

g="$work/legacy-domains"
new_repo "$g"
mkdir -p "$g/.agents"
printf '[network]\nallow = ["legacy.example"]\n' >"$g/.agents/stack.toml"
expect "mode in a repo with an old stack.toml" "$whystack" mode engineering "$g"
! has "$g/.claude/settings.local.json" "legacy.example" && pass "mode skips the old domains" || fail "mode skips the old domains"

q="$work/quoted-mode"
new_repo "$q"
mkdir -p "$q/.whystack"
printf "'mode' = 'engineering'\n" >"$q/.whystack/config.toml"
expect "mode with a quoted mode key" "$whystack" mode design "$q"
python3 -c 'import sys, tomllib; sys.exit(0 if tomllib.load(open(sys.argv[1], "rb"))["mode"] == "design" else 1)' "$q/.whystack/config.toml" &&
	pass "the quoted key gets the new mode" || fail "the quoted key gets the new mode"

r="$work/codex-rules"
new_repo "$r"
mkdir -p "$r/.codex/rules"
echo 'prefix_rule(pattern = ["rm"], decision = "allow")' >"$r/.codex/rules/x.rules"
git -C "$r" add .codex/rules/x.rules
git -C "$r" commit -qm rules
refuse "tracked Codex rules need --yes" "$whystack" mode engineering "$r" </dev/null

k="$work/codex-private"
new_repo "$k"
mkdir -p "$k/.codex"
printf 'model = "x"\n' >"$k/.codex/config.toml"
chmod 600 "$k/.codex/config.toml"
(umask 022 && "$whystack" mode --yes engineering "$k" >/dev/null 2>&1)
[ "$(stat -c %a "$k/.codex/config.toml" 2>/dev/null || stat -f %Lp "$k/.codex/config.toml")" = 600 ] &&
	pass "mode keeps a 0600 Codex file at 0600" || fail "mode keeps a 0600 Codex file at 0600"

h2="$work/comment-only"
new_repo "$h2"
mkdir -p "$h2/.whystack"
printf '# my notes\n' >"$h2/.whystack/config.toml"
expect "mode none in a repo with a comment-only file" "$whystack" mode none "$h2"
has "$h2/.whystack/config.toml" "# my notes" && pass "mode none keeps the comments of the user" || fail "mode none keeps the comments of the user"

"$whystack" mode engineering "$r" </dev/null >"$work/out" 2>&1 || true
has "$work/out" "approve: .codex/rules/x.rules" && pass "whystack names each file to approve" || fail "whystack names each file to approve"

i="$work/ignored-codex"
new_repo "$i"
mkdir -p "$i/.codex"
echo '.codex/' >"$i/.gitignore"
printf 'model = "x"\n' >"$i/.codex/config.toml"
refuse "an ignored Codex file needs --yes" "$whystack" mode engineering "$i" </dev/null

y="$work/untracked-project"
new_repo "$y"
mkdir -p "$y/.whystack"
printf 'mode = "engineering"\n\n[claude]\nmodel = "z"\n' >"$y/.whystack/config.toml"
refuse "an untracked project file with keys needs --yes" "$whystack" mode engineering "$y" </dev/null

z="$work/trust-undo"
new_repo "$z"
expect "mode adds Codex trust" "$whystack" mode engineering "$z"
has "$HOME/.codex/config.toml" "$z" && pass "Codex trusts the repo after mode" || fail "Codex trusts the repo after mode"
expect "mode none" "$whystack" mode none "$z"
! has "$HOME/.codex/config.toml" "\"$z\"" && pass "mode none takes out the trust" || fail "mode none takes out the trust"

q="$work/codex-ro"
new_repo "$q"
expect "mode for the read-only test" "$whystack" mode engineering "$q"
chmod 555 "$HOME/.codex"
if [ ! -w "$HOME/.codex" ]; then
	refuse "mode none with a read-only ~/.codex stops" "$whystack" mode none "$q"
	refuse "a switch with a read-only ~/.codex stops" "$whystack" mode design "$q"
	has "$q/.whystack/config.toml" 'mode = "engineering"' && pass "a stopped undo keeps the pick" || fail "a stopped undo keeps the pick"
else
	printf 'skip the read-only ~/.codex case: this account can write a read-only folder\n'
fi
chmod 755 "$HOME/.codex"
expect "mode none after the fix" "$whystack" mode none "$q"

m="$work/mcp-fail"
new_repo "$m"
expect "mode for the MCP test" "$whystack" mode engineering "$m"
mst="$HOME/.whystack/projects/$(printf '%s' "$m" | tr '/' '-')-$(printf '%s' "$m" | cksum | cut -d ' ' -f 1)"
echo stuck >"$mst/claude-mcp"
jq -n --arg d "$m" '{projects: {($d): {mcpServers: {stuck: {command: "x"}}}}}' >"$HOME/.claude.json"
cp "$work/bin/claude" "$work/claude.ok"
printf '#!/bin/bash\ncase "$*" in *"mcp remove"*) exit 1 ;; *"list --json"*) echo "[]" ;; esac\nexit 0\n' >"$work/bin/claude"
refuse "mode none stops when Claude keeps a server" "$whystack" mode none "$m"
has "$mst/claude-mcp" stuck && pass "the state keeps the server to take out" || fail "the state keeps the server to take out"
has "$m/.whystack/config.toml" 'mode = "engineering"' && pass "a stopped mode none keeps the pick" || fail "a stopped mode none keeps the pick"
refuse "a switch stops when Claude keeps a server" "$whystack" mode design "$m"
has "$m/.whystack/config.toml" 'mode = "engineering"' && pass "a stopped switch keeps the pick" || fail "a stopped switch keeps the pick"
echo '{' >"$HOME/.claude.json"
refuse "mode none stops when ~/.claude.json is not valid" "$whystack" mode none "$m"
has "$mst/claude-mcp" stuck && pass "a bad ~/.claude.json keeps the state" || fail "a bad ~/.claude.json keeps the state"
rm -f "$HOME/.claude.json"
refuse "mode none stops when ~/.claude.json is missing" "$whystack" mode none "$m"
has "$mst/claude-mcp" stuck && pass "a missing ~/.claude.json keeps the state" || fail "a missing ~/.claude.json keeps the state"
jq -n --arg d "$m" '{projects: {($d): {mcpServers: {}}}}' >"$HOME/.claude.json"
cp "$work/claude.ok" "$work/bin/claude"
expect "mode none after Claude takes it out" "$whystack" mode none "$m"
rm -f "$HOME/.claude.json"

cat >"$work/bin/claude" <<'EOF2'
#!/bin/bash
printf '%s\n' "$*" >>"${CLAUDE_CONFIG_DIR:-$HOME}/claude.log"
f="${CLAUDE_CONFIG_DIR:-$HOME}/.claude.json"
[ -f "$f" ] || echo '{}' >"$f"
case "$*" in
	*"list --json"*) echo '[]' ;;
	"mcp add-json --scope local "*)
		if [ "$6" = - ]; then [ -f "$HOME/refuse-stdin" ] && exit 1; def="$(cat)"; else def="$6"; fi
		jq --arg d "$PWD" --arg s "$5" --argjson v "$def" '.projects[$d].mcpServers[$s] = $v' "$f" >"$f.t" && mv "$f.t" "$f" ;;
	"mcp remove --scope local "*)
		jq --arg d "$PWD" --arg s "$5" 'del(.projects[$d].mcpServers[$s])' "$f" >"$f.t" && mv "$f.t" "$f" ;;
esac
exit 0
EOF2
chmod +x "$work/bin/claude"
cp "$work/bin/claude" "$work/claude.stateful"
core_mcp="$work/core-mcp-now.json"
core_toml="$HOME/.whystack/stack/roles/core/core/core.toml"
shelf="$HOME/.whystack/stack/mcp-registry"
cp "$core_toml" "$work/core.toml"
echo '{"mcpServers": {}}' >"$work/core-mcp.json"
sync_core() {
	local name
	rm -rf "$shelf"
	cp "$work/core.toml" "$core_toml"
	mkdir -p "$shelf"
	if ! jq -e . "$core_mcp" >/dev/null 2>&1; then
		cp "$core_mcp" "$shelf/bad.json"
		printf 'mcp = ["bad"]\n' >>"$core_toml"
		return 0
	fi
	for name in $(jq -r '.mcpServers | keys[]' "$core_mcp"); do
		jq --arg n "$name" '{"$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json", mcpServers: {($n): .mcpServers[$n]}}' "$core_mcp" >"$shelf/$name.json"
	done
	printf 'mcp = %s\n' "$(jq -c '.mcpServers | keys' "$core_mcp")" >>"$core_toml"
}
k="$work/mcp-keep"
new_repo "$k"
kst="$HOME/.whystack/projects/$(printf '%s' "$k" | tr '/' '-')-$(printf '%s' "$k" | cksum | cut -d ' ' -f 1)"
echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/mcp"}}}' >"$core_mcp" && sync_core
expect "mode adds the core server" "$whystack" mode engineering "$k"
expect "the same mode again" "$whystack" mode engineering "$k"
has "$kst/claude-mcp" plain && pass "a kept server stays whystack's" || fail "a kept server stays whystack's"
[ "$(grep -c 'mcp add-json --scope local plain' "$HOME/claude.log")" = 1 ] && pass "a kept server is added once" || fail "a kept server is added once"
expect "mode none after a kept server" "$whystack" mode none "$k"
jq -e --arg d "$k" '.projects[$d].mcpServers.plain == null' "$HOME/.claude.json" >/dev/null &&
	pass "mode none takes out a kept server" || fail "mode none takes out a kept server"

touch "$HOME/refuse-stdin"
expect "mode with a plain URL and no stdin" "$whystack" mode engineering "$k"
jq -e --arg d "$k" '.projects[$d].mcpServers.plain != null' "$HOME/.claude.json" >/dev/null &&
	pass "a plain URL goes as an argument" || fail "a plain URL goes as an argument"
expect "mode none for the token test" "$whystack" mode none "$k"
echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/s/tok3n/mcp"}}}' >"$core_mcp" && sync_core
expect "mode with a token in the URL path and no stdin" "$whystack" mode engineering "$k"
! has "$HOME/claude.log" tok3n && pass "a token in the URL path never goes as an argument" || fail "a token in the URL path never goes as an argument"
expect "mode none after the token test" "$whystack" mode none "$k"
rm -f "$HOME/refuse-stdin" "$HOME/.claude.json"

echo '{' >"$core_mcp" && sync_core
refuse "mode stops on a bad core mcp.json" "$whystack" mode engineering "$k"
cp "$work/core-mcp.json" "$core_mcp" && sync_core
cp "$work/claude.ok" "$work/bin/claude"

o="$work/mcp-off"
new_repo "$o"
off_list() { jq -c --arg d "$o" '.projects[$d].disabledMcpServers' "$HOME/.claude.json"; }
jq -n --arg d "$o" '{projects: {($d): {disabledMcpServers: ["mine"]}}}' >"$HOME/.claude.json"
refuse "--mcp-off takes a JSON list" "$whystack" mode engineering "$o" --mcp-off pencil
expect "mode with --mcp-off" "$whystack" mode engineering "$o" --mcp-off '["pencil", "claude.ai Gmail", "mine"]'
has "$o/.whystack/config.toml" 'mcp_off = ["pencil", "claude.ai Gmail", "mine"]' && pass "the project file keeps mcp_off" || fail "the project file keeps mcp_off"
[ "$(off_list)" = '["mine","pencil","claude.ai Gmail"]' ] && pass "Claude leaves the servers off" || fail "Claude leaves the servers off: $(off_list)"
expect "a switch with mcp_off in the file" "$whystack" mode design "$o"
[ "$(off_list)" = '["mine","pencil","claude.ai Gmail"]' ] && pass "a switch keeps the servers off" || fail "a switch keeps the servers off: $(off_list)"
expect "--mcp-off with an empty list" "$whystack" mode design "$o" --mcp-off '[]'
! has "$o/.whystack/config.toml" mcp_off && pass "an empty list takes mcp_off out of the file" || fail "an empty list takes mcp_off out of the file"
[ "$(off_list)" = '["mine"]' ] && pass "an empty list turns the servers on again" || fail "an empty list turns the servers on again: $(off_list)"
printf 'mcp_off = [\n  "x",\n]' >>"$o/.whystack/config.toml"
expect "--mcp-off replaces a list over more lines" "$whystack" mode --yes design "$o" --mcp-off '["y"]'
has "$o/.whystack/config.toml" 'mcp_off = ["y"]' && ! has "$o/.whystack/config.toml" '"x"' &&
	pass "the new list replaces each line of the old one" || fail "the new list replaces each line of the old one: $(cat "$o/.whystack/config.toml")"
expect "--mcp-off clears the list" "$whystack" mode design "$o" --mcp-off '[]'
perl -pi -e 'chomp if eof' "$o/.whystack/config.toml"
expect "--mcp-off adds a list to a file with no final newline" "$whystack" mode --yes design "$o" --mcp-off '["y"]'
has "$o/.whystack/config.toml" 'mode = "design"' && has "$o/.whystack/config.toml" 'mcp_off = ["y"]' &&
	pass "the new list goes on its own line" || fail "the new list goes on its own line: $(cat "$o/.whystack/config.toml")"
expect "--mcp-off clears the list again" "$whystack" mode design "$o" --mcp-off '[]'
printf '\n[mcp_servers.pencil]\ncommand = "pencil-mcp"\n' >>"$HOME/.codex/config.toml"
[ ! -e "$HOME/.cursor" ] && pass "with no Cursor folder, whystack makes no Cursor file" || fail "with no Cursor folder, whystack makes no Cursor file"
mkdir -p "$HOME/.cursor"
cur="$HOME/.cursor/projects/$(printf '%s' "$o" | LC_ALL=C sed -e 's/[^a-zA-Z0-9]/-/g' -e 's/--*/-/g' -e 's/^-//' -e 's/-$//')/mcp-disabled.json"
expect "--mcp-off again" "$whystack" mode design "$o" --mcp-off '["pencil", "claude.ai Gmail"]'
[ "$(jq -c . "$cur")" = '["pencil","claude.ai Gmail"]' ] && pass "the Cursor CLI leaves the servers off" || fail "the Cursor CLI leaves the servers off"
jq -c '. + ["own"]' "$cur" >"$cur.t" && mv "$cur.t" "$cur"
has "$o/.codex/config.toml" '[mcp_servers.pencil]' && has "$o/.codex/config.toml" 'enabled = false' &&
	pass "Codex leaves a server of the user off" || fail "Codex leaves a server of the user off"
! has "$o/.codex/config.toml" 'Gmail' && pass "Codex gets no table for a server that it lacks" || fail "Codex gets no table for a server that it lacks"
cop="$o/.github/copilot/settings.local.json"
[ "$(jq -c .disabledMcpServers "$cop")" = '["pencil","claude.ai Gmail"]' ] && pass "Copilot CLI leaves the servers off" || fail "Copilot CLI leaves the servers off"
jq '.disabledMcpServers += ["own"] | .model = "x"' "$cop" >"$cop.t" && mv "$cop.t" "$cop"
expect "mode none with mcp_off" "$whystack" mode none "$o"
[ "$(jq -c . "$cop")" = '{"disabledMcpServers":["own"],"model":"x"}' ] && pass "mode none keeps the user's Copilot keys" || fail "mode none keeps the user's Copilot keys: $(cat "$cop")"
[ "$(jq -c . "$cur")" = '["own"]' ] && pass "mode none keeps the user's Cursor names" || fail "mode none keeps the user's Cursor names: $(cat "$cur")"
rm -rf "$o/.github" "$cur"
expect "a pick after mode none does not ask about the file that whystack wrote" "$whystack" mode design "$o" --mcp-off '["pencil"]'
expect "mode none for the Copilot cleanup" "$whystack" mode none "$o"
[ ! -e "$o/.github" ] && pass "mode none takes out a Copilot file that whystack made" || fail "mode none takes out a Copilot file that whystack made"
[ ! -e "$(dirname "$cur")" ] && pass "mode none takes out a Cursor list that whystack made" || fail "mode none takes out a Cursor list that whystack made"
rm -rf "$HOME/.cursor"
{ [ ! -f "$o/.codex/config.toml" ] || ! has "$o/.codex/config.toml" pencil; } && pass "mode none turns the Codex server on again" || fail "mode none turns the Codex server on again"
perl -0pi -e 's/\n\[mcp_servers\.pencil\]\ncommand = "pencil-mcp"\n//' "$HOME/.codex/config.toml"
[ "$(off_list)" = '["mine"]' ] && pass "mode none keeps only the user's names" || fail "mode none keeps only the user's names: $(off_list)"
rm -f "$HOME/.claude.json"

q="$work/codex-project-server"
new_repo "$q"
mkdir -p "$q/.codex"
printf '[mcp_servers.proj]\ncommand = "p"\n' >"$q/.codex/config.toml"
expect "--mcp-off with a server of the project Codex file" "$whystack" mode --yes engineering "$q" --mcp-off '["proj"]'
python3 -c 'import sys, tomllib; d = tomllib.load(open(sys.argv[1], "rb")); sys.exit(d["mcp_servers"]["proj"].get("enabled") is not False)' "$q/.codex/config.toml" &&
	pass "Codex leaves a server of the project off" || fail "Codex leaves a server of the project off: $(cat "$q/.codex/config.toml")"

l="$work/copilot-link"
new_repo "$l"
mkdir -p "$work/elsewhere"
ln -s "$work/elsewhere" "$l/.github"
refuse "a linked .github folder stops mode" "$whystack" mode engineering "$l" --mcp-off '["pencil"]'
[ -z "$(ls -A "$work/elsewhere")" ] && pass "mode writes nothing through the link" || fail "mode writes nothing through the link"

b="$work/bad-project"
new_repo "$b"
expect "mode for the bad project test" "$whystack" mode engineering "$b"
bst="$HOME/.whystack/projects/$(printf '%s' "$b" | tr '/' '-')-$(printf '%s' "$b" | cksum | cut -d ' ' -f 1)"
printf 'mode = "engineering"\n[broken\n' >"$b/.whystack/config.toml"
refuse "mode none with a bad project file stops" "$whystack" mode none "$b"
[ -f "$bst/name" ] && pass "a bad project file keeps the undo state" || fail "a bad project file keeps the undo state"
printf 'mode = "engineering"\n' >"$b/.whystack/config.toml"

mkdir "$HOME/.whystack/stack/.claude-plugin/marketplace.json.new"
refuse "deps stops on a failed write" "$whystack" deps
rmdir "$HOME/.whystack/stack/.claude-plugin/marketplace.json.new"
echo keep >"$work/outside"
ln -s "$work/outside" "$HOME/.whystack/stack/.claude-plugin/marketplace.json.new"
expect "deps with a link in the way" "$whystack" deps
has "$work/outside" keep && pass "deps leaves the link target alone" || fail "deps leaves the link target alone"
[ ! -L "$HOME/.whystack/stack/.claude-plugin/marketplace.json" ] && pass "the marketplace stays a file" || fail "the marketplace stays a file"
WHYSTACK_LOCKED= expect "a second deps gets the lock" "$whystack" deps
mkdir -p "$work/lockdir"
mv "$HOME/.whystack/stack/.whystack.lock" "$work/lockdir/"
mkdir "$HOME/.whystack/stack/.whystack.lock"
WHYSTACK_LOCKED= refuse "deps stops on a lock folder" "$whystack" deps
rmdir "$HOME/.whystack/stack/.whystack.lock"

v="$work/new-private"
new_repo "$v"
(umask 022 && "$whystack" mode engineering "$v" >/dev/null 2>&1)
[ "$(stat -c %a "$v/.claude/settings.local.json" 2>/dev/null || stat -f %Lp "$v/.claude/settings.local.json")" = 600 ] &&
	pass "a new settings file is 0600" || fail "a new settings file is 0600"

tree_sum() {
	(cd "$1" && find . -print | LC_ALL=C sort && find . -type f -exec shasum {} + | LC_ALL=C sort)
}
mode_files() {
	printf '%s\n' "$1/.whystack/config.toml" "$1/.claude/settings.local.json" "$1/.codex/config.toml" "$1/.git/info/exclude" \
		"$1/.github/copilot/settings.local.json" "$HOME/.codex/config.toml" "${CLAUDE_CONFIG_DIR:-$HOME}/.claude.json" "$HOME/.claude/settings.json" \
		"$HOME/.cursor/projects/$(printf '%s' "$1" | LC_ALL=C sed -e 's/[^a-zA-Z0-9]/-/g' -e 's/--*/-/g' -e 's/^-//' -e 's/-$//')/mcp-disabled.json"
}
dry_matches() {
	local name="$1" dir="$2" before after f i=0
	shift 2
	before="$(tree_sum "$HOME"; tree_sum "$dir")"
	if ! "$whystack" mode --dry-run "$@" >"$work/dry.json" 2>"$work/dry.err"; then
		fail "$name: the dry run passes"; sed 's/^/     /' "$work/dry.err"; return 0
	fi
	after="$(tree_sum "$HOME"; tree_sum "$dir")"
	[ "$before" = "$after" ] && pass "$name: the dry run writes nothing" ||
		{ fail "$name: the dry run writes nothing"; printf '%s\n' "$before" >"$work/dry-a"; printf '%s\n' "$after" >"$work/dry-b"; diff "$work/dry-a" "$work/dry-b" | sed 's/^/     /' | head -n 20 || true; }
	jq -c . "$work/dry.json" >/dev/null && pass "$name: the dry run prints JSON lines" || fail "$name: the dry run prints JSON lines"
	rm -rf "$work/kept" && mkdir -p "$work/kept"
	while IFS= read -r f; do i=$((i + 1)); [ ! -f "$f" ] || cp "$f" "$work/kept/$i"; done < <(mode_files "$dir")
	if ! "$whystack" mode "$@" >"$work/out" 2>&1; then fail "$name: the real run passes"; sed 's/^/     /' "$work/out"; return 0; fi
	i=0
	: >"$work/real.json"
	while IFS= read -r f; do
		i=$((i + 1))
		if [ -f "$f" ]; then
			[ -f "$work/kept/$i" ] && cmp -s "$f" "$work/kept/$i" && continue
			jq -Rsc --arg p "$f" '{path: $p, text: .}' <"$f" >>"$work/real.json"
		elif [ -f "$work/kept/$i" ]; then
			jq -nc --arg p "$f" '{path: $p, text: null}' >>"$work/real.json"
		fi
	done < <(mode_files "$dir")
	local norm='if (.path | endswith("/.claude.json")) and .text != null then .text = (.text | fromjson | {projects: {($d): .projects[$d]}} | tojson) else . end'
	jq -cS . "$work/dry.json" | LC_ALL=C sort >"$work/dry-a"
	jq -cS --arg d "$dir" "$norm" "$work/real.json" | LC_ALL=C sort >"$work/dry-b"
	[ -s "$work/real.json" ] && cmp -s "$work/dry-a" "$work/dry-b" &&
		pass "$name: the dry run shows what the real run writes" ||
		{ fail "$name: the dry run shows what the real run writes"; jq -r '.path, .text' "$work/dry-a" >"$work/dry-c"; jq -r '.path, .text' "$work/dry-b" >"$work/dry-d"; diff "$work/dry-c" "$work/dry-d" | sed 's/^/     /' | head -n 40 || true; }
}
cp "$work/claude.stateful" "$work/bin/claude"
mkdir -p "$HOME/.cursor"
echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/mcp"}}}' >"$core_mcp" && sync_core
has "$HOME/.codex/config.toml" '[mcp_servers.pencil]' || printf '\n[mcp_servers.pencil]\ncommand = "pencil-mcp"\n' >>"$HOME/.codex/config.toml"
jq -n '{own: 1, projects: {"/elsewhere": {mcpServers: {other: {command: "x"}}}}}' >"$HOME/.claude.json"
y="$work/dry-pick"
new_repo "$y"
expect "a mode before the dry runs" "$whystack" mode engineering "$y" --mcp-off '["pencil"]'
dry_matches "a plain switch" "$y" design "$y"
dry_matches "a switch with --mcp-off" "$y" engineering "$y" --mcp-off '["pencil", "claude.ai Gmail"]'
dry_matches "mode none" "$y" none "$y"
touch "$HOME/refuse-stdin"
jq '.mcpServers.secret = {command: "x", env: {K: "v"}}' "$core_mcp" >"$work/t" && cp "$work/t" "$core_mcp" && sync_core
dry_matches "Claude refuses stdin" "$y" design "$y"
jq -r 'select(.path | endswith("/.claude.json")) | .text' "$work/dry.json" | jq -e --arg d "$y" 'keys == ["projects"] and (.projects | keys) == [$d]' >/dev/null &&
	pass "the dry run shows only this project in .claude.json" || fail "the dry run shows only this project in .claude.json"
jq -r 'select(.path | endswith("/.claude.json")) | .text' "$work/dry.json" | jq -e '[.projects[].mcpServers // {} | keys[]] | index("plain") != null and index("secret") == null' >/dev/null &&
	pass "the dry run shows no server that Claude refuses" || fail "the dry run shows no server that Claude refuses"
has "$work/dry.err" "Claude did not read the MCP server secret on stdin" && pass "the dry run says that Claude refused" || fail "the dry run says that Claude refused"
rm -f "$HOME/refuse-stdin"
echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/mcp"}}}' >"$core_mcp" && sync_core
"$whystack" mode none "$y" >/dev/null 2>&1
if [ "${WHYSTACK_REAL_CLAUDE:-}" = 1 ]; then
	if [ -z "$real_claude" ]; then
		fail "the real claude CLI is on PATH"
	else
		cp "$work/bin/claude" "$work/claude.before-real"
		rm -f "$work/bin/claude" && ln -s "$real_claude" "$work/bin/claude"
		export CLAUDE_CONFIG_DIR="$HOME/claude-config"
		mkdir -p "$CLAUDE_CONFIG_DIR"
		jq '.mcpServers.secret = {command: "x", env: {K: "v"}}' "$core_mcp" >"$work/t" && cp "$work/t" "$core_mcp" && sync_core
		dry_matches "the real claude CLI" "$y" design "$y"
		if jq -r 'select(.path | endswith("/.claude.json")) | .text' "$work/dry.json" |
			jq -e '[.projects[].mcpServers // {} | keys[]] | index("secret") != null' >/dev/null; then
			pass "the real claude CLI reads a server with a secret on stdin"
		elif has "$work/dry.err" "Claude did not read the MCP server secret on stdin"; then
			pass "the real claude CLI refuses stdin in this shell, and whystack says so"
		else
			fail "the real claude CLI adds or refuses the server with a secret"
		fi
		"$whystack" mode none "$y" >/dev/null 2>&1
		echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/mcp"}}}' >"$core_mcp" && sync_core
		unset CLAUDE_CONFIG_DIR
		rm -f "$work/bin/claude" && cp "$work/claude.before-real" "$work/bin/claude"
	fi
fi
r="$work/dry-readonly"
new_repo "$r"
chmod a-w "$r"
refuse "a dry run stops at a read-only project folder" "$whystack" mode --dry-run design "$r"
has "$work/out" "dry-readonly is read-only, so whystack cannot write" && pass "the dry run says which folder is read-only" ||
	fail "the dry run says which folder is read-only"
chmod u+w "$r"
refuse "whystack use is gone" "$whystack" use --dry-run design "$y"
has "$work/out" "use is no command" && pass "an unknown command names itself" || fail "an unknown command names itself"
"$whystack" mode design "$y" >/dev/null 2>&1
mkdir -p "$y/.claude/settings.local.json.new"
refuse "a dry run stops where a folder is in the way of settings.local.json.new" "$whystack" mode --dry-run none "$y"
rmdir "$y/.claude/settings.local.json.new"
"$whystack" mode none "$y" >/dev/null 2>&1
y="$work/dry-tracked"
new_repo "$y"
mkdir -p "$y/.codex" "$y/.whystack"
printf 'model = "x"\n' >"$y/.codex/config.toml"
printf 'mode = "design"\n\n[claude]\nmodel = "y"\n' >"$y/.whystack/config.toml"
git -C "$y" add .codex/config.toml .whystack/config.toml
git -C "$y" commit -qm tracked
before="$(tree_sum "$HOME"; tree_sum "$y")"
refuse "a dry run with files to approve needs --yes" "$whystack" mode --dry-run engineering "$y"
[ "$before" = "$(tree_sum "$HOME"; tree_sum "$y")" ] && pass "a refused dry run writes nothing" || fail "a refused dry run writes nothing"
dry_matches "Override" "$y" --only-mode engineering "$y"
dry_matches "Merge" "$y" --yes engineering "$y"
"$whystack" mode none "$y" >/dev/null 2>&1
dry_matches "a first pick in a fresh repo" "$y" --yes design "$y"
expect "mode none after the dry runs" "$whystack" mode none "$y"
"$whystack" mode none "$work/dry-pick" >/dev/null 2>&1
rm -rf "$HOME/.cursor" "$HOME/.claude.json"
perl -0pi -e 's/\n\[mcp_servers\.pencil\]\ncommand = "pencil-mcp"\n//' "$HOME/.codex/config.toml"
cp "$work/core-mcp.json" "$core_mcp" && sync_core
cp "$work/claude.ok" "$work/bin/claude"

rm -f "$HOME/.whystack/state/plugins/"*marketing*
m="$work/needs-plugins"
new_repo "$m"
: >"$work/claude.log"
: >"$work/codex.log"
cp "$HOME/.claude/settings.json" "$work/kept-.claude"
cp "$HOME/.codex/config.toml" "$work/kept-.codex"
before="$(tree_sum "$HOME"; tree_sum "$m")"
"$whystack" mode --dry-run marketing "$m" >"$work/dry.json" 2>"$work/dry.err" && pass "a dry run with plugins to install passes" || { fail "a dry run with plugins to install passes"; cat "$work/dry.err"; }
[ "$before" = "$(tree_sum "$HOME"; tree_sum "$m")" ] && pass "a dry run with plugins to install writes nothing" || fail "a dry run with plugins to install writes nothing"
has "$work/dry.err" "would install the new or changed plugins of this mode" && pass "the dry run says which plugins it would install" || fail "the dry run says which plugins it would install"
! grep -qE "plugin (install|add) " "$work/claude.log" "$work/codex.log" && pass "the dry run installs no plugin" || fail "the dry run installs no plugin"
: >"$work/claude.log"
"$whystack" mode marketing "$m" >"$work/out" 2>&1
for f in "$HOME/.claude/settings.json" "$HOME/.codex/config.toml"; do
	shown="$(jq -r --arg p "$f" 'select(.path == $p) | .text' "$work/dry.json")"
	[ -n "$shown" ] || shown="$(cat "$work/kept-$(basename "$(dirname "$f")")")"
	[ "$shown" = "$(cat "$f")" ] &&
		pass "the dry run shows the plugin settings in $(basename "$(dirname "$f")")" || fail "the dry run shows the plugin settings in $(basename "$(dirname "$f")")"
done
has "$work/out" "installs the new or changed plugins of this mode" && pass "mode says it installs the missing plugins" || { fail "mode says it installs the missing plugins"; cat "$work/out"; }
has "$work/claude.log" "plugin install marketing@whystack --scope user" && pass "mode installs the marketing plugin in Claude" || fail "mode installs the marketing plugin in Claude"
! grep -qE "plugin install (engineering|design)@" "$work/claude.log" && pass "mode installs no plugin of another mode" || fail "mode installs no plugin of another mode"
jq -e '.enabledPlugins["marketing@whystack"] == false' "$HOME/.claude/settings.json" >/dev/null &&
	pass "the plugin stays off on the computer" || fail "the plugin stays off on the computer"
jq -e '.enabledPlugins["marketing@whystack"] == true' "$m/.claude/settings.local.json" >/dev/null &&
	pass "the project turns the plugin on" || fail "the project turns the plugin on"
! has "$work/out" "warning:" && pass "mode gives no link warning" || { fail "mode gives no link warning"; cat "$work/out"; }
: >"$work/claude.log"
"$whystack" mode marketing "$m" >"$work/out" 2>&1
! has "$work/claude.log" "plugin install" && pass "a second pick installs nothing" || fail "a second pick installs nothing"
rm -f "$HOME/.whystack/state/plugins/codex.whystack.marketing"
: >"$work/codex.log"
"$whystack" mode design "$m" >/dev/null 2>&1
"$whystack" mode marketing "$m" >"$work/out" 2>&1
has "$work/codex.log" "plugin add marketing@whystack" && pass "mode installs a plugin that only Codex lacks" || { fail "mode installs a plugin that only Codex lacks"; cat "$work/out"; }

w="$work/plain"
mkdir -p "$w/docs"
expect "mode in a folder with no git" "$whystack" mode engineering "$w"
has "$w/.whystack/config.toml" 'mode = "engineering"' && pass "the pick is in the plain folder" || fail "the pick is in the plain folder"
jq -e '.enabledPlugins["engineering@whystack"] == true' "$w/.claude/settings.local.json" >/dev/null &&
	pass "Claude gets the plugin in a plain folder" || fail "Claude gets the plugin in a plain folder"
has "$w/.codex/config.toml" '"engineering@whystack"' && pass "Codex gets the plugin in a plain folder" || fail "Codex gets the plugin in a plain folder"
"$whystack" mode "$w/docs" >"$work/out" 2>&1
has "$work/out" "uses the mode engineering" && pass "a sub-folder finds the top by .whystack" || fail "a sub-folder finds the top by .whystack"
expect "switch from a sub-folder" "$whystack" mode design "$w/docs"
[ ! -e "$w/docs/.whystack" ] && has "$w/.whystack/config.toml" 'mode = "design"' &&
	pass "the switch goes to the top" || fail "the switch goes to the top"
has "$work/out" "no git, so start Claude in" && has "$work/out" "claude --settings" && has "$work/out" "not its MCP servers" && pass "a plain folder says where to start a session" ||
	{ fail "a plain folder says where to start a session"; sed 's/^/     /' "$work/out"; }
statusline() { printf '{"workspace":{"current_dir":"%s","project_dir":"%s"}}' "$1" "$1" | bash "$repo/stack/agents/claude/statusline.sh"; }
case "$(statusline "$w")" in *"◆ design"*"not loaded"*) fail "the status line shows the mode at the top" ;; *"◆ design"*) pass "the status line shows the mode at the top" ;; *) fail "the status line shows the mode at the top" ;; esac
case "$(statusline "$w/docs")" in *"start in"*) fail "the status line warns in a sub-folder" ;; *"◆ design"*"✗ not loaded"*) pass "the status line warns in a sub-folder" ;; *) fail "the status line warns in a sub-folder" ;; esac
for m in 'claude-opus-5-5|Opus|Opus 5.5' 'us.anthropic.claude-sonnet-4-5-20250929-v1:0|Sonnet|Sonnet 4.5' 'claude-fable-5-2[1m]|Fable 5.2 (1M context)|Fable 5.2 (1M context)'; do
	IFS='|' read -r id shown want <<EOF
$m
EOF
	case "$(printf '{"model":{"id":"%s","display_name":"%s"}}' "$id" "$shown" | bash "$repo/stack/agents/claude/statusline.sh")" in
		*"✦ $want"*) pass "the status line shows $want" ;; *) fail "the status line shows $want" ;;
	esac
done
expect "allow in a plain folder" "$whystack" allow plain.example "$w"
jq -e '.sandbox.network.allowedDomains | index("plain.example")' "$w/.claude/settings.local.json" >/dev/null &&
	pass "the domain reaches Claude in a plain folder" || fail "the domain reaches Claude in a plain folder"
expect "mode none in a plain folder" "$whystack" mode none "$w"
jq -e '.enabledPlugins // {} | has("design@whystack") | not' "$w/.claude/settings.local.json" >/dev/null &&
	pass "none takes out the plugins in a plain folder" || fail "none takes out the plugins in a plain folder"
"$whystack" mode "$w" >"$work/out" 2>&1
has "$work/out" "uses no mode" && pass "the plain folder uses no mode" || fail "the plain folder uses no mode"

mkdir -p "$work/plain-parent/child"
expect "mode in a plain sub-folder" "$whystack" mode engineering "$work/plain-parent/child"
[ -f "$work/plain-parent/child/.whystack/config.toml" ] && [ ! -e "$work/plain-parent/.whystack" ] &&
	pass "the sub-folder is its own top" || fail "the sub-folder is its own top"

ws="$work/workspace"
mkdir -p "$ws/notes/deep/er" "$ws/group/inner/app/src"
printf '%s\n' "$ws" "$ws/group" >"$HOME/.whystack/state/workspaces"
expect "mode deep in a workspace project" "$whystack" mode engineering "$ws/notes/deep/er"
[ -f "$ws/notes/.whystack/config.toml" ] && [ ! -e "$ws/notes/deep/.whystack" ] && [ ! -e "$ws/.whystack" ] &&
	pass "the folder right inside the workspace is the top" || fail "the folder right inside the workspace is the top"
expect "mode in a nested workspace" "$whystack" mode engineering "$ws/group/inner/app/src"
[ -f "$ws/group/inner/.whystack/config.toml" ] && [ ! -e "$ws/group/.whystack" ] &&
	pass "the deepest workspace wins" || fail "the deepest workspace wins"
mkdir -p "$ws/acme/site/src" "$ws/acme/api/.whystack" "$ws/acme/docs/pages"
new_repo "$ws/acme/site"
printf 'mode = "engineering"\n' >"$ws/acme/api/.whystack/config.toml"
printf '# Docs\n' >"$ws/acme/docs/AGENTS.md"
expect "mode in a git sub-project" "$whystack" mode engineering "$ws/acme/site/src"
[ -f "$ws/acme/site/.whystack/config.toml" ] && [ ! -e "$ws/acme/.whystack" ] &&
	pass "a git sub-project is its own top" || fail "a git sub-project is its own top"
expect "mode in a folder with .whystack" "$whystack" mode design "$ws/acme/api"
has "$ws/acme/.whystack/config.toml" 'mode = "design"' && pass "a .whystack folder is part of its project" || fail "a .whystack folder is part of its project"
expect "mode in a folder with AGENTS.md" "$whystack" mode engineering "$ws/acme/docs/pages"
has "$ws/acme/.whystack/config.toml" 'mode = "engineering"' && [ ! -e "$ws/acme/docs/.whystack" ] &&
	pass "an AGENTS.md folder is part of its project" || fail "an AGENTS.md folder is part of its project"
git -C "$ws/acme/site" commit -q --allow-empty -m first
git -C "$ws/acme/site" worktree add -q "$ws/acme/site/.trees/one" 2>/dev/null
expect "mode in a worktree of a sub-project" "$whystack" mode design "$ws/acme/site/.trees/one"
has "$ws/acme/site/.trees/one/.whystack/config.toml" 'mode = "design"' && has "$ws/acme/site/.whystack/config.toml" 'mode = "engineering"' &&
	pass "a worktree gets its own mode" || fail "a worktree gets its own mode"
has "$work/out" "the mode goes only to this worktree of" && pass "mode in a worktree names the main checkout" || fail "mode in a worktree names the main checkout"
new_repo "$ws/acme/site/vendor/lib"
expect "mode in a git repo deep in a sub-project" "$whystack" mode engineering "$ws/acme/site/vendor/lib"
has "$ws/acme/site/.whystack/config.toml" 'mode = "engineering"' && [ ! -e "$ws/acme/site/vendor/lib/.whystack" ] &&
	pass "a git repo deep in a sub-project is no project" || fail "a git repo deep in a sub-project is no project"
mkdir -p "$ws/acme/notes/old"
new_repo "$ws/acme/notes/old/repo"
expect "mode in a git repo two levels down" "$whystack" mode engineering "$ws/acme/notes/old/repo"
[ ! -e "$ws/acme/notes/old/repo/.whystack" ] && [ ! -e "$ws/acme/notes/.whystack" ] &&
	pass "a git repo two levels down is no sub-project" || fail "a git repo two levels down is no sub-project"
new_repo "$ws/mono"
new_repo "$ws/mono/inner"
expect "mode in a git repo inside a git project" "$whystack" mode engineering "$ws/mono/inner"
[ -f "$ws/mono/.whystack/config.toml" ] && [ ! -e "$ws/mono/inner/.whystack" ] &&
	pass "a git project has no sub-projects" || fail "a git project has no sub-projects"
rm -f "$HOME/.whystack/state/workspaces"

new_repo "$work/lone"
git -C "$work/lone" commit -q --allow-empty -m first
git -C "$work/lone" worktree add -q "$work/lone-tree" 2>/dev/null
mkdir -p "$work/lone-tree/src"
expect "mode in a worktree outside a workspace" "$whystack" mode engineering "$work/lone-tree/src"
[ -f "$work/lone-tree/.whystack/config.toml" ] && [ ! -e "$work/lone/.whystack" ] && [ ! -e "$work/lone-tree/src/.whystack" ] &&
	pass "a worktree outside a workspace is its own top" || fail "a worktree outside a workspace is its own top"

mkdir -p "$work/lone/.claude"
printf '{"enabledPlugins": {"engineering@whystack": false}, "keep": 1}\n' >"$work/lone/.claude/settings.local.json"
expect "mode in the main checkout" "$whystack" mode engineering "$work/lone"
t="$work/lone/.claude/worktrees/feature"
git -C "$work/lone" worktree add -q "$t" 2>/dev/null
mkdir -p "$t/.claude" "$t/.whystack"
cp "$work/lone/.claude/settings.local.json" "$t/.claude/"
cp "$work/lone/.whystack/config.toml" "$t/.whystack/"
expect "mode in a deep Claude worktree" "$whystack" mode design "$t"
has "$t/.whystack/config.toml" 'mode = "design"' && has "$work/lone/.whystack/config.toml" 'mode = "engineering"' &&
	jq -e '.enabledPlugins["engineering@whystack"] == true' "$work/lone/.claude/settings.local.json" >/dev/null &&
	pass "mode in a worktree changes only the worktree" || fail "mode in a worktree changes only the worktree"
jq -e '.enabledPlugins["design@whystack"] == true and .enabledPlugins["engineering@whystack"] == false and .keep == 1' "$t/.claude/settings.local.json" >/dev/null &&
	pass "a worktree drops the copied mode of the main checkout" || { fail "a worktree drops the copied mode of the main checkout"; cat "$t/.claude/settings.local.json"; }
jq '.mine = 2' "$t/.claude/settings.local.json" >"$work/edit.json" && mv "$work/edit.json" "$t/.claude/settings.local.json"
expect "switch the mode of a worktree" "$whystack" mode engineering "$t"
jq -e '.mine == 2 and .enabledPlugins["engineering@whystack"] == true and (.enabledPlugins | has("design@whystack") | not)' "$t/.claude/settings.local.json" >/dev/null &&
	pass "a hand edit survives a worktree switch" || { fail "a hand edit survives a worktree switch"; cat "$t/.claude/settings.local.json"; }
cp "$t/.claude/settings.local.json" "$work/tree-before.json"
expect "switch the main checkout" "$whystack" mode design "$work/lone"
cmp -s "$t/.claude/settings.local.json" "$work/tree-before.json" && has "$t/.whystack/config.toml" 'mode = "engineering"' &&
	pass "a main switch leaves the worktree alone" || fail "a main switch leaves the worktree alone"
expect "mode none in a worktree" "$whystack" mode none "$t"
jq -e '.enabledPlugins["engineering@whystack"] == false and .keep == 1 and .mine == 2 and (.enabledPlugins | has("design@whystack") | not)' "$t/.claude/settings.local.json" >/dev/null &&
	! has "$t/.whystack/config.toml" 'mode =' 2>/dev/null &&
	pass "mode none in a worktree gives back the default of the main checkout" || { fail "mode none in a worktree gives back the default of the main checkout"; cat "$t/.claude/settings.local.json"; }
has "$work/lone/.whystack/config.toml" 'mode = "design"' && pass "mode none in a worktree leaves the main checkout alone" || fail "mode none in a worktree leaves the main checkout alone"

expect "main checkout to engineering before a copy" "$whystack" mode engineering "$work/lone"
c="$work/lone/.claude/worktrees/copied"
git -C "$work/lone" worktree add -q "$c" 2>/dev/null
mkdir -p "$c/.claude" "$c/.whystack"
jq '.hand = 3' "$work/lone/.claude/settings.local.json" >"$c/.claude/settings.local.json"
cp "$work/lone/.whystack/config.toml" "$c/.whystack/"
expect "main checkout switches after the copy" "$whystack" mode design "$work/lone"
expect "mode in a worktree that copied an older mode" "$whystack" mode marketing "$c"
jq -e '.enabledPlugins["engineering@whystack"] != true and .enabledPlugins["marketing@whystack"] == true and .hand == 3 and .keep == 1' "$c/.claude/settings.local.json" >/dev/null &&
	pass "a worktree drops the copied mode even after the main checkout switched" || { fail "a worktree drops the copied mode even after the main checkout switched"; cat "$c/.claude/settings.local.json"; }

g="$work/lone/.claude/worktrees/gone"
git -C "$work/lone" worktree add -q "$g" 2>/dev/null
g="$(cd "$g" && pwd -P)"
expect "mode in a worktree that goes away" "$whystack" mode engineering "$g"
gs="$HOME/.whystack/projects/$(printf '%s' "$g" | tr '/' '-')-$(printf '%s' "$g" | cksum | cut -d ' ' -f 1)"
[ -f "$gs/worktree" ] && pass "whystack records a worktree" || fail "whystack records a worktree"
printf 'one\n' >>"$gs/claude-mcp"
printf '{"projects": {"%s": {"mcpServers": {"one": {}}}, "%s": {"keep": true}}}\n' "$g" "$work/lone" >"$HOME/.claude.json"
has "$HOME/.codex/config.toml" "$g" && pass "Codex trusts the worktree" || fail "Codex trusts the worktree"
git -C "$work/lone" worktree remove --force "$g"
expect "status after a worktree is gone" "$whystack" status
[ ! -e "$gs" ] && ! has "$HOME/.codex/config.toml" "$g" &&
	jq -e --arg g "$g" --arg m "$work/lone" '(.projects | has($g) | not) and .projects[$m].keep == true' "$HOME/.claude.json" >/dev/null &&
	pass "a gone worktree loses its record and agent entries" || fail "a gone worktree loses its record and agent entries"

g="$work/lone/.claude/worktrees/mine"
git -C "$work/lone" worktree add -q "$g" 2>/dev/null
g="$(cd "$g" && pwd -P)"
expect "mode in a worktree with a hand-added server" "$whystack" mode engineering "$g"
gs="$HOME/.whystack/projects/$(printf '%s' "$g" | tr '/' '-')-$(printf '%s' "$g" | cksum | cut -d ' ' -f 1)"
printf 'one\n' >>"$gs/claude-mcp"
printf '["off"]' >"$gs/claude-off"
printf '{"projects": {"%s": {"mcpServers": {"one": {}, "mine": {}}, "disabledMcpServers": ["off", "own"]}}}\n' "$g" >"$HOME/.claude.json"
git -C "$work/lone" worktree remove --force "$g"
expect "status after a worktree with a hand-added server is gone" "$whystack" status
[ ! -e "$gs" ] && jq -e --arg g "$g" '.projects[$g] == {"mcpServers": {"mine": {}}, "disabledMcpServers": ["own"]}' "$HOME/.claude.json" >/dev/null &&
	pass "a gone worktree keeps the servers that you added" || { fail "a gone worktree keeps the servers that you added"; cat "$HOME/.claude.json"; }

mkdir -p "$work/lone-hold"
g="$work/lone-hold/tree"
git -C "$work/lone" worktree add -q "$g" 2>/dev/null
expect "mode in a worktree behind a folder" "$whystack" mode engineering "$g"
gs="$HOME/.whystack/projects/$(printf '%s' "$g" | tr '/' '-')-$(printf '%s' "$g" | cksum | cut -d ' ' -f 1)"
chmod 000 "$work/lone-hold"
"$whystack" status >"$work/out" 2>&1 || true
chmod 755 "$work/lone-hold"
[ -f "$gs/worktree" ] && pass "a worktree behind a folder that whystack cannot read keeps its record" || fail "a worktree behind a folder that whystack cannot read keeps its record"
rm -rf "$g"
expect "status after a worktree folder is deleted" "$whystack" status
[ ! -e "$gs" ] && pass "a deleted worktree folder that git calls prunable loses its record" || fail "a deleted worktree folder that git calls prunable loses its record"

g="$work/lone/.claude/worktrees/bad-toml"
git -C "$work/lone" worktree add -q "$g" 2>/dev/null
g="$(cd "$g" && pwd -P)"
expect "mode in a worktree before a TOML error" "$whystack" mode engineering "$g"
gs="$HOME/.whystack/projects/$(printf '%s' "$g" | tr '/' '-')-$(printf '%s' "$g" | cksum | cut -d ' ' -f 1)"
[ -f "$gs/codex-trust" ] && pass "whystack records the Codex trust of the worktree" || fail "whystack records the Codex trust of the worktree"
cp "$HOME/.codex/config.toml" "$work/codex-good.toml"
printf 'broken = [\n' >>"$HOME/.codex/config.toml"
git -C "$work/lone" worktree remove --force "$g"
"$whystack" status >"$work/out" 2>&1 || true
[ -f "$gs/codex-trust" ] && has "$work/out" "is not valid TOML" &&
	pass "a TOML error keeps the record of a gone worktree" || { fail "a TOML error keeps the record of a gone worktree"; cat "$work/out"; }
cp "$work/codex-good.toml" "$HOME/.codex/config.toml"
expect "status after the TOML is fixed" "$whystack" status
[ ! -e "$gs" ] && ! has "$HOME/.codex/config.toml" "$g" &&
	pass "the fixed TOML lets the gone worktree lose its record and trust" || fail "the fixed TOML lets the gone worktree lose its record and trust"
"$whystack" mode "$work/lone" >"$work/out" 2>&1
has "$work/out" "uses the mode design" && pass "the main checkout keeps its record" || fail "the main checkout keeps its record"

r="$work/reuse"
new_repo "$r"
mkdir -p "$r/.codex"
printf 'model = "shared"\n' >"$r/.codex/config.toml"
git -C "$r" add .codex/config.toml
git -C "$r" commit -q -m codex
git -C "$r" worktree add -q "$r/.claude/worktrees/again" 2>/dev/null
rt="$(cd "$r/.claude/worktrees/again" && pwd -P)"
expect "--yes trusts a worktree with a Codex file" "$whystack" mode --yes engineering "$rt"
rs="$HOME/.whystack/projects/$(printf '%s' "$rt" | tr '/' '-')-$(printf '%s' "$rt" | cksum | cut -d ' ' -f 1)"
[ -f "$rs/id" ] && has "$HOME/.codex/config.toml" "$rt" && pass "whystack records the id of a trusted worktree" || fail "whystack records the id of a trusted worktree"
git -C "$r" worktree remove --force "$rt"
git -C "$r" worktree add -q "$rt" 2>/dev/null
refuse "a new worktree at the same path needs approval again" "$whystack" mode engineering "$rt" </dev/null
has "$work/out" "approve: .codex/config.toml" && ! has "$HOME/.codex/config.toml" "$rt" && [ ! -f "$rs/name" ] &&
	pass "a new worktree at the same path loses the old record and trust" || { fail "a new worktree at the same path loses the old record and trust"; cat "$work/out"; }

mkdir -p "$work/sub"
new_repo "$work/sub/lib"
git -C "$work/sub/lib" commit -q --allow-empty -m first
new_repo "$work/sub/top"
git -C "$work/sub/top" -c protocol.file.allow=always submodule add -q ../lib lib 2>/dev/null
git -C "$work/sub/top/lib" worktree add -q "$work/sub/lib-tree" 2>/dev/null
expect "mode in a worktree of a submodule" "$whystack" mode engineering "$work/sub/lib-tree"
has "$work/out" "the mode goes only to this worktree of" && [ -f "$work/sub/lib-tree/.whystack/config.toml" ] &&
	pass "a worktree of a submodule names its main checkout" || { fail "a worktree of a submodule names its main checkout"; cat "$work/out"; }
mkdir -p "$work/sep/main"
git -C "$work/sep/main" init -q --separate-git-dir ../store
git -C "$work/sep/main" -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m first
git -C "$work/sep/main" worktree add -q "$work/sep/tree" 2>/dev/null
git -C "$work/sep/main" config core.worktree "$work/sep/main"
expect "mode in a worktree of a separate git dir" "$whystack" mode engineering "$work/sep/tree"
has "$work/out" "the mode goes only to this worktree of" && [ -f "$work/sep/tree/.whystack/config.toml" ] && [ ! -e "$work/sep/main/.whystack" ] &&
	pass "a worktree of a separate git dir names its main checkout" || { fail "a worktree of a separate git dir names its main checkout"; cat "$work/out"; }

o2="$work/old-bare"
new_repo "$o2"
o2s="$HOME/.whystack/projects/$(printf '%s' "$o2" | tr '/' '-')-$(printf '%s' "$o2" | cksum | cut -d ' ' -f 1)"
mkdir -p "$o2s"
echo engineering >"$o2s/name"
echo yes >"$o2s/codex-file"
printf 'model = "bare"\n' >"$o2s/codex-before.toml"
printf '["mine"]' >"$o2s/claude-keys"
printf '{"mine": "before"}' >"$o2s/claude-before"
printf '%s\n' "$o2" >"$o2s/dir"
expect "mode --yes in an old project with no agent folders" "$whystack" mode --yes engineering "$o2"
has "$o2/.codex/config.toml" "bare" &&
	pass "unuse puts back the Codex file of an old state when .codex is gone" || { fail "unuse puts back the Codex file of an old state when .codex is gone"; cat "$work/out"; }
jq -e '.mine == "before"' "$o2/.claude/settings.local.json" >/dev/null &&
	pass "unuse puts back the Claude keys of an old state when the settings file is gone" || fail "unuse puts back the Claude keys of an old state when the settings file is gone"

ad="$work/added-project"
mkdir -p "$ad/notes/today" "$ad/repo/src" "$ad/plain/deep"
new_repo "$ad/repo"
printf '%s\n' "$ad" >"$HOME/.whystack/state/projects"
expect "mode deep in an added project" "$whystack" mode engineering "$ad/notes/today"
[ -f "$ad/.whystack/config.toml" ] && [ ! -e "$ad/notes/.whystack" ] &&
	pass "an added project is the top" || fail "an added project is the top"
expect "mode in a git repo in an added project" "$whystack" mode engineering "$ad/repo/src"
[ -f "$ad/repo/.whystack/config.toml" ] && pass "a git repo in an added project is a sub-project" || fail "a git repo in an added project is a sub-project"
rm -f "$HOME/.whystack/state/projects"

k="$work/plain-keys"
mkdir -p "$k/.whystack"
printf 'mode = "engineering"\n\n[claude]\nmodel = "x"\n' >"$k/.whystack/config.toml"
refuse "a plain folder file with keys needs --yes" "$whystack" mode engineering "$k" </dev/null
has "$work/out" "approve: .whystack/config.toml" && pass "mode names the plain file" || fail "mode names the plain file"
[ ! -e "$k/.claude" ] && pass "a refused plain switch changes nothing" || fail "a refused plain switch changes nothing"
expect "--yes applies the plain file" "$whystack" mode --yes engineering "$k" </dev/null
jq -e '.model == "x"' "$k/.claude/settings.local.json" >/dev/null && pass "the plain file key wins" || fail "the plain file key wins"

x="$work/plain-codex"
mkdir -p "$x/.codex" "$x/tools/.codex/rules"
printf 'model = "x"\n' >"$x/.codex/config.toml"
printf 'x\n' >"$x/tools/.codex/rules/default.rules"
refuse "a plain Codex file needs --yes" "$whystack" mode engineering "$x" </dev/null
has "$work/out" "approve: .codex/config.toml" && has "$work/out" "approve: tools/.codex/rules/default.rules" &&
	pass "mode names each plain Codex file" || fail "mode names each plain Codex file"
expect "--yes trusts the plain folder" "$whystack" mode --yes engineering "$x" </dev/null
has "$HOME/.codex/config.toml" "$x" && pass "Codex trusts the plain folder" || fail "Codex trusts the plain folder"

refuse "mode in the home folder stops" "$whystack" mode engineering "$HOME"
has "$work/out" "holds the home folder" && pass "mode names the home folder" || fail "mode names the home folder"
[ ! -e "$HOME/.claude/settings.local.json" ] && pass "the home folder stays as it was" || fail "the home folder stays as it was"
refuse "allow in the home folder stops" "$whystack" allow home.example "$HOME"

fresh empty
expect "init --empty makes the bare stack" "$whystack" init --empty
[ -d "$HOME/.whystack/stack/roles/core" ] && pass "the empty stack has roles/core" || fail "the empty stack has roles/core"
has "$HOME/.whystack/stack/.claude-plugin/marketplace.json" '"whystack-home"' && pass "the empty marketplace is whystack-home" || fail "the empty marketplace is whystack-home"
refuse "init again into a full stack stops" "$whystack" init --empty
fresh linked
expect "init --from a folder links the stack" "$whystack" init --from "$repo/stack"
[ -L "$HOME/.whystack/stack" ] && pass "the stack is a link to the folder" || fail "the stack is a link to the folder"
fresh oldlayout
mkdir -p "$HOME/.whystack/roles/core"
refuse "init stops on a home in the old layout" "$whystack" init --default
has "$work/out" "old layout" && pass "init names the old layout" || fail "init names the old layout"
refuse "a command stops on a home in the old layout" "$whystack" check
has "$work/out" "old layout" && pass "check names the old layout" || fail "check names the old layout"

[ "$fails" -eq 0 ] || { printf '%s checks failed\n' "$fails"; exit 1; }
echo "all checks pass"
