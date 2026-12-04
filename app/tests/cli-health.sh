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
mkdir -p "$HOME/.whystack/state/backup/kept"
expect "purge lists its steps" "$whystack" purge
has "$work/out" "would take the mode out of" && pass "purge names the project" || fail "purge names the project"
has_row "$p" && pass "purge with no --yes keeps the record" || fail "purge with no --yes keeps the record"
[ -L "$HOME/.agents/skills/unslop" ] && pass "purge with no --yes keeps the links" || fail "purge with no --yes keeps the links"
expect "purge --yes takes whystack off" "$whystack" purge --yes
! has "$p/.whystack/config.toml" "engineering" 2>/dev/null && pass "purge takes the mode out of the project" || fail "purge takes the mode out of the project"
[ ! -e "$HOME/.agents/skills/unslop" ] && [ ! -e "$HOME/.claude/CLAUDE.md" ] && pass "purge removes the links to the stack" || fail "purge removes the links to the stack"
[ ! -e "$HOME/.whystack/state/whystack.db" ] && pass "purge removes the records" || fail "purge removes the records"
[ -d "$HOME/.whystack/state/backup/kept" ] && pass "purge keeps the backup" || fail "purge keeps the backup"
[ -d "$HOME/.whystack/stack/roles" ] && pass "purge keeps the stack" || fail "purge keeps the stack"
expect "doctor passes after purge" "$whystack" doctor
expect "link works again after purge" "$whystack" link

fresh health-old
mkdir -p "$HOME/.whystack/state"
cp -R "$repo/stack/." "$HOME/.whystack/"
refuse "check stops on the old layout" "$whystack" check
has "$work/out" "whystack migrate" && pass "check names the migrate command" || fail "check names the migrate command"
refuse "doctor fails on the old layout" "$whystack" doctor
has "$work/out" "whystack migrate" && pass "doctor names the migrate command" || fail "doctor names the migrate command"
expect "migrate --dry-run" "$whystack" migrate --dry-run
[ -d "$HOME/.whystack/roles" ] && pass "migrate --dry-run moves nothing" || fail "migrate --dry-run moves nothing"
expect "migrate moves the stack" "$whystack" migrate
[ -d "$HOME/.whystack/stack/roles/core" ] && [ ! -e "$HOME/.whystack/roles" ] && [ -d "$HOME/.whystack/state" ] &&
	pass "the stack is in ~/.whystack/stack" || fail "the stack is in ~/.whystack/stack"
[ -d "$HOME/.whystack/stack/.git" ] && pass "migrate moves the git folder with the stack" || fail "migrate moves the git folder with the stack"
expect "check passes after migrate" "$whystack" check
expect "migrate with nothing to do" "$whystack" migrate
has "$work/out" "nothing to migrate" && pass "migrate says that it found nothing" || fail "migrate says that it found nothing"
