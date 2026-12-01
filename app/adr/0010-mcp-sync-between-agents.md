# 0010. MCP servers turn on and off per agent through its own CLI

Status: Accepted, 2026-12-01, recovered from code comments

## Context

A user MCP server can come from Claude, from Codex, or from the stack. The Tools page turns it on in one agent and off in another. Each agent has its own config format and its own sign-in store. Some servers belong to a desktop app or to a tool plugin.

## Decision

- Turn a server on or off in one agent through that agent's own CLI, or its own config file. The page gets only whether it worked.
- A toggle works only for an agent and server pair that the last list showed with a switch. No other text reaches a CLI as a server name.
- The server to turn on comes from its own last copy first, then the stack, then the copy of another agent.
- Codex keeps its whole table, with its tool lists and timeouts. Off and on change only `enabled`. A server that Codex lacks gets a new table in the file. The page does not use `codex mcp add`, so the secrets are never in process arguments.
- Claude reads `${VAR}` in a header, so a Codex bearer token variable keeps working.
- Claude reads `${VAR}` in env, and Codex does not. Such a value cannot be copied to Codex as it is.
- `"Bearer ${VAR}"` becomes a Codex bearer token variable. `codex mcp add` has no option for other headers.
- Claude removes the server on off, so off is offered only when the saved copy can bring it back. Save the current definition before anything is removed.
- A server with secrets comes back only through `claude mcp add-json` on stdin. Off runs the same check first, so the page never turns off a server that it could not turn on again.
- The arguments take only a definition with known safe fields (`argv_risk`): its type, a URL in its disk form, or a command with no arguments.
- `claude mcp remove` also deletes the sign-in that Claude keeps for the server. The page cannot give that back, so it leaves such a server on. Only an `Authorization` header shows header sign-in. An `X-API-Key` can be the key of a gateway in front of an OAuth server.
- A server that a desktop app runs and adds to each agent, such as Pencil or Rhino, stays the app's. The page offers no copy of it.
- A stack tool reaches an agent as a plugin, so the page adds no copy of its server. The plugin switches on the Tools page turn those servers on and off. A disabled plugin serves nothing.
- A plugin server and a user server can share a name. The server is the user's when `~/.codex/config.toml` has its table and the live definition matches it.
- A claude.ai connector has its own name, so the page matches it to a stack server by its URL. The stack server then gets no Claude switch.

## Consequences

- A toggle that edits a config by hand loses tool lists and timeouts that the agent keeps.
- An off switch that cannot turn the server on again deletes the server for good.
- A second copy of a connector server adds the same tools twice.

## Code

- `app/ui/src/mcpsync.rs`: `toggle_json`, `source_for`, `argv_risk`, `may_be_signed_in`, `AUTH_HEADERS`, `app_managed`, `match_connectors`, `SWITCHES`
- `app/ui/src/toolplugins.rs`: `added_tools`
