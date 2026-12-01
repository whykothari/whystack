# 0007. One lock for every writer of the stack

Status: Accepted, 2026-12-01, recovered from code comments

## Context

whystack-ui and the `whystack` command both write the stack and the marketplaces. whystack-ui also runs `whystack` as a child. A lock that a crashed process leaves behind must not block the next run.

## Decision

- The lock is an `flock` on a lock file in the stack root. The system lets go of it when the process ends, so no lock gets old. In bash, `python3` takes the lock on file descriptor 9, which the shell keeps open until it exits.
- Every writer of the stack takes it: each edit in whystack-ui, and each whystack command that writes, such as `whystack deps`.
- A new role, tool, or profile holds the lock for the whole request: the name checks, the folder, and both marketplaces.
- `whystack deps` after a role edit runs under the same lock, so nothing else writes the stack in between.
- whystack-ui sets `WHYSTACK_LOCKED=1` on a whystack child that runs while it holds the lock, so the child does not wait for its parent.
- Commands that change files, or that take seconds, run one at a time in whystack-ui. Each page still gets a full result.
- A command that only reads takes the lock of the process only. A stack that you cannot write still works.
- One lock covers the preview stamp check and the `whystack mode` run, so no other writer changes a file between them.

## Consequences

- A writer without the lock can interleave with `whystack deps` and leave the marketplaces out of step with the role configs.
- A child that waits for the lock of its parent hangs forever.

## Code

- `app/bin/whystack`: `stack_lock`
- `app/ui/src/repo.rs`: `RunLock`, `one_at_a_time`, `LOCK_FILE`
- `app/ui/src/edit.rs`: `stack_lock`
- `app/ui/src/mac.rs`: `use_json`
