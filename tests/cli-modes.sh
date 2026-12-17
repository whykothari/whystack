#!/bin/bash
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
has "$work/dry.err" "would install the plugins of this mode" && pass "the dry run says which plugins it would install" || fail "the dry run says which plugins it would install"
! grep -qE "plugin (install|add) " "$work/claude.log" "$work/codex.log" && pass "the dry run installs no plugin" || fail "the dry run installs no plugin"
: >"$work/claude.log"
"$whystack" mode marketing "$m" >"$work/out" 2>&1
for f in "$HOME/.claude/settings.json" "$HOME/.codex/config.toml"; do
	shown="$(jq -r --arg p "$f" 'select(.path == $p) | .text' "$work/dry.json")"
	[ -n "$shown" ] || shown="$(cat "$work/kept-$(basename "$(dirname "$f")")")"
	[ "$shown" = "$(cat "$f")" ] &&
		pass "the dry run shows the plugin settings in $(basename "$(dirname "$f")")" || fail "the dry run shows the plugin settings in $(basename "$(dirname "$f")")"
done
has "$work/out" "installs the plugins of this mode" && pass "mode says it installs the missing plugins" || { fail "mode says it installs the missing plugins"; cat "$work/out"; }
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

e="$work/edited"
mkdir -p "$e"
"$whystack" mode engineering "$e" >/dev/null 2>&1
jq '.enabledPlugins["engineering@whystack"] = false' "$e/.claude/settings.local.json" >"$work/edited.json" && mv "$work/edited.json" "$e/.claude/settings.local.json"
expect "mode none after a user edit" "$whystack" mode none "$e"
jq -e '.enabledPlugins["engineering@whystack"] == false' "$e/.claude/settings.local.json" >/dev/null &&
	pass "mode none keeps a key that the user changed" || fail "mode none keeps a key that the user changed"
has "$work/out" "keeps enabledPlugins.engineering@whystack in" && pass "mode none says which changed key it keeps" || { fail "mode none says which changed key it keeps"; cat "$work/out"; }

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
[ -n "$(row "$g" worktree)" ] && pass "whystack records a worktree" || fail "whystack records a worktree"
row_set "$g" agents.claude.mcp "$(row "$g" agents.claude.mcp | jq -sc '(.[0] // []) + ["one"]')"
printf '{"projects": {"%s": {"mcpServers": {"one": {}}}, "%s": {"keep": true}}}\n' "$g" "$work/lone" >"$HOME/.claude.json"
has "$HOME/.codex/config.toml" "$g" && pass "Codex trusts the worktree" || fail "Codex trusts the worktree"
git -C "$work/lone" worktree remove --force "$g"
expect "status after a worktree is gone" "$whystack" status
! has_row "$g" && ! has "$HOME/.codex/config.toml" "$g" &&
	jq -e --arg g "$g" --arg m "$work/lone" '(.projects | has($g) | not) and .projects[$m].keep == true' "$HOME/.claude.json" >/dev/null &&
	pass "a gone worktree loses its record and agent entries" || fail "a gone worktree loses its record and agent entries"

g="$work/lone/.claude/worktrees/mine"
git -C "$work/lone" worktree add -q "$g" 2>/dev/null
g="$(cd "$g" && pwd -P)"
expect "mode in a worktree with a hand-added server" "$whystack" mode engineering "$g"
row_set "$g" agents.claude.mcp "$(row "$g" agents.claude.mcp | jq -sc '(.[0] // []) + ["one"]')"
row_set "$g" agents.claude.off '["off"]'
printf '{"projects": {"%s": {"mcpServers": {"one": {}, "mine": {}}, "disabledMcpServers": ["off", "own"]}}}\n' "$g" >"$HOME/.claude.json"
git -C "$work/lone" worktree remove --force "$g"
expect "status after a worktree with a hand-added server is gone" "$whystack" status
! has_row "$g" && jq -e --arg g "$g" '.projects[$g] == {"mcpServers": {"mine": {}}, "disabledMcpServers": ["own"]}' "$HOME/.claude.json" >/dev/null &&
	pass "a gone worktree keeps the servers that you added" || { fail "a gone worktree keeps the servers that you added"; cat "$HOME/.claude.json"; }

mkdir -p "$work/lone-hold"
g="$work/lone-hold/tree"
git -C "$work/lone" worktree add -q "$g" 2>/dev/null
expect "mode in a worktree behind a folder" "$whystack" mode engineering "$g"
chmod 000 "$work/lone-hold"
"$whystack" status >"$work/out" 2>&1 || true
chmod 755 "$work/lone-hold"
[ -n "$(row "$g" worktree)" ] && pass "a worktree behind a folder that whystack cannot read keeps its record" || fail "a worktree behind a folder that whystack cannot read keeps its record"
rm -rf "$g"
expect "status after a worktree folder is deleted" "$whystack" status
! has_row "$g" && pass "a deleted worktree folder that git calls prunable loses its record" || fail "a deleted worktree folder that git calls prunable loses its record"

g="$work/lone/.claude/worktrees/bad-toml"
git -C "$work/lone" worktree add -q "$g" 2>/dev/null
g="$(cd "$g" && pwd -P)"
expect "mode in a worktree before a TOML error" "$whystack" mode engineering "$g"
[ "$(row "$g" agents.codex.trust)" = 1 ] && pass "whystack records the Codex trust of the worktree" || fail "whystack records the Codex trust of the worktree"
cp "$HOME/.codex/config.toml" "$work/codex-good.toml"
printf 'broken = [\n' >>"$HOME/.codex/config.toml"
git -C "$work/lone" worktree remove --force "$g"
"$whystack" status >"$work/out" 2>&1 || true
[ "$(row "$g" agents.codex.trust)" = 1 ] && has "$work/out" "is not valid TOML" &&
	pass "a TOML error keeps the record of a gone worktree" || { fail "a TOML error keeps the record of a gone worktree"; cat "$work/out"; }
cp "$work/codex-good.toml" "$HOME/.codex/config.toml"
expect "status after the TOML is fixed" "$whystack" status
! has_row "$g" && ! has "$HOME/.codex/config.toml" "$g" &&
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
[ -n "$(row "$rt" id)" ] && has "$HOME/.codex/config.toml" "$rt" && pass "whystack records the id of a trusted worktree" || fail "whystack records the id of a trusted worktree"
git -C "$r" worktree remove --force "$rt"
git -C "$r" worktree add -q "$rt" 2>/dev/null
refuse "a new worktree at the same path needs approval again" "$whystack" mode engineering "$rt" </dev/null
has "$work/out" "approve: .codex/config.toml" && ! has "$HOME/.codex/config.toml" "$rt" && [ -z "$(row "$rt" name)" ] &&
	pass "a new worktree at the same path loses the old record and trust" || { fail "a new worktree at the same path loses the old record and trust"; cat "$work/out"; }

p="$work/replaced"
new_repo "$p"
p="$(cd "$p" && pwd -P)"
expect "mode in a project before a new clone replaces it" "$whystack" mode engineering "$p"
[ -n "$(row "$p" id)" ] && pass "whystack records the id of a main checkout" || fail "whystack records the id of a main checkout"
rm -rf "$p"
new_repo "$p"
expect "status after a new clone replaces the project" "$whystack" status
! has_row "$p" && has "$work/out" "is a new project at the path of a gone one" &&
	pass "a new project at the path of a gone one loses the old record" || { fail "a new project at the path of a gone one loses the old record"; cat "$work/out"; }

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
jq -e 'has("model") | not' "$k/.claude/settings.local.json" >/dev/null && pass "a plain folder mode skips the [claude] table" || fail "a plain folder mode skips the [claude] table"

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

fresh empty
WHYSTACK_DEFAULT_STACK="$work/none" expect "init --empty needs no download" "$whystack" init --empty
stack="$HOME/.whystack/stack"
has "$stack/.claude-plugin/marketplace.json" '"whystack-home"' && pass "the empty marketplace is whystack-home" || fail "the empty marketplace is whystack-home"
[ "$(git -C "$stack" branch --show-current)" = main ] && [ -z "$(git -C "$stack" remote)" ] && pass "the empty stack is its own repo" || fail "the empty stack is its own repo"
expect "the empty stack passes check" "$whystack" check
refuse "init again into a full stack stops" "$whystack" init --empty

market="$work/market"
git init -q -b main "$market"
mkdir -p "$market/.claude-plugin" "$market/p"
printf '{"name": "demo", "owner": {"name": "t"}, "plugins": [{"name": "p", "source": "./p"}]}\n' >"$market/.claude-plugin/marketplace.json"
printf '{"name": "p", "version": "1.0.0"}\n' >"$market/p/plugin.json"
git -C "$market" add -A
git -C "$market" -c user.name=t -c user.email=t@example.com commit -q -m market
git config --global "url.file://$market.insteadOf" https://example.com/demo.git
expect "registry add takes a git URL" "$whystack" registry add https://example.com/demo.git
has "$stack/agents/stack.toml" "[registries.demo]" && pass "the registry is in stack.toml" || fail "the registry is in stack.toml"
[ -f "$HOME/.whystack/state/cache/registries/demo/p/plugin.json" ] && pass "the registry has a copy" || fail "the registry has a copy"
expect "registry list names it" "$whystack" registry list
has "$work/out" "1 plugins" && pass "registry list counts the plugins" || fail "registry list counts the plugins"
refuse "a registry comes once" "$whystack" registry add https://example.com/demo.git
refuse "a folder is no registry" "$whystack" registry add "$market"
expect "check passes with a registry" "$whystack" check
sed -i.old 's/^skills = \[\]/skills = []\nplugins = ["p@demo"]/' "$stack/roles/core/core/core.toml" && rm "$stack/roles/core/core/core.toml.old"
refuse "registry remove stops when a mode uses it" "$whystack" registry remove demo </dev/null
has "$work/out" "p@demo" && pass "registry remove names the plugin" || fail "registry remove names the plugin"
mv "$market" "$market.gone"
refuse "a failed update says so" "$whystack" registry update demo
[ -f "$HOME/.whystack/state/cache/registries/demo/p/plugin.json" ] && pass "a failed update keeps the old copy" || fail "a failed update keeps the old copy"
expect "registry remove --yes removes it" "$whystack" registry remove demo --yes
has "$stack/agents/stack.toml" "[registries.demo]" && fail "the registry is gone from stack.toml" || pass "the registry is gone from stack.toml"
[ ! -e "$HOME/.whystack/state/cache/registries/demo" ] && pass "its copy is gone" || fail "its copy is gone"
refuse "the built-in registry stays" "$whystack" registry remove whystack
refuse "an official marketplace stays" "$whystack" registry remove openai-curated
mkdir "$stack/tools"
refuse "check names an old folder name" "$whystack" check
has "$work/out" "rename tools/ to plugin-registry/" && pass "check gives the new name" || fail "check gives the new name"
fresh linked
expect "init --from a folder links the stack" "$whystack" init --from "$repo/stack"
[ -L "$HOME/.whystack/stack" ] && pass "the stack is a link to the folder" || fail "the stack is a link to the folder"

