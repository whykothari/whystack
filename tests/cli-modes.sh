#!/bin/bash
fresh "modes home"
expect "init for the mode tests" "$whystack" init --default
expect "link for the mode tests" "$whystack" link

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
expect "mode none in a plain folder" "$whystack" mode none "$w"
[ ! -e "$w/.claude/settings.local.json" ] &&
	pass "none deletes the Claude file that the mode made in a plain folder" || fail "none deletes the Claude file that the mode made in a plain folder"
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
