# 0019. The update dialog acts only on what you saw

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The Update button opens a dialog at once, checks under it, and asks first, as in T3 Code. The list can change under a press, and a poll redraws the dialog every 2 seconds. A stray key or tap must never install.

## Decision

- After Update, the button shows the run, such as "Updating 1 of 3". A click on it lists each item. An Update during a run adds to the run.
- Update runs only the list that you saw. A list that changed during the press does not install.
- Only a press that began on an enabled button can install. A press that began while Update was off does not install, even if the check ends before the release.
- A press that gives no click (a drag off the button, Space then Tab) is cleared by the next press anywhere else. No timer clears it, because a touch screen can send the click of a real press later.
- A held Enter repeats. Only a new press starts a check or an update.
- An old list checks again first, so Update never runs on old targets. The focus stays on Update.
- Cancel takes the focus first when the dialog opens, so a stray Enter does not change the computer.
- A queued item is one quiet button that says Queued. A hover or the focus turns it into Cancel. A touch screen has no hover, so the first tap shows Cancel and a second tap cancels. A redraw arms the new button again, and only a tap on a button still on the page disarms it.
- Cancel shows only after the server says that the item waits. Before that, the item can start at once.
- A cancel on this page ends the item at once, so a late poll does not bring it back.
- An item that ended can run again from another tab, so the new job replaces the old result.
- The toast names only the items of this pass, so a Retry does not list earlier results again.
- The error line is the last `error` or `fatal` line of the installer output, else its last line. A footer such as "See the log for details" comes after the error.
- The browser's own fetch error names no cause, so the line says which program did not answer.
- A version that this check could not read keeps the one that the last check read, as "Last known". The match uses the ID and the path, so a reused ID does not give the version of another app.
- One key per set of updates, so a new version shows the pill again after a dismiss.
- The dialog opens at once with the last list. A startup read that is still open hands its list over when it arrives.
- One check runs at a time. A click joins the check that runs, or waits for it and checks again.
- The first draw comes before the dialog opens, so it never opens with no title.

## Consequences

- Without the press guards, a held key or a late click installs a list that the person did not read.
- Without a re-arm on redraw, a poll undoes the first tap on a touch screen.

## Code

- `app/ui/web/updaterun.js`: `lastLine`, `track`, `cancelItem`, `copyOutput`
- `app/ui/web/sidefoot.js`
