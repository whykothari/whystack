# 0024. Tool plugins: added, on everywhere, or on per project

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The stack's tool plugins live in Claude and Codex. Each agent has three settings per tool: added to the computer but off, on in every project, and on or off in one project. Codex has no command to turn a plugin on or off.

## Decision

- A project setting beats the setting for every project.
- `settings.local.json` beats `settings.json`, as in Claude.
- The page changes plugins through each agent's CLI. For Codex, it edits the config file one line at a time and keeps every other line.
- A CLI output names only plugins and paths, so its last line comes back with an error.
- The setting goes in a project file. A linked `.claude` or `.codex`, or a linked file, is refused.
- A new config file is closed to other accounts. An old one keeps its mode.
- Codex ignores the settings of a project that you do not trust. The page asks you to trust it, and never trusts it for you.
- The MCP check uses the added plugins to tell a plugin server from a server in the agent's own settings.
- A plugin change adds or removes a server, so the server check runs again after it.
- A change in one place can change what every page shows, so the next read of each folder is new.

## Consequences

- A whole-file rewrite of the Codex config drops the user's comments and keys.
- A setting in an untrusted Codex project does nothing and confuses the user.

## Code

- `app/ui/src/toolplugins.rs`: `added_tools`, `run`, `set_line`, `edit_toml`, `trust_codex_project`
- `app/ui/web/toolswitch.js`: `change`
- `app/ui/web/edit.js`
