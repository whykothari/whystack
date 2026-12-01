# 0011. Project MCP status and sign-in stay in each agent

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The project page shows the MCP servers of a project in each agent, with their health, and lets the user sign in. Each agent keeps its own tokens. A check starts each server, so it costs time.

## Decision

- Each agent keeps its own tokens, so the page never sees one. Sign-in goes through the CLI of each agent.
- The page signs in to MCP servers only through CLIs with a checked `mcp login`, `logout`, and `list`.
- A sign-in works only for a remote server that the agent listed last, for a known agent. No other text reaches the CLI as a server name.
- A sign-in starts in the background. The CLI opens the browser and waits there, so the page asks for the state later. Its output stays out of the page, because it can hold the sign-in link.
- `"~"` means the servers of your user. Any other folder must be a project that whystack knows, or a listed project.
- `claude mcp list` and the Codex app-server start each server to check its health, so a list can be slow.
- `codex mcp login` knows only the servers in the settings, so a server from another place has no sign-in row.
- The reader drops the comments and the trailing commas that VS Code and Cursor allow in their JSON settings.
- All agents are read at the same time. An agent that is not on this computer gets no column. On a project page, neither does an agent that lists no server.
- The servers of your user are saved after each check, so the Tools page can show them at once. Without `fresh`, the saved check comes back with `cached`. The page then asks with `fresh` and draws that.
- The saved file holds server URLs, so it is 0600. Jobs live only in the process, so they are added after the save.
- With no check, read the servers from the agent's settings files. A project file comes first, so its server wins.
- A server gives the same tools in each project, so each Codex check adds its tool sizes to one file in the state folder.
- The project panel runs the check only when the person asks, and one check serves the project while the panel is open.
- A chip shows the worst state over all agents: a dot only when each agent connects, and a word for any other state.

## Consequences

- A page that holds a token becomes one more place to leak it.
- A check on each page load starts every server of every project.

## Code

- `app/ui/src/mcp.rs`: `status_json`, `login_json`, `checked`, `resolve`, `config_rows`, `tool_sizes`, `KNOWN`, `SIZES`
- `app/ui/src/providers.rs`
- `app/ui/web/pickmode.js`: `MCP_STATES`
