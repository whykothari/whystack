#!/bin/bash
fresh "dry home"
expect "init for the dry run tests" "$whystack" init --default
expect "link for the dry run tests" "$whystack" link

cp "$work/bin/claude" "$work/claude.ok"
claude_with_servers
mode_files() {
	printf '%s\n' "$1/.whystack/config.toml" "$1/.claude/settings.local.json" "$1/.codex/config.toml" "$1/.git/info/exclude" \
		"$1/.mcp.json" "$1/.vscode/mcp.json" "$1/.cursor/mcp.json" "$1/.grok/config.toml" "$1/opencode.json" "$1/.agents/mcp_config.json" \
		"$HOME/.codex/config.toml" "${CLAUDE_CONFIG_DIR:-$HOME}/.claude.json" "$HOME/.claude/settings.json"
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
has "$HOME/.codex/config.toml" '[mcp_servers.pencil]' || printf '\n[mcp_servers.pencil]\ncommand = "pencil-mcp"\n' >>"$HOME/.codex/config.toml"
jq -n '{own: 1, projects: {"/elsewhere": {mcpServers: {other: {command: "x"}}}}}' >"$HOME/.claude.json"
y="$work/dry-pick"
new_repo "$y"
expect "a mode before the dry runs" "$whystack" mode engineering "$y" --mcp-off '["pencil"]'
dry_matches "a plain switch" "$y" design "$y"
dry_matches "a switch with --mcp-off" "$y" engineering "$y" --mcp-off '["pencil", "claude.ai Gmail"]'
jq -r 'select(.path | endswith("/.claude.json")) | .text' "$work/dry.json" | jq -e --arg d "$y" 'keys == ["projects"] and (.projects | keys) == [$d]' >/dev/null &&
	pass "the dry run shows only this project in .claude.json" || fail "the dry run shows only this project in .claude.json"
dry_matches "mode none" "$y" none "$y"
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
rm -f "$HOME/.claude.json"
perl -0pi -e 's/\n\[mcp_servers\.pencil\]\ncommand = "pencil-mcp"\n//' "$HOME/.codex/config.toml"
cp "$work/claude.ok" "$work/bin/claude"
