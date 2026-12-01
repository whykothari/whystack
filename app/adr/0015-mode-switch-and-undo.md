# 0015. A mode switch keeps the old values and undoes only its own keys

Status: Accepted, 2026-12-01, recovered from code comments

## Context

`whystack mode` writes keys into files that the agents and whystack-ui also change. A switch can stop half way. The user must be able to undo a mode and get back exactly the keys that whystack changed.

## Decision

- whystack keeps the old value of each key that it writes. `unuse` puts back only those keys, and every other key stays.
- A clean switch: `unuse` takes out the keys of the old mode first. If the undo cannot finish, the old pick and its state stay for a retry.
- Check each file first, so a file that whystack cannot read or edit changes nothing. A file that whystack cannot read stops the switch before it asks a question.
- Read the new mode first, so a mode that fails leaves the old one in place.
- The mode name goes into the project file first, so a switch that stops half way can still be undone with `whystack mode none`.
- The `--mcp-off` list replaces the list of the file, as a project list replaces a role list. It goes in the project file, so the next switch keeps it. whystack writes it only after each check.
- The state folder names its project in `dir`. Another project there is a bug, so stop before an undo goes wrong.
- The project state folder is the path with each `/` as `-`, as in `~/.claude/projects`. A checksum of the path follows, since `/a/b-c` and `/a-b/c` give the same name.
- whystack later removes only the servers that it added. A server of the same name that was there already stays the user's.
- A server that the new mode adds with the same definition stays, so Claude keeps its sign-in.
- For Claude (`.claude.json`), Copilot CLI, and Cursor, whystack notes each name that it adds to the off list. `unuse` takes out only those.
- Codex merges the project file over `~/.codex/config.toml`, so `enabled = false` alone turns a user server off. A table with no server stops Codex, so only a known name gets one.
- Claude and whystack-ui also write `settings.local.json`, so set our keys in it and keep their old values for `unuse`.
- Claude keeps local MCP servers under the folder where a session starts. A session in a subfolder gets none of them.
- The sandbox allows the domains of the stack, core, the role, the sub-role, and the project. These lists add up before the merge where a sub-role list replaces a role list.
- whystack hides nothing, so it writes a file whether git tracks it or not.
- A file with only the comment that whystack writes goes away on undo. A file with other comments is the user's, so it stays.
- The undo removes MCP servers first. A server that Claude does not take out stays in the list, and the settings and the state stay for a retry. Only a readable `.claude.json` without the server shows that it is gone.
- A dry run writes to copies. The first call copies the real file, and the run reads the real content. A dry run checks the deepest real folder that exists. It runs the same `claude` commands on the copy, so it fails where a real run fails.
- A switch tells the user to start a new session and never reloads one.

## Consequences

- An undo that resets whole files deletes keys that the user or an agent wrote after the switch.
- A switch that writes before it checks leaves a project with half of two modes.
- Removing a server by name alone can delete a server that the user added.

## Code

- `app/bin/whystack`: `cmd_mode`, `run_mode`, `unuse`, `undo_ready`, `project_state`, `project_file`, `set_mcp_off`, `set_mode`, `claude_off`, `copilot_off`, `cursor_off`, `claude_add`, `at`, `dry_report`, `keep_old`
- `app/ui/src/mac.rs`: `use_json`
