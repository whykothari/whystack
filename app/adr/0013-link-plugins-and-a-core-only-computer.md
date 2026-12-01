# 0013. link installs plugins, and the computer holds core only

Status: Accepted, 2026-12-01, recovered from code comments

## Context

`whystack link` links skills and agent files, and installs each role and tool plugin in Claude and Codex. Both agents install a copy of a plugin. A role is picked per project, not per computer.

## Decision

- The computer holds core or nothing. A role is picked per project.
- A mode turns its plugins on in a project. On the computer they stay off.
- Both agents install a copy, so a plugin whose files changed since the last link installs again. The x bit is part of the hash, so a hook that becomes executable installs again.
- Each agent keeps its own hash. An agent that was missing at the last link still gets the new copy. An agent with no hash yet installs the plugin again once.
- A plugin that failed keeps its old hash, so the next link tries it again. So does each plugin of a skipped agent.
- `link` goes on with its other steps, then fails, so a caller such as `migrate` does not apply modes with missing plugins.
- `whystack mode` installs the missing plugins of the new mode, turned off on the computer, so only this project turns them on.
- whystack names each plugin `<plugin>@<marketplace>` for both agents, so the Claude and Codex marketplaces use one name.
- Codex has its own marketplace so that it does not list the Claude-only mods.
- `link` removes links that whystack made before but no longer wants, and broken links. It removes only links into a stack that whystack used: this one, `~/.config/whystack/repo`, the clone of the script, and the home. A skill link from your own collection stays.
- A link to an empty folder is fine.
- A broken link in a skill folder makes an agent fail to load skills, whoever made it, so the page reports it.
- A stack can leave out a file, such as the status line or the privacy guard. `link` then makes no link for it. A file of your own in that place is yours.

## Consequences

- A role linked to the computer loads its skills in every project.
- A shared hash for both agents skips the install in the agent that was missing.
- A link step that removes every link removes the user's own skills.

## Code

- `app/bin/whystack`: `cmd_link`, `plugin_hash`, `register_plugins`, `place`
- `app/ui/src/mac.rs`
