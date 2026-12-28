#!/bin/bash
fresh "versions home"
expect "init for the version tests" "$whystack" init --empty
stack="$HOME/.whystack/stack"
git -C "$stack" config user.email test@example.com
git -C "$stack" config user.name test

skill() {
	mkdir -p "$stack/skills/$1"
	printf -- '---\nname: %s\ndescription: Test skill.\n---\n\n%s\n' "$1" "$2" >"$stack/skills/$1/SKILL.md"
}
of_skill() { grep -oE '[0-9]+\.[0-9]+\.[0-9]+' "$stack/skills/$1/SKILL.md" | head -1; }
of_role() { jq -r .version "$(find "$stack/roles/$1/$1" -maxdepth 2 -name plugin.json | head -1)"; }
is() { [ "$2" = "$3" ] && pass "$1" || fail "$1: got $2, expected $3"; }

skill notes "First text."
mkdir -p "$stack/roles/writer/writer"
cat >"$stack/roles/writer/writer/plugin.json" <<'EOT'
{ "name": "writer", "version": "0.1.0", "description": "Test role." }
EOT
printf 'skills = ["notes"]\ninherit = []\n' >"$stack/roles/writer/writer/writer.toml"
expect "refresh of the new role" "$whystack" refresh writer
expect "the first link" "$whystack" link
is "the first link gives the role no new number" "$(of_role writer)" 0.1.0

m="$work/versions-project"
new_repo "$m"
expect "mode writer" "$whystack" mode writer "$m"
is "a mode change with no edit gives no new number" "$(of_role writer)" 0.1.0

skill notes "Second text."
skill notes "Third text."
before="$(tree_sum "$stack")"
expect "a dry run with an edit" "$whystack" mode --dry-run writer "$m"
is "a dry run sets no number" "$(tree_sum "$stack")" "$before"
expect "mode writer after an edit" "$whystack" mode writer "$m"
is "two text edits are one patch" "$(of_skill notes)" 0.1.1
is "the role gets the same level" "$(of_role writer)" 0.1.1

printf 'More.\n' >"$stack/skills/notes/more.md"
expect "link after a new file" "$whystack" link
is "a new file is a minor" "$(of_skill notes)" 0.2.0
is "the role follows with a minor" "$(of_role writer)" 0.2.0

rm "$stack/skills/notes/more.md"
expect "link after a removed file" "$whystack" link
is "a removed file is a major" "$(of_skill notes)" 1.0.0
is "the role follows with a major" "$(of_role writer)" 1.0.0
expect "a second link" "$whystack" link
is "a second link gives no new number" "$(of_skill notes)" 1.0.0

shop="$work/versions-shop"
new_repo "$shop"
shop_skill() {
	mkdir -p "$shop/skills/maker" "$shop/.claude-plugin"
	printf '{"name":"whystack","plugins":[]}\n' >"$shop/.claude-plugin/marketplace.json"
	printf -- '---\nname: maker\ndescription: Test skill.\n---\n\n%s\n' "$1" >"$shop/skills/maker/SKILL.md"
	git -C "$shop" add -A
	git -C "$shop" commit -qm fixture
}
git -C "$shop" config uploadpack.allowFilter true
shop_skill "Maker text."
port=$((20000 + $$ % 20000))
WHYSTACK_DEFAULT_STACK="file://$shop" "$work/bin/page-server" --no-open --port "$port" >"$work/page.log" 2>&1 &
page="http://localhost:$port"
opener="$HOME/.whystack/state/ui-open-$port.html"
for _ in $(seq 50); do [ -f "$opener" ] && break; sleep 0.1; done
token="$(sed -n 's/.*#token=\([0-9a-zA-Z_-]*\)".*/\1/p' "$opener" | head -1)"
ask() { curl -s -H "x-whystack-token: $token" "$page/api/$1"; }
send() { curl -s -H "x-whystack-token: $token" -H "Origin: $page" -d "$2" "$page/api/$1"; }

other="$work/versions-other"
broken="$work/versions-broken"
new_repo "$other"
new_repo "$broken"
expect "mode writer in a second project" "$whystack" mode writer "$other"
expect "mode writer in a third project" "$whystack" mode writer "$broken"
printf 'mode = [' >"$broken/.whystack/config.toml"
mkdir -p "$stack/plugins/pen"
printf '{ "name": "pen", "version": "0.1.0", "description": "Test plugin." }\n' >"$stack/plugins/pen/plugin.json"
jq '.plugins += [{"name":"pen","source":"./plugins/pen"}]' "$stack/.claude-plugin/marketplace.json" >"$work/market" && cp "$work/market" "$stack/.claude-plugin/marketplace.json"
printf 'skills = ["notes"]\ninherit = ["pen"]\n' >"$stack/roles/writer/writer/writer.toml"
is "the project names the others with the mode" "$(ask "project/versions?dir=$m" | jq -c '.projects | sort')" '["versions-broken","versions-other"]'
send project/refresh "{\"dir\":\"$m\"}" >"$work/refresh.json"
is "a project that fails is named" "$(jq -c .failed "$work/refresh.json")" '["versions-broken"]'
is "a refresh gives the role a minor" "$(of_role writer)" 1.1.0
pen="pen@$(jq -r .name "$stack/.claude-plugin/marketplace.json")"
for dir in "$m" "$other"; do
	is "a refresh turns the new plugin on in $(basename "$dir")" "$(jq -r --arg p "$pen" '.enabledPlugins[$p]' "$dir/.claude/settings.local.json")" true
done

send registries/update '{"name":"whystack"}' >/dev/null
is "the page installs the registry skill" "$(send registries/pick '{"registry":"whystack","kind":"skill","name":"maker"}' | jq -r .ok)" true
skill maker "My text."
shop_skill "New maker text."
send registries/item/update '{"kind":"skills","name":"maker"}' >"$work/update.json"
is "an update of an edited item changes nothing" "$(jq -r .changed "$work/update.json")" false
has "$stack/skills/maker/SKILL.md" "My text." && pass "an update keeps your edit" || fail "an update keeps your edit"
is "an edited item gets the next number" "$(of_skill maker)" 0.1.1
! has "$stack/whystack.lock" "skills/maker" && pass "an edited item is yours" || fail "an edited item is yours"
