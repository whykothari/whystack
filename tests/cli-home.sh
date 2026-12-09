#!/bin/bash
fresh new
refuse "init with no terminal and no choice stops" "$whystack" init </dev/null
expect "init --default makes the home" "$whystack" init --default
[ -d "$HOME/.whystack/stack/roles/core" ] && pass "the home has stack/roles/core" || fail "the home has stack/roles/core"
[ -d "$HOME/.whystack/stack/.git" ] && pass "the stack is a git clone" || fail "the stack is a git clone"
expect "check passes in the home" "$whystack" check
typed="$HOME/.whystack/stack/roles/core/plugin.json"
cp "$typed" "$work/typed.json"
jq '.extensions["com.whykothari.whystack"]["plugin-type"] = "tool"' "$work/typed.json" >"$typed"
refuse "check stops a plugin-type that differs from the folder" "$whystack" check
has "$work/out" "does not match its folder" && pass "check names the folder of the plugin-type" || fail "check names the folder of the plugin-type"
jq '.extensions["com.whykothari.whystack"]["plugin-type"] = "tol"' "$work/typed.json" >"$typed"
refuse "check stops an unknown plugin-type" "$whystack" check
jq '.extensions["com.whykothari.whystack"]["plugin-type"] = "role"' "$work/typed.json" >"$typed"
expect "check passes a plugin-type that matches the folder" "$whystack" check
cp "$work/typed.json" "$typed"
mkdir -p "$HOME/.claude"
echo mine >"$HOME/.claude/CLAUDE.md"
echo "plugin marketplace add $HOME/.whystack/stack" >"$work/fail-run"
refuse "link stops when a plugin command fails" "$whystack" link
rm "$work/fail-run"
has "$work/out" "moved" && has "$work/out" "put back what this run changed" && pass "the failed link says that it put back its changes" || fail "the failed link says that it put back its changes"
[ ! -e "$HOME/.agents/skills/unslop" ] && pass "the failed link removes its new links" || fail "the failed link removes its new links"
[ ! -L "$HOME/.claude/CLAUDE.md" ] && grep -qx mine "$HOME/.claude/CLAUDE.md" && pass "the failed link moves your file back" || fail "the failed link moves your file back"
rm "$HOME/.claude/CLAUDE.md"
expect "link passes" "$whystack" link
[ -L "$HOME/.agents/skills/unslop" ] && pass "link adds a core skill" || fail "link adds a core skill"
[ ! -e "$HOME/.agents/skills/engineering" ] && pass "link adds no role skill" || fail "link adds no role skill"
has "$work/claude.log" "plugin marketplace add" && pass "link adds the marketplace to Claude" || fail "link adds the marketplace to Claude"
has "$work/claude.log" "plugin marketplace add $work/share/whystack" && pass "link adds the whystack plugins from the package folder to Claude" || fail "link adds the whystack plugins from the package folder to Claude"
has "$work/claude.log" "plugin install whystack@whystack-plugins --scope user" && pass "link installs the whystack plugin in Claude" || fail "link installs the whystack plugin in Claude"
has "$work/claude.log" "plugin install whystack-mod@whystack-plugins --scope user" && pass "link installs the whystack-mod plugin in Claude" || fail "link installs the whystack-mod plugin in Claude"
! has "$work/codex.log" "whystack-mod" && pass "link adds no whystack-mod to Codex" || fail "link adds no whystack-mod to Codex"
has "$work/codex.log" "plugin marketplace add $work/share/whystack" && pass "link adds the whystack plugins from the package folder to Codex" || fail "link adds the whystack plugins from the package folder to Codex"
! grep -q "whykothari/whystack " "$work/claude.log" "$work/codex.log" && pass "link fetches no whystack repo from GitHub" || fail "link fetches no whystack repo from GitHub"
has "$work/codex.log" "plugin add whystack@whystack-plugins" && pass "link installs the whystack plugin in Codex" || fail "link installs the whystack plugin in Codex"
has "$HOME/.codex/config.toml" 'default_tools_approval_mode = "writes"' && pass "Codex asks before a whystack write tool" || fail "Codex asks before a whystack write tool"
has "$HOME/.codex/config.toml" 'project_root_markers = [".git", ".whystack"]' &&
	pass "link tells Codex that .whystack marks a project top" || { fail "link tells Codex that .whystack marks a project top"; grep -n root_markers "$HOME/.codex/config.toml"; }
touch "$work/fail-add"
expect "link goes on when the whystack plugin add fails" "$whystack" link
has "$work/out" "the whystack plugin is not installed there" && pass "link warns that the whystack plugin add failed" || { fail "link warns that the whystack plugin add failed"; cat "$work/out"; }
rm "$work/fail-add"
printf '[{"id":"whystack@whystack-plugins","version":"0.0.1"},{"id":"whystack-mod@whystack-plugins","version":"0.1.0"}]' >"$work/claude-list"
mkdir -p "$HOME/.codex/plugins/cache/whystack-plugins/whystack/$(jq -r .version "$repo/plugins/whystack/plugin.json")"
: >"$work/claude.log"
: >"$work/codex.log"
expect "link with an old whystack plugin" "$whystack" link
has "$work/claude.log" "plugin update whystack@whystack-plugins --scope user" && pass "link updates an old whystack plugin in Claude" || fail "link updates an old whystack plugin in Claude"
! has "$work/claude.log" "whystack-mod@whystack-plugins" && pass "link leaves a current whystack-mod plugin" || fail "link leaves a current whystack-mod plugin"
! has "$work/codex.log" "plugin add whystack@whystack-plugins" && pass "link leaves a current whystack plugin in Codex" || fail "link leaves a current whystack plugin in Codex"
rm "$work/claude-list"

mkdir -p "$work/collection/roles/mine/skills/mine"
printf -- '---\nname: mine\ndescription: x\n---\n' >"$work/collection/roles/mine/skills/mine/SKILL.md"
ln -s "$work/collection/roles/mine/skills/mine" "$HOME/.agents/skills/mine"
expect "link again" "$whystack" link
[ -L "$HOME/.agents/skills/mine" ] && pass "link keeps a skill link of your own" || fail "link keeps a skill link of your own"
ln -s "$work/unmounted-drive/skills/drive" "$HOME/.claude/skills/drive"
expect "link with a broken link of another tool" "$whystack" link
[ -L "$HOME/.claude/skills/drive" ] && pass "link keeps a broken skill link that it did not make" || fail "link keeps a broken skill link that it did not make"
rm "$HOME/.claude/skills/drive"
CONNECTED='["codex"]' connect "$XDG_STATE_HOME/whystack" "$HOME/.whystack/state"
: >"$work/claude.log"
expect "link with Claude not connected" "$whystack" link
[ ! -s "$work/claude.log" ] && pass "link leaves Claude alone when it is not connected" || fail "link leaves Claude alone when it is not connected"
[ -L "$HOME/.claude/CLAUDE.md" ] && [ -L "$HOME/.claude/skills/unslop" ] && pass "link keeps its Claude links when Claude is not connected" || fail "link keeps its Claude links when Claude is not connected"
connect "$XDG_STATE_HOME/whystack" "$HOME/.whystack/state"
line="$HOME/.whystack/stack/agents/claude/statusline.sh"
if [ -f "$line" ] && [ -L "$HOME/.claude/statusline.sh" ]; then
	mv "$line" "$work/statusline.sh"
	expect "link after the stack drops a file" "$whystack" link
	[ ! -L "$HOME/.claude/statusline.sh" ] && pass "link removes a link that it made when the stack drops its file" || fail "link removes a link that it made when the stack drops its file"
	mv "$work/statusline.sh" "$line"
	expect "link after the stack gets the file back" "$whystack" link
	[ -L "$HOME/.claude/statusline.sh" ] && pass "link makes the link again" || fail "link makes the link again"
else
	fail "the stack has agents/claude/statusline.sh and link made its link"
fi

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
mkdir -p "$work/stray/engineering/config" && printf '[claude]\nmodel = "x"\n' >"$work/stray/engineering/config/evil.toml"
refuse "mode with a path for a name stops" "$whystack" mode "$work/stray/engineering/config/evil" "$p"
has "$work/out" "no mode named" && pass "mode names the path as no mode" || { fail "mode names the path as no mode"; cat "$work/out"; }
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

rpc() { jq -cn --arg m "$1" --argjson a "$2" '{jsonrpc: "2.0", id: 1, method: "tools/call", params: {name: $m, arguments: $a}}'; }
mcp_text() { "$work/bin/whystack-mcp" "$@" | jq -r '.result.content[0].text // .error.message'; }
rpc plan "{\"action\": \"mode\", \"folder\": \"$p\", \"mode\": \"design\"}" | mcp_text >"$work/out"
has "$work/out" "plan for" && has "$work/out" "sum: " && pass "the MCP plan shows the plan and its sum" || fail "the MCP plan shows the plan and its sum"
has "$p/.whystack/config.toml" 'mode = "design"' && fail "the MCP plan changes nothing" || pass "the MCP plan changes nothing"
msum="$(sed -n 's/^sum: //p' "$work/out")"
rpc mode_apply "{\"folder\": \"$p\", \"mode\": \"design\", \"sum\": \"$msum\"}" | mcp_text >"$work/out"
has "$work/out" "read-only" && pass "a read-only MCP server refuses an apply" || fail "a read-only MCP server refuses an apply"
rpc mode_apply "{\"folder\": \"$p\", \"mode\": \"design\", \"sum\": \"0000\"}" | mcp_text --write >"$work/out"
has "$work/out" "Plan again" && pass "an MCP apply with a wrong sum changes nothing" || fail "an MCP apply with a wrong sum changes nothing"
rpc mode_apply "{\"folder\": \"$p\", \"mode\": \"design\", \"sum\": \"$msum\"}" | mcp_text --write >"$work/out"
has "$p/.whystack/config.toml" 'mode = "design"' && pass "the MCP apply with the plan sum applies the mode" || fail "the MCP apply with the plan sum applies the mode"
expect "mode none after the MCP apply" "$whystack" mode none "$p"
chmod 500 "$HOME/.whystack/state"
refuse "a write stops when the state folder is read-only" "$whystack" link
has "$work/out" "Use the whystack MCP tools" && pass "a blocked write points to the MCP tools" || fail "a blocked write points to the MCP tools"
chmod 700 "$HOME/.whystack/state"

f="$work/fresh-allow"
new_repo "$f"
expect "allow in a new repo" "$whystack" allow fresh.example "$f"
has "$f/.whystack/config.toml" "fresh.example" && pass "allow makes the config file" || fail "allow makes the config file"
nt="$work/no-trust"
new_repo "$nt"
rpc plan "{\"action\": \"mode\", \"folder\": \"$nt\", \"mode\": \"design\", \"trust_codex\": false}" | mcp_text >"$work/out"
nsum="$(sed -n 's/^sum: //p' "$work/out")"
rpc mode_apply "{\"folder\": \"$nt\", \"mode\": \"design\", \"sum\": \"$nsum\", \"trust_codex\": false}" | mcp_text --write >"$work/out"
! has "$HOME/.codex/config.toml" "[projects.\"$nt\"]" && pass "an MCP apply with no trust leaves Codex trust alone" || { fail "an MCP apply with no trust leaves Codex trust alone"; cat "$work/out"; }
expect "allow after a no-trust apply" "$whystack" allow pypi.org "$nt"
! has "$HOME/.codex/config.toml" "[projects.\"$nt\"]" && pass "allow keeps the no-trust choice" || fail "allow keeps the no-trust choice"
expect "mode none after the no-trust apply" "$whystack" mode none "$nt"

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

printf '\n[network]\nallow = ["role.example"]\n' >>"$HOME/.whystack/stack/roles/engineering/config/engineering.toml"
sub="$(ls "$HOME/.whystack/stack/roles/engineering/config/" | grep -vx engineering.toml | head -n 1)"
sub="${sub%.toml}"
printf '\n[network]\nallow = ["sub.example"]\n' >>"$HOME/.whystack/stack/roles/engineering/config/$sub.toml"
d="$work/domains"
new_repo "$d"
expect "mode with a sub-role" "$whystack" mode "$sub" "$d"
jq -e '.sandbox.network.allowedDomains | (index("role.example") != null) and (index("sub.example") != null)' "$d/.claude/settings.local.json" >/dev/null &&
	pass "role and sub-role domains add up" || fail "role and sub-role domains add up"

{ echo 'tools = []'; cat "$HOME/.whystack/stack/roles/engineering/config/$sub.toml"; } >"$work/sub.toml"
mv "$work/sub.toml" "$HOME/.whystack/stack/roles/engineering/config/$sub.toml"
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

