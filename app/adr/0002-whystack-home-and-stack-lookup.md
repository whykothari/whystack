# 0002. The whystack home and the stack lookup

Status: Accepted, 2026-12-01, recovered from code comments

## Context

Users get the app, the CLI, and a copy of the default stack in `~/.whystack`. Older setups kept the stack in a git clone. Both the CLI and whystack-ui must find the same stack. A stack is data that a user can get from someone else.

## Decision

- The stack is the user's whystack home: `$WHYSTACK_HOME`, else `~/.whystack`. It can be a folder or a link to one. Until a user has a home, the older places still work: the repo in `~/.config/whystack/repo`, else the clone of the script.
- Both commands use the real path (`pwd -P` in bash). Compare real paths through the parent, as the folder may not exist yet.
- whystack-ui ignores a relative `$WHYSTACK_HOME`, because an app has no fixed folder. `bin/whystack` refuses it.
- A home has `roles/` at its top. An old whystack clone at `~/.whystack` has `stack/roles`, or has `roles/` with `bin/whystack` next to it. Such a clone is not a home.
- In a home, machine files stay in `state/` and `projects/`. Its `.gitignore` keeps them out of git. A stack from somewhere else has no such lines, so git's own exclude file keeps them out.
- The home needs no git. A user who wants it on more computers makes it a git repo.
- The home marketplace has its own name, `whystack-home`. The name `whystack` is the upstream marketplace. `pack-default` renames each `<plugin>@whystack` to `<plugin>@whystack-home`.
- `whystack init` makes the home for the installer and for the first-run page, so both make the same home. `init --default` copies the default stack. `init --empty` makes a bare stack. `init --from` clones a git URL or links to a local folder.
- Clone beside the target folder first, so a clone that is not a stack leaves nothing behind.
- A git URL must be one that `git clone` takes as a URL, never as an option or a local path. With no terminal, git must fail at once and not wait for a password.
- A second install keeps the home that is there.
- The whystack command that the page runs comes from the app, never from the stack in use, because a stack is data. Order: `bin/whystack` of the build clone (for development), then `~/.local/bin/whystack`, then `whystack` on PATH.
- First run moves the state folder into the new home, so the page secret moves with it.

## Consequences

- If the CLI and the app find different stacks, edits go to one stack and links come from the other.
- If the app runs a command from the stack, a stack from someone else can run code on the computer.
- A user who has no home yet loses the older setup if the older lookups go away.

## Code

- `app/bin/whystack`: the `init` branch and the stack lookup at the top of the script
- `app/ui/src/setup.rs`: `whystack_home`, `in_home`, `load`, `cli`, `git_url`, `setup_json`
- `app/ui/src/mac.rs`: `state_dir`
- `app/release/pack-default`
- `app/ui/web/install.sh`
