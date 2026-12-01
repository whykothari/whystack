# 0027. Layout: only main scrolls, and narrow windows reflow

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The page has a sidebar, a main area, and an inspector, as in VS Code. It must work at 320px wide, at 400% zoom, and with large browser text.

## Decision

- The page itself never scrolls. Only main scrolls. Use `overflow: clip`, not `hidden`, because a focus move can scroll a hidden box and shift the status bar off screen.
- Sizes are in rem, so the text grows with the browser text size (WCAG 1.4.4). Each part can wrap, so no text is cut at 320px wide (WCAG 1.4.10).
- At 320px wide or 400% zoom: one column, and nothing scrolls sideways.
- A narrow window keeps the sidebar and scrolls main sideways, so the content never gets too narrow to read.
- The inspector takes its room from main. Under 960px it floats over main, and under 720px over the sidebar too. What it covers is inert.
- A main too narrow for the banner on one line, such as beside the inspector, hides the banner. It comes back when main is wide again.
- main is the container, so a list stacks when main is narrow, whatever the width of the sidebar and the window. The list width decides the layout of its rows.
- The usage tiles stay in one row. A medium page hides Top models, and a small page hides Cost too. A subgrid keeps the bodies of all tiles on one middle.
- At most 5 roles and 10 lane rows show on the welcome page. Each role shows the same number of sub-roles, at least one, and a `+N more` pill.
- The tabs come first, and idle filters keep their space on every tab, so the tabs never move. `visibility: hidden` also takes them out of the tab order.
- A diff row off screen skips layout (`content-visibility`), so a diff of thousands of lines stays fast. A long line wraps, so the diff never scrolls sideways.
- A list that clips its content puts the focus ring inside the row.
- A small share keeps 3px, so a share with use never disappears.
- A fill grows by a clip, not by its width, so it moves in fractions of a pixel.
- On a narrow screen the top bar can wrap, so the update list opens below the measured bottom of the button.
- A display rule on a class must not show an element that the page hides. An empty search count takes no space, but stays in the page for its status role.
- Close comes before the tabs in the keyboard order, but sits at the end of the row on a wide screen.

## Consequences

- A page that scrolls as a whole loses the sidebar and the status bar.
- Fixed pixel sizes break at large browser text and fail WCAG 1.4.4.

## Code

- `app/ui/web/app.css`: `html, body`, `.split`, `.tiles`, `.diff`, `.editor`, `.notice-viewport`
- `app/ui/web/dom.js`: `floating`
- `app/ui/web/welcome.js`: `MAX_ROLES`
- `app/ui/web/sidefoot.js`
