# 0003. whystack migrate moves the older setup into a home

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The older setup kept the stack in a clone and the machine files in `~/.local/state/whystack`. Older versions also kept project domains in `.agents/stack.toml`, set a mode in the folder where they ran, and hid agent files from git. `whystack migrate` must move all of this, and it can stop half way.

## Decision

- An installed whystack copies the default stack of its release. A clone packs its own `stack/`, but only files that git tracks.
- A stack repo of its own has `roles/` at its top. The home links to it, so its git stays as it is.
- Each project state goes to `projects/`, under its path with each `/` as `-`. An older state folder has no `dir` file, so the path comes from its name, with each `_` as `/`.
- The changelog, the backups, and the page JSON files go to `state/`. The plugin hashes and the sync files go to `state/old`. A file that `state/` has already goes to `state/old`, except the changelog, which adds up.
- Write the project to the pending file before the move, so a migrate that stops still applies its mode next time.
- A marker stays until `link` works, so a migrate that stops runs `link` again next time.
- Project domains in `.agents/stack.toml` go into `.whystack/config.toml`. Only `whystack migrate` reads the old file, after it asks.
- A mode now goes at the top of the repo. whystack undoes the old mode in the subfolder only after the new one works. Until then the state stays for a retry.
- migrate approves a file only when the file was new, or approved already. It never approves keys that someone else wrote.
- migrate approves no other file and changes no trust choice. When `mode` needs an approval, the project stays pending. The user runs `whystack mode --yes`, then `whystack migrate` again.
- `unhide`: an older whystack hid the agent files from git. Now git sees them, and the user decides. The user can have added the same line, so whystack only tells, and changes nothing.

## Consequences

- A migrate that does not record progress first leaves projects with no mode after a crash.
- A migrate that approves files it did not write lets keys from someone else run without a question.

## Code

- `app/bin/whystack`: `cmd_migrate`, `unhide`, `approve`
