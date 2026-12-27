#!/bin/bash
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
[ -f "$HOME/.whystack/cache/registries/demo/p/plugin.json" ] && pass "the registry has a copy" || fail "the registry has a copy"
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
[ -f "$HOME/.whystack/cache/registries/demo/p/plugin.json" ] && pass "a failed update keeps the old copy" || fail "a failed update keeps the old copy"
expect "registry remove --yes removes it" "$whystack" registry remove demo --yes
has "$stack/agents/stack.toml" "[registries.demo]" && fail "the registry is gone from stack.toml" || pass "the registry is gone from stack.toml"
[ ! -e "$HOME/.whystack/cache/registries/demo" ] && pass "its copy is gone" || fail "its copy is gone"
refuse "the built-in registry stays" "$whystack" registry remove whystack
refuse "an official marketplace stays" "$whystack" registry remove openai-curated
mkdir "$stack/tools"
expect "check ignores an empty tools folder" "$whystack" check
mkdir "$stack/tools/old"
refuse "check names an old folder name" "$whystack" check
has "$work/out" "rename tools/ to plugins/" && pass "check gives the new name" || fail "check gives the new name"
fresh linked
expect "init --from a folder links the stack" "$whystack" init --from "$repo/registry"
[ -L "$HOME/.whystack/stack" ] && pass "the stack is a link to the folder" || fail "the stack is a link to the folder"
