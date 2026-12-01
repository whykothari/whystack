# 0023. Outside sources and provider CLIs

Status: Accepted, 2026-12-01, recovered from code comments

## Context

AGENTS.md lists the sources that whystack-ui may read: provider folders, provider CLIs and APIs, `~/.agents`, and a short list of cleared outside sources. A CLI output can hold a key or a sign-in link.

## Decision

- The page reads PATH for installed agent CLIs only, and nothing else. The CLI names are tried in order, and the first match wins. An editor app can also hold its CLI in the bundle.
- Each `--version` call can take a second, so all providers run at the same time.
- A reader thread per pipe keeps it empty, so a long output cannot stop the child.
- Ask the CLI whether you are signed in. Only Claude and Codex have a status command that the page checked. Keep only the sign-in method, because a status line can end with part of an API key.
- Muse Code has no sign-in check that the page can run, as it serves its saved models when you are signed out.
- A sign-in starts in the background. The CLI opens the browser and waits. Its output stays out of the page, because it can hold the sign-in link. A CLI that needs a terminal fails, and the page shows the command to run. The page stops a sign-in after `LOGIN_LIMIT`.
- A sign-out deletes the saved sign-in of the CLI, so the page asks first. Only CLIs whose sign-in the page checks get a sign-out.
- Jobs live only in the process, so they are added after the save. The page still shows the new read when the save fails, and says why.
- The ACP registry is the public list of agents that speak the Agent Client Protocol. The page only reads it and installs nothing from it. A saved copy is good for `MAX_AGE`. The page links only to https pages, so an entry cannot give it a script link.
- All HTTPS calls go through `ureq` with `rustls`.

## Consequences

- A read of a new source breaks the AGENTS.md rule and needs the owner's yes.
- A status line on the page can show part of an API key.

## Code

- `app/ui/src/providers.rs`: `auth`, `login_json`, `logout_json`, `logout_args`, `LOGIN_LIMIT`
- `app/ui/src/mac.rs`: `TOOLS`
- `app/ui/src/acp.rs`: `https`, `MAX_AGE`
- `app/ui/src/web.rs`
- `app/ui/web/manage.js`: `installButton`
