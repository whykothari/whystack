# 0029. Redraws keep state, late replies do not win, and storage can be off

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The page polls the server and redraws parts of itself. A reply can arrive after the person left the page or opened a newer panel. A redraw can drop a text selection, an open tip, or a click that lands between two polls. Browser storage can be blocked.

## Decision

- A late answer draws only while its page or panel is still open. A newer check wins. A read that ends after a modal closed has nothing to draw.
- A result goes only into the panel of its own run. A closed or newer panel stays as it is.
- Usage opens over the page and keeps it, so the page under Usage gets the new data.
- A list that did not change stays in place, so a text selection or a copy survives the poll.
- The running time of a job does not count as a change. It updates in place, so the buttons stay put and a click between two polls is not lost.
- An id comes from the item, so a redraw that changes nothing keeps the same markup and the open tip.
- Buttons move only when their order changes, so a focused button is not taken out and put back.
- The limit cards update themselves. A log read must not replace them, or the focused reset control goes away.
- A fresh read starts before the redraw, so the redraw shows it as running.
- Sections with one key share a check that runs, so a click to the next tool starts no second one.
- A sign-in works only for a server of the last check, so a saved result waits for the check that runs now.
- The check event goes out after `pending` is set, so a listener waits for this run.
- The check reads the working tree and the links. It runs in about two seconds, so the page runs it on load.
- A link to the page that is open changes no hash. The page sends `redraw` to draw itself again.
- Storage can be off, as in a private window. The nav order, panel widths, tab choice, and dismissed pill then last until the page reloads. Every storage read and write is in a `try` block.
- The sidebar order and the panel widths stay in this browser only. They are a preference, not stack config.

## Consequences

- A late reply that draws over a new page resets what the person is doing.
- A redraw on each poll loses a text selection and a focused button.

## Code

- `app/ui/web/manage.js`, `app/ui/web/usagemodal.js`, `app/ui/web/updaterun.js`, `app/ui/web/sidefoot.js`, `app/ui/web/check.js`
- `app/ui/web/navorder.js`, `app/ui/web/resize.js`
- `app/ui/web/app.js`
