# 0028. Keyboard, focus, and screen readers

Status: Accepted, 2026-12-01, recovered from code comments

## Context

Every action in whystack-ui must work with a keyboard, a screen reader, a voice command, and a touch screen. The page redraws often, and modals stack.

## Decision

- A busy or done button is off with `aria-disabled`, not `disabled`, so it keeps the keyboard focus during a save, a read, or a check.
- A redraw keeps the focus on the same control. The browser puts the focus back only on the same node, so a redrawn opener gets its twin on close (WCAG 2.4.3). A Retry that went away gives the focus to its row.
- The top modal holds the focus. Page order is no guide, because Go to opens over Usage but comes earlier.
- Esc closes the inspector, else goes up one page. In a text field, Esc stays with the field. Esc in a dialog, a question, or a list closes only that, and gives the focus back to its button.
- A press that starts and ends on a backdrop closes the dialog. A text selection that ends there does not.
- A key press on a file opens it and moves the focus into it, as Enter on a link does. A mouse click keeps the focus in the list.
- A heading that gets the focus after a page change shows no ring. Tab still starts from it.
- One status line lives for the life of a bar, so a screen reader hears the start and the result (WCAG 4.1.3). The status line must exist before its first change.
- A label that changes in place is not read, so the result is said too. A button that changes is not read either, so a hidden status line says it.
- An open modal makes the page inert, so a note shows in the top modal's own toast. The update dialog says its result itself.
- A list is not a live region, so the count comes from the status line.
- A read slower than half a second shows "Reading." and says it. A fast read shows and says nothing.
- A field error goes once the field has text, so a fixed field is not read as invalid.
- An accessible name starts with the visible words, so a voice command finds it (WCAG 2.5.3).
- Headings skip no level (WCAG 1.3.1). The tab title names the company (WCAG 2.4.2).
- Buttons and fields are at least 24 by 24 pixels (WCAG 2.5.8).
- A drag is never the only way (WCAG 2.5.7). The sidebar order also moves with Alt+Up and Alt+Down, and with "Move ... up" in Go to.
- The page runs its own drag, as the browser's link drag shows a ghost copy. A press becomes a drag only after the pointer moves a few pixels, so a click still opens the area. The click that ends a drag is stopped. The drag works on one axis only, so it is off in the 2-column Pages menu.
- With reduced motion, the check mark and the skeleton fade in place, and the banner does not move by itself. A fade stops after three times, under 5 seconds (WCAG 2.2.2).
- A save draws the page again, so the editor gets its focus back after.

## Consequences

- `disabled` drops the focus to the page body during a save.
- A change with no status line is silent to a screen reader user.

## Code

- `app/ui/web/dom.js`: `topModal`
- `app/ui/web/app.js`: `typing`, `layoutEntries`
- `app/ui/web/navorder.js`
- `app/ui/web/palette.js`
- `app/ui/web/check.js`, `app/ui/web/edit.js`, `app/ui/web/updaterun.js`, `app/ui/web/usagemodal.js`, `app/ui/web/projects.js`, `app/ui/web/sidefoot.js`
- `app/ui/web/app.css`: `button, select, a.button`
