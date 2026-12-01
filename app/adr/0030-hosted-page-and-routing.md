# 0030. The hosted page, export, and routes

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The same web files run in the local app and on a static hosted page. The hosted page has no server and no API. Old links must keep working.

## Decision

- `whystack-ui --export <folder>` writes the hosted page of the `main` branch. A static host runs no server, so the export writes its data to files.
- Only the export writes the link card, so the binary stays smaller. The hosted page ships the font, so the licence goes with it.
- The page runs at the root of the local server and under a folder on the hosted site, so every URL is relative.
- The hosted page has no API, so `auth.js` does nothing there.
- The tiles and pills read data that only the local app has. The hosted page does not load `manage.js` or `usagemodal.js`. The manage view imports them when it draws.
- The page shows local-only parts when `mode` answers, and the first-run setup when no repo is set.
- A bug report link has its fields filled in. The person reads it on GitHub before they send it. The link carries no command output, as output can name folders and values of this computer.
- Markup is a fixed string in the code, never data. Icons come from lucide.dev. `auth.js` keeps its own copy of the icons it needs, because it runs before the page.
- An area that the view does not have opens the view's first area, so an old link never shows a page that does not fit.
- `#/usage` opens the Usage modal over the open page, as in T3 Code. Closing it goes back. `#/usage/analytics/<provider>` is the older link to the skill counts, so it opens the Skills tab.
- Opening or closing Usage changes the hash but not the page under it, so its scroll and the opener stay.
- The sidebar keeps the owner's order. `home()` still uses the default order, so the first page never moves.
- With `--watch` the server gives a stamp that the page asks for each second, and the page reloads when the stamp changes.

## Consequences

- An absolute URL breaks the hosted page under its folder.
- Command output in a bug report link can leak folder names and values.

## Code

- `app/ui/src/main.rs`: `export`, `HOSTED_BRANCH`, `FILES`, `mode_json`
- `app/ui/web/hosted.js`: `feedbackHref`
- `app/ui/web/dom.js`: `getJson`, `badge`
- `app/ui/web/welcome.js`: `localParts`
- `app/ui/web/app.js`: `areaFor`, `usageRoute`
- `app/ui/web/auth.js`
