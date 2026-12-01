# 0014. Stack config: inherit, names, and the MCP file contract

Status: Accepted, 2026-12-01, recovered from code comments

## Context

A role uses tools through `inherit` in its config. A mode is a role or a sub-role, and `whystack mode` finds it by name. Claude, Codex, and other hosts read the same `mcp.json`. `agents/stack.toml` holds generic keys that `link` writes into each harness.

## Decision

- `inherit = [...]` in `config/<name>.toml` names plugins: tools, mods, roles, or sub-roles. A sub-role also gets its role. The lists add up and follow chains. Core is on the computer, so it is never in the list, and no role depends on it.
- A role uses a tool when its Claude marketplace entry lists the tool plugin as a dependency. `whystack deps` writes the dependencies from the inherit lists. The page sets the tools in `inherit` and keeps the other entries, so the page and the command agree.
- A mode or profile picks MCP servers, tools, and plugins by name, from what its role offers. A list it leaves out means everything.
- Only the core servers go into a project. The role and tool servers come with their plugins.
- A mode gets every tool in its inherit list. Claude turns a role plugin off when one of its dependencies is off.
- A core `mcp.json` that `jq` cannot read stops the pick, so a mode never applies without its servers.
- `mcp.json` follows the Agent Plugins contract, the one MCP file that all hosts read. A stdio server runs a command from PATH, with no plugin paths. SSE is left out, because Codex has no SSE transport. Names follow the Claude name rule, and Claude reserves `__proto__`. The URL needs a host and no `#fragment`. No string may hold a NUL byte. The last host label must start with a letter. Punycode hosts are left out.
- A role and a tool share one name space, so a new one needs a name that is free in both marketplaces.
- A mode name must be free in every role and every profile. It must also be free of every plugin name, as the CLI reads a plugin name as a mode. `none` is not a mode name, because `whystack mode none` removes the mode.
- A tool skill loads only when called, like every skill that is not a role skill.
- `link` makes the native keys of each harness from the generic stack. A key with no value is left out. A table that the stack left empty on purpose stays.
- whystack owns these keys whole, so a device value that the stack does not have goes away. The union keys keep the device entries too.
- A stack with no `off` list leaves the device skill settings alone.
- A hook list of the stack, such as the privacy guard, adds to the device hooks and never replaces them.
- The page follows `stack_jq` in `bin/whystack` to show where each generic key goes.
- Each edit from the manage view writes a stack file only. `whystack link` applies it to the computer.

## Consequences

- A name that is both a tool and a mode makes `whystack mode` pick the wrong thing.
- A server with plugin paths fails in Codex and in a project copy.
- A stack that replaces device hooks turns off the user's own guards.

## Code

- `app/bin/whystack`: `core_plugin`, `cmd_deps`, `role_tools`, `role_config`, `role_pick`, `cmd_check`, `unpack`
- `app/ui/src/edit.rs`: `plugin_name_free`, `mode_name_free`, `role_tools_json`
- `app/ui/web/model.js`: `STACK_TARGETS`
