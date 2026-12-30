#!/bin/bash
fresh health-none
refuse "doctor fails with no stack" "$whystack" doctor
has "$work/out" "FAIL stack" && pass "doctor names the missing stack" || fail "doctor names the missing stack"
has "$work/out" "ok   git" && pass "doctor goes on after a failed check" || fail "doctor goes on after a failed check"
refuse "doctor takes no option" "$whystack" doctor --fix
expect "version prints the version" "$whystack" version
has "$work/out" "whystack-cli 0." && pass "version names the program" || fail "version names the program"
expect "--version prints the version" "$whystack" --version
expect "purge with nothing on this computer" "$whystack" purge
has "$work/out" "nothing changed" && pass "purge with no --yes changes nothing" || fail "purge with no --yes changes nothing"

fresh health
expect "init for the health commands" "$whystack" init --default
expect "doctor passes in a new home" "$whystack" doctor
has "$work/out" "ok   stack" && pass "doctor finds the stack" || fail "doctor finds the stack"
mkdir -p "$HOME/.whystack/.stack-clone.1" "$HOME/.whystack/.stack-clone.2"
touch -t 202001010000 "$HOME/.whystack/.stack-clone.1"
expect "cleanup --dry-run lists the leftovers" "$whystack" cleanup --dry-run
has "$work/out" "would remove ~/.whystack/.stack-clone.1" && pass "cleanup --dry-run names the old clone" || fail "cleanup --dry-run names the old clone"
[ -d "$HOME/.whystack/.stack-clone.1" ] && pass "cleanup --dry-run removes nothing" || fail "cleanup --dry-run removes nothing"
expect "cleanup removes the leftovers" "$whystack" cleanup
[ ! -e "$HOME/.whystack/.stack-clone.1" ] && pass "cleanup removes the old clone" || fail "cleanup removes the old clone"
[ -d "$HOME/.whystack/.stack-clone.2" ] && pass "cleanup keeps a clone of a run that can be live" || fail "cleanup keeps a clone of a run that can be live"
rmdir "$HOME/.whystack/.stack-clone.2"
expect "cleanup with nothing to do" "$whystack" cleanup
has "$work/out" "nothing to clean up" && pass "cleanup says that it found nothing" || fail "cleanup says that it found nothing"

p="$work/purge-project"
new_repo "$p"
expect "link before purge" "$whystack" link
expect "mode before purge" "$whystack" mode engineering "$p"
mkdir -p "$HOME/.whystack/state/backup/kept" && touch "$HOME/.whystack/state/backup/kept/file"
expect "purge lists its steps" "$whystack" purge
has "$work/out" "would take the mode out of" && pass "purge names the project" || fail "purge names the project"
has_row "$p" && pass "purge with no --yes keeps the record" || fail "purge with no --yes keeps the record"
[ -L "$HOME/.agents/skills/unslop" ] && pass "purge with no --yes keeps the links" || fail "purge with no --yes keeps the links"
held="$work/purge-held"
python3 -c 'import fcntl, sys, time; f = open(sys.argv[1], "a"); fcntl.flock(f, fcntl.LOCK_EX); open(sys.argv[2], "w").close(); time.sleep(60)' "$HOME/.whystack/state.purge.lock" "$held" &
holder=$!
while [ ! -e "$held" ]; do sleep 0.1; done
refuse "status while purge runs" "$whystack" status
has "$work/out" "whystack purge is running" && pass "a command stops while purge runs" || fail "a command stops while purge runs"
printf '%s\n' "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"mode_show\",\"arguments\":{\"dir\":\"$p\"}}}" | "$work/bin/whystack-mcp" >"$work/out" 2>&1
has "$work/out" "whystack purge is running" && pass "an MCP tool stops while purge runs" || fail "an MCP tool stops while purge runs"
kill "$holder"
wait "$holder" 2>/dev/null || true
expect "purge --yes takes whystack off" "$whystack" purge --yes
[ ! -e "$HOME/.whystack/state.purge.lock" ] && pass "purge removes its lock" || fail "purge removes its lock"
! has "$p/.whystack/config.toml" "engineering" 2>/dev/null && pass "purge takes the mode out of the project" || fail "purge takes the mode out of the project"
[ ! -e "$HOME/.agents/skills/unslop" ] && [ ! -e "$HOME/.claude/CLAUDE.md" ] && pass "purge removes the links to the stack" || fail "purge removes the links to the stack"
[ ! -e "$HOME/.whystack/state/whystack.db" ] && pass "purge removes the records" || fail "purge removes the records"
[ -d "$HOME/.whystack/state/backup/kept" ] && pass "purge keeps the backup" || fail "purge keeps the backup"
[ -d "$HOME/.whystack/stack/roles" ] && pass "purge keeps the stack" || fail "purge keeps the stack"
expect "doctor passes after purge" "$whystack" doctor
expect "link works again after purge" "$whystack" link
