#!/bin/bash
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
row_set "$m" agents.claude.mcp '["stuck"]'
jq -n --arg d "$m" '{projects: {($d): {mcpServers: {stuck: {command: "x"}}}}}' >"$HOME/.claude.json"
cp "$work/bin/claude" "$work/claude.ok"
printf '#!/bin/bash\ncase "$*" in *"mcp remove"*) exit 1 ;; *"list --json"*) echo "[]" ;; esac\nexit 0\n' >"$work/bin/claude"
refuse "mode none stops when Claude keeps a server" "$whystack" mode none "$m"
row "$m" agents.claude.mcp | grep -q stuck && pass "the state keeps the server to take out" || fail "the state keeps the server to take out"
has "$m/.whystack/config.toml" 'mode = "engineering"' && pass "a stopped mode none keeps the pick" || fail "a stopped mode none keeps the pick"
refuse "a switch stops when Claude keeps a server" "$whystack" mode design "$m"
has "$m/.whystack/config.toml" 'mode = "engineering"' && pass "a stopped switch keeps the pick" || fail "a stopped switch keeps the pick"
echo '{' >"$HOME/.claude.json"
refuse "mode none stops when ~/.claude.json is not valid" "$whystack" mode none "$m"
row "$m" agents.claude.mcp | grep -q stuck && pass "a bad ~/.claude.json keeps the state" || fail "a bad ~/.claude.json keeps the state"
rm -f "$HOME/.claude.json"
refuse "mode none stops when ~/.claude.json is missing" "$whystack" mode none "$m"
row "$m" agents.claude.mcp | grep -q stuck && pass "a missing ~/.claude.json keeps the state" || fail "a missing ~/.claude.json keeps the state"
jq -n --arg d "$m" '{projects: {($d): {mcpServers: {}}}}' >"$HOME/.claude.json"
cp "$work/claude.ok" "$work/bin/claude"
expect "mode none after Claude takes it out" "$whystack" mode none "$m"
rm -f "$HOME/.claude.json"

printf '#!/bin/bash\n' >"$work/bin/claude"
cat >>"$work/bin/claude" <<'EOF2'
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
core_mcp="$HOME/.whystack/stack/roles/core/mcp.json"
cp "$core_mcp" "$work/core-mcp.json"
k="$work/mcp-keep"
new_repo "$k"
echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/mcp"}}}' >"$core_mcp"
expect "mode adds the core server" "$whystack" mode engineering "$k"
expect "the same mode again" "$whystack" mode engineering "$k"
row "$k" agents.claude.mcp | grep -q plain && pass "a kept server stays whystack's" || fail "a kept server stays whystack's"
[ "$(grep -c 'mcp add-json --scope local plain' "$HOME/claude.log")" = 1 ] && pass "a kept server is added once" || fail "a kept server is added once"
expect "mode none after a kept server" "$whystack" mode none "$k"
jq -e --arg d "$k" '.projects[$d].mcpServers.plain == null' "$HOME/.claude.json" >/dev/null &&
	pass "mode none takes out a kept server" || fail "mode none takes out a kept server"

touch "$HOME/refuse-stdin"
expect "mode with a plain URL and no stdin" "$whystack" mode engineering "$k"
jq -e --arg d "$k" '.projects[$d].mcpServers.plain != null' "$HOME/.claude.json" >/dev/null &&
	pass "a plain URL goes as an argument" || fail "a plain URL goes as an argument"
expect "mode none for the token test" "$whystack" mode none "$k"
echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/s/tok3n/mcp"}}}' >"$core_mcp"
expect "mode with a token in the URL path and no stdin" "$whystack" mode engineering "$k"
! has "$HOME/claude.log" tok3n && pass "a token in the URL path never goes as an argument" || fail "a token in the URL path never goes as an argument"
expect "mode none after the token test" "$whystack" mode none "$k"
rm -f "$HOME/refuse-stdin" "$HOME/.claude.json"

echo '{' >"$core_mcp"
refuse "mode stops on a bad core mcp.json" "$whystack" mode engineering "$k"
cp "$work/core-mcp.json" "$core_mcp"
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
CONNECTED='["claude","codex","cursor","antigravity"]' connect "$XDG_STATE_HOME/whystack" "$HOME/.whystack/state"
expect "a pick with Copilot CLI not connected" "$whystack" mode design "$o" --mcp-off '["pencil"]'
[ ! -e "$o/.github" ] && pass "whystack makes no Copilot file when Copilot CLI is not connected" || fail "whystack makes no Copilot file when Copilot CLI is not connected"
has "$work/out" "not connected to whystack, so the mode leaves it out" && pass "the mode names the agent that is not connected" || { fail "the mode names the agent that is not connected"; cat "$work/out"; }
expect "mode none with Copilot CLI not connected" "$whystack" mode none "$o"
connect "$XDG_STATE_HOME/whystack" "$HOME/.whystack/state"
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
printf 'mode = "engineering"\n[broken\n' >"$b/.whystack/config.toml"
refuse "mode none with a bad project file stops" "$whystack" mode none "$b"
[ -n "$(row "$b" name)" ] && pass "a bad project file keeps the undo state" || fail "a bad project file keeps the undo state"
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
		"$1/.cursor/mcp.json" "$1/.github/mcp.json" "$1/.agents/mcp_config.json" \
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
echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/mcp"}}}' >"$core_mcp"
has "$HOME/.codex/config.toml" '[mcp_servers.pencil]' || printf '\n[mcp_servers.pencil]\ncommand = "pencil-mcp"\n' >>"$HOME/.codex/config.toml"
jq -n '{own: 1, projects: {"/elsewhere": {mcpServers: {other: {command: "x"}}}}}' >"$HOME/.claude.json"
y="$work/dry-pick"
new_repo "$y"
expect "a mode before the dry runs" "$whystack" mode engineering "$y" --mcp-off '["pencil"]'
dry_matches "a plain switch" "$y" design "$y"
dry_matches "a switch with --mcp-off" "$y" engineering "$y" --mcp-off '["pencil", "claude.ai Gmail"]'
dry_matches "mode none" "$y" none "$y"
touch "$HOME/refuse-stdin"
jq '.mcpServers.secret = {command: "x", env: {K: "v"}}' "$core_mcp" >"$work/t" && cp "$work/t" "$core_mcp"
dry_matches "Claude refuses stdin" "$y" design "$y"
jq -r 'select(.path | endswith("/.claude.json")) | .text' "$work/dry.json" | jq -e --arg d "$y" 'keys == ["projects"] and (.projects | keys) == [$d]' >/dev/null &&
	pass "the dry run shows only this project in .claude.json" || fail "the dry run shows only this project in .claude.json"
jq -r 'select(.path | endswith("/.claude.json")) | .text' "$work/dry.json" | jq -e '[.projects[].mcpServers // {} | keys[]] | index("plain") != null and index("secret") == null' >/dev/null &&
	pass "the dry run shows no server that Claude refuses" || fail "the dry run shows no server that Claude refuses"
has "$work/dry.err" "Claude did not read the MCP server secret on stdin" && pass "the dry run says that Claude refused" || fail "the dry run says that Claude refused"
rm -f "$HOME/refuse-stdin"
echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/mcp"}}}' >"$core_mcp"
"$whystack" mode none "$y" >/dev/null 2>&1
mkdir -p "$HOME/.copilot" "$HOME/.gemini/antigravity" "$y/.cursor"
echo '{"mcpServers": {"mine": {"command": "m"}}}' >"$y/.cursor/mcp.json"
jq '.mcpServers.secret = {command: "x", env: {K: "v"}} | .mcpServers.old = {type: "sse", url: "https://mcp.example.com/sse"}' "$core_mcp" >"$work/t" && cp "$work/t" "$core_mcp"
expect "a mode with agent MCP files" "$whystack" mode design "$y"
jq -e '.mcpServers.plain == {url: "https://mcp.example.com/mcp"} and .mcpServers.mine.command == "m" and (.mcpServers | has("secret") | not)' "$y/.cursor/mcp.json" >/dev/null &&
	pass "Cursor gets the server with no secret and keeps mine" || fail "Cursor gets the server with no secret and keeps mine"
jq -e '.mcpServers.plain == {type: "http", url: "https://mcp.example.com/mcp", tools: ["*"]} and .mcpServers.old.type == "sse"' "$y/.github/mcp.json" >/dev/null &&
	pass "Copilot CLI gets the servers in its shape" || fail "Copilot CLI gets the servers in its shape"
jq -e '.mcpServers.plain == {serverUrl: "https://mcp.example.com/mcp"} and (.mcpServers | has("old") | not)' "$y/.agents/mcp_config.json" >/dev/null &&
	pass "Antigravity gets serverUrl and no SSE server" || fail "Antigravity gets serverUrl and no SSE server"
has "$work/out" "Cursor does not get these MCP servers" && pass "the mode names the servers that an agent file leaves out" || fail "the mode names the servers that an agent file leaves out"
expect "mode none with agent MCP files" "$whystack" mode none "$y"
[ ! -e "$y/.github/mcp.json" ] && [ ! -e "$y/.agents" ] && jq -e '.mcpServers == {mine: {command: "m"}}' "$y/.cursor/mcp.json" >/dev/null &&
	pass "mode none takes its servers out of the agent files" || fail "mode none takes its servers out of the agent files"
rm -rf "$y/.cursor" "$HOME/.copilot" "$HOME/.gemini"
echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/mcp"}}}' >"$core_mcp"
if [ "${WHYSTACK_REAL_CLAUDE:-}" = 1 ]; then
	if [ -z "$real_claude" ]; then
		fail "the real claude CLI is on PATH"
	else
		cp "$work/bin/claude" "$work/claude.before-real"
		rm -f "$work/bin/claude" && ln -s "$real_claude" "$work/bin/claude"
		export CLAUDE_CONFIG_DIR="$HOME/claude-config"
		mkdir -p "$CLAUDE_CONFIG_DIR"
		jq '.mcpServers.secret = {command: "x", env: {K: "v"}}' "$core_mcp" >"$work/t" && cp "$work/t" "$core_mcp"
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
		echo '{"mcpServers": {"plain": {"type": "http", "url": "https://mcp.example.com/mcp"}}}' >"$core_mcp"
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
cp "$work/core-mcp.json" "$core_mcp"
cp "$work/claude.ok" "$work/bin/claude"

