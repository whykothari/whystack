# whystack-home

An agent stack: skills, modes, and agent config for every agent that reads Agent Skills, such as Claude Code and Codex. The `whystack` command and whystack-ui manage it.

## Layout

| Folder | What it holds |
| --- | --- |
| `roles/core/core/` | `core.toml` names the skills and MCP servers that every mode gets. |
| `roles/<role>/<mode>/` | A mode: `<mode>.toml` names its skills, MCP servers, and plugins. whystack copies the skills in. |
| `skill-registry/` | Each skill, one folder each. |
| `mcp-registry/` | Each MCP server that is not in a plugin, one `<name>.json` each. |
| `plugin-registry/<plugin>/` | The skills and MCP servers of one outside program or service. |
| `agents/AGENTS.md` | The rules that every agent reads on every computer. |
| `agents/stack.toml` | The agent settings that whystack sets on every computer. |

Each mode and each folder in `plugin-registry/` is a plugin. List it in both marketplaces: `.claude-plugin/marketplace.json` and `.agents/plugins/marketplace.json`.

## Commands

| Command | What it does |
| --- | --- |
| `whystack link` | Link the agent files and the core skills into this computer. A role is never linked to the computer. |
| `whystack mode <name> [folder]` | Pick the mode of one repo: a role or a sub-role. It writes `.whystack/config.toml`. |
| `whystack check` | Check skills, configs, MCP files, and marketplaces. |
| `whystack ui` | Open whystack-ui, the page that shows and edits the stack. |
