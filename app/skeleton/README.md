# __NAME__

An agent stack: skills, modes, and agent config for every agent that reads Agent Skills, such as Claude Code and Codex. The `whystack` command and whystack-ui manage it.

## Layout

| Folder | What it holds |
| --- | --- |
| `skills-registry/<skill>/` | Each skill, once. A config lists it by name in `skills`. |
| `mcp-registry/<server>.json` | Each MCP server that no tool brings, once. A config lists it by name in `mcp`. |
| `roles/core/config/core.toml` | What every mode gets. whystack links its skills into this computer. |
| `roles/<role>/` | A group of skills of one type, such as writing or code. |
| `roles/<role>/config/<role>.toml` | The mode of the role: skills, MCP servers, network domains, tools, plugins, and hooks. |
| `roles/<role>/config/<profile>.toml` | A profile in that mode. It overrides the role file. Lists replace, except `inherit`, `skills`, and `mcp`, which add up. It lists a skill of the same name. |
| `tools/<tool>/` | The skills and MCP servers of one outside program or service. |
| `agents/AGENTS.md` | The rules that every agent reads on every computer. |
| `agents/stack.toml` | The agent settings that whystack sets on every computer. |

Each role and tool is a plugin. whystack makes `roles/<role>/skills/` from the shelf, and git keeps it. Never edit it: run `whystack refresh` after an edit to a skill, and commit the copies. List it in both marketplaces: `.claude-plugin/marketplace.json` and `.agents/plugins/marketplace.json`.

## Commands

| Command | What it does |
| --- | --- |
| `whystack link` | Link the agent files and the core skills into this computer, and copy the skills of each role into its plugin. A role is never linked to the computer. |
| `whystack refresh [role]` | Copy the skills that a role lists from `skills-registry/` into its plugin again. |
| `whystack mode <name> [folder]` | Pick the mode of one repo: a role or a sub-role. It writes `.whystack/config.toml`. |
| `whystack check` | Check skills, configs, MCP files, and marketplaces. |
| `whystack ui` | Open whystack-ui, the page that shows and edits the stack. |
