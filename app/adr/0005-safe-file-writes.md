# 0005. Safe file writes: one step, closed modes, no links

Status: Accepted, 2026-12-01, recovered from code comments

## Context

whystack writes agent configs, stack files, and project files. An agent config can hold credentials. A symbolic link in a repo can point outside it, such as `.codex` to `~/.codex`. A write can fail half way.

## Decision

- Save a file in one step: write a temp file next to it, then rename it over the old file. A failed write leaves the old file whole. Each temp name is unique, so two saves at once do not collide.
- The temp file is closed to others from its creation, before any text is in it. It has the target mode, or 0600 until it gets the mode of the old file.
- The umask can take bits away from the mode at create, so the mode is set again after the create.
- A rewrite never makes a 0600 file readable to others. A new agent config can get a token, so only the owner can read it. An old config keeps its mode.
- `new_file` takes out a link at `<file>.new`, and `noclobber` stops the write when a file or a link came back there. The write never goes outside the stack.
- A link, a FIFO, or an old lock folder at the target stops the write. `exec` on it can block or fail.
- Read only a plain file: a pipe in its place would stop each request.
- `no_links` stops `whystack mode` when a file or folder that it writes in the repo is a link. A link could point outside the repo, so a write there would change another config.
- whystack-ui refuses a path when any part below the root is a link: a folder such as `agents/`, a role's `skills/`, or the file itself. Parts that do not exist yet are fine.
- A tool setting in a linked `.claude` or `.codex`, or a linked file, is refused, as the project file editor does.
- A path from the page must stay in `roles/`, `tools/`, or `agents/`, and no part may be empty, `.` or `..`.
- The page shows a path from the repo root or as `~/...`, so it holds no user name.

## Consequences

- A plain `write` can leave half a config after a crash, and the agent cannot start.
- A temp file with the default mode shows a token to other accounts for a short time.
- A write through a link can change `~/.codex/config.toml` or a file in another repo.

## Code

- `app/ui/src/atomic.rs`: `write`, `temp_for`
- `app/bin/whystack`: `new_file`, `no_links`, `stack_lock`
- `app/ui/src/edit.rs`: `stack_path`, `no_links`, `in_repo`
- `app/ui/src/workspace.rs`: `no_links_between`, `writable`
- `app/ui/src/repo.rs`: `is_plain_file`
- `app/ui/src/toolplugins.rs`: `edit_toml`
- `app/ui/src/setup.rs`: `short`
