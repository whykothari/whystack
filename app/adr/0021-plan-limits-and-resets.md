# 0021. Plan limits and resets come from each CLI

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The page shows plan limits, such as the 5-hour and weekly windows, and lets the user use a banked reset. A reset cannot be undone. The page must not read a token where a CLI can answer, and must not spend usage.

## Decision

- Ask each agent CLI for its limits, so the page never reads a token. No request sends a prompt or costs usage.
- Claude: send the `get_usage` control request in the stream-json mode that the Agent SDK uses. Stdin stays open, because a CLI in stream mode stops when its input ends.
- Codex writes its limits into the session log after each turn, so a new log needs no CLI start. A fresh read asks the CLI, as only the CLI lists the resets.
- Muse Code sends its limits only as a `usage/changed` event in a running session, so the page cannot ask for them without a prompt.
- A saved read newer than `MAX_AGE` is good enough, so a visit does not start a CLI each time. A failed read keeps the last good limits. Two reads at the same time must not both write the saved file.
- Each provider has its own card. The saved cards show at once, then each card changes when its provider answers, so Codex does not wait for Claude. `MAX_AGE` is 5 minutes.
- Codex reads and uses resets through `codex app-server`. The Claude CLI has no request for them. The page reads the Claude sign-in token on this computer and asks `api.anthropic.com`, as the CLI does. The token goes only there, over TLS. The page never saves or shows it.
- Show no count and no button without a next grant, as in T3 Code. List each grant with its end.
- Keep one request id for each account until the provider answers. A retry with no answer sends the same id, so the provider cannot use two resets for one click. The lock lets one reset run at a time.
- After a reset, read the limits again until a read works: at most 4 reads, 1, 2, and 4 seconds apart.
- The reset question shows in the card, not in the inspector, because the Usage modal makes everything outside it inert.
- The focus starts on Cancel, because a reset cannot be undone. Esc closes the question only, not the modal.

## Consequences

- A retry with a new id can spend two resets for one click.
- A limit read that sends a prompt costs the user usage on each visit.

## Code

- `app/ui/src/limits.rs`: `claude_windows`, `codex_from_log`, `read`, `SAVED`, `MAX_AGE`
- `app/ui/src/resets.rs`: `claude_resets`, `Failure`, `PENDING`
- `app/ui/web/manage.js`: `limitsSection`, `limitEntries`, `resetSection`, `cancelReset`
