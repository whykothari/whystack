# 0012. whystack asks only connected agents, and tells changes as notices

Status: Accepted, 2026-12-01, recovered from code comments

## Context

whystack can ask an agent CLI for its MCP servers or its limits. A user may have an agent installed that they do not want whystack to touch. Agents come and go, and sign-ins expire.

## Decision

- whystack asks an agent only when you connected it, and the last providers read found it installed and signed in.
- An agent with a sign-in check (Claude, Codex, Grok) counts only when the check says signed in, so a failed check pauses it. The providers read keeps one good result over one failure, so one slow check does not pause it. An agent with no sign-in check counts when it is installed.
- The list is machine state, so it lives in the state folder.
- Each providers read compares the found agents with the read before. A change becomes a notice, and the notice stays until you act on it.
- The first read after the update keeps only the agents that are signed in. One notice says so. This applies to a computer that used whystack before. An agent with no sign-in check starts as not used, with a notice that asks you to connect it.
- Before the first setup there is no stack and no list, so the read waits. The setup page saves the first list.
- The notice carousel shows changes in order of need: a failed check to fix, then a choice, then a change, then news. In each level the newest goes first. Your own action in whystack makes no notice.
- One banner shows at a time, and it moves to the next after a few seconds.
- A signed-out browser shows only the sign-in note. The agent notices hide, since their buttons would fail.

## Consequences

- An agent that whystack asks without consent can start a sign-in or spend usage the user did not expect.
- A notice that goes away by itself hides a change that the user must act on.

## Code

- `app/ui/src/connected.rs`: `found_ids`, `after_read`, `moved_from`
- `app/ui/web/notices.js`
- `app/ui/web/auth.js`
- `app/ui/web/manage.js`: `connectRow`
