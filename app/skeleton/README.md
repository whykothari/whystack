# __NAME__

An agent stack: skills, modes, and agent config for every agent that reads Agent Skills, such as Claude Code and Codex. The `whystack` command and whystack-ui manage it.

## Layout

| Folder | What it holds |
| --- | --- |
| `skills-registry/<skill>/` | Each skill, once. A config lists it by name in `skills`. |
| `mcp-registry/<server>.json` | Each MCP server that no tool brings, once. A config lists it by name in `mcp`. |
| `roles/core/core/core.toml` | What every mode gets. whystack links its skills into this computer. |
| `roles/<role>/` | A group of modes of one type, such as writing or code. |
| `roles/<role>/<role>/<role>.toml` | The mode of the role: skills, MCP servers, network domains, tools, plugins, and hooks. |
| `roles/<role>/<sub-role>/<sub-role>.toml` | A sub-role. It holds whole lists and inherits nothing from the role. It lists a skill of the same name. |
| `tools/<tool>/` | The skills and MCP servers of one outside program or service. |
| `agents/AGENTS.md` | The rules that every agent reads on every computer. |
| `agents/stack.toml` | The agent settings that whystack sets on every computer. |

Each mode and tool is a plugin. whystack makes the `skills/` folder of each mode from the shelf, and git keeps it. Never edit it: run `whystack refresh` after an edit to a skill, and commit the copies. List it in both marketplaces: `.claude-plugin/marketplace.json` and `.agents/plugins/marketplace.json`.

## Commands

| Command | What it does |
| --- | --- |
| `whystack link` | Link the agent files and the core skills into this computer, and copy the skills of each mode into its plugin. A role is never linked to the computer. |
| `whystack refresh [mode]` | Copy the skills that a mode lists from `skills-registry/` into its plugin again. |
| `whystack mode <name> [folder]` | Pick the mode of one repo: a role or a sub-role. It writes `.whystack/config.toml`. |
| `whystack check` | Check skills, configs, MCP files, and marketplaces. |
| `whystack ui` | Open whystack-ui, the page that shows and edits the stack. |
