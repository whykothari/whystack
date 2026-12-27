#!/bin/bash
fresh "worktrees home"
expect "init for the worktree tests" "$whystack" init --default
expect "link for the worktree tests" "$whystack" link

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
