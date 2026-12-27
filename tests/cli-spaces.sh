#!/bin/bash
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
"$whystack" mode engineering "$r" </dev/null >"$work/out" 2>&1 || true
has "$work/out" "approve: .codex/rules/x.rules" && pass "whystack names each file to approve" || fail "whystack names each file to approve"
