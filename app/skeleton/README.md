# __NAME__

An agent stack: skills, modes, and agent config for every agent that reads Agent Skills, such as Claude Code and Codex. The `whystack` command and whystack-ui manage it.

## Layout

| Folder | What it holds |
| --- | --- |
| `roles/core/` | The skills that every mode gets. |
| `roles/<role>/` | A group of skills of one type, such as writing or code. |
| `roles/<role>/config/<role>.toml` | The mode of the role: network domains, MCP servers, tools, plugins, and hooks. |
| `roles/<role>/config/<profile>.toml` | A profile in that mode. It overrides the role file, and lists replace. A skill folder of the same name comes with it. |
| `tools/<tool>/` | The skills and MCP servers of one outside program or service. |
| `agents/AGENTS.md` | The rules that every agent reads on every computer. |
| `agents/stack.toml` | The agent settings that whystack sets on every computer. |

Each role and tool is a plugin. List it in both marketplaces: `.claude-plugin/marketplace.json` and `.agents/plugins/marketplace.json`.

## Commands

| Command | What it does |
| --- | --- |
| `whystack link` | Link the agent files and the core skills into this computer. A role is never linked to the computer. |
| `whystack mode <name> [folder]` | Pick the mode of one repo: a role or a sub-role. It writes `.whystack/config.toml`. |
| `whystack check` | Check skills, configs, MCP files, and marketplaces. |
| `whystack ui` | Open whystack-ui, the page that shows and edits the stack. |
