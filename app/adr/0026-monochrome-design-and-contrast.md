# 0026. A monochrome design that meets WCAG contrast

Status: Accepted, 2026-12-01, recovered from code comments

## Context

whystack-ui uses one visual language in light and dark mode. Many people read it on small screens, with zoom, or without colour. The page must meet WCAG 2.2 AA.

## Decision

- The page is monochrome, with one amber tone for warnings only. Gray steps and weight show what matters, not colour.
- Amber shows only for a limit that is more than 60% used. A share bar stays neutral.
- Colour is never the only sign. A state other than connected also has a word. Each provider bar gets a fill and a pattern. Codex also gets stripes in the usage chart. Each bar names its counts for a screen reader.
- The amber of a warning is not a series colour.
- Body text keeps 4.5:1 (WCAG 1.4.3), faint text such as line numbers too. Dim text for an idle window fails this, so an idle window dims only its bar.
- Edges and controls keep 3:1 (WCAG 1.4.11). This covers inputs, the second button outline on dark, the keyboard selection fill, the scrollbar thumb, and the brand mark on dark. A selected nav item also gets a bar at the start, as its fill alone is under 3:1.
- Hover and pressed fills are see-through, so they show the same on the page, the sidebar, and a card. Every button fills on hover. `:where` keeps this rule weaker than any class.
- Three text levels, as in T3 Code: section titles 16/600, rows 14, notes 12 or 13 muted. Sentence case, no capitals.
- Inter for Windows and Linux, whose system fonts have no 500 or 600 weight. macOS keeps SF Pro and never loads the file. The font licence ships with the hosted page.
- A filled badge means one thing: something needs you. A good state is outlined. The muted row colour must not reach an accent badge.
- The banner surface is one flat tint and a thin border, with no fade and no shadow. In dark mode only the tag, the icon, and the main button carry the level.
- In dark mode the off button keeps a border, so it does not blend into the footer.
- `line-height: 1` keeps a digit in the middle of a circle.

## Consequences

- A second accent colour makes warnings hard to find.
- A colour-only state fails for colour-blind users and in high-contrast mode.

## Code

- `app/ui/web/app.css`: `:root` tokens, `.badge.accent`, `.nav-item.active`, `.notice`, `.signin button`
- `app/ui/web/manage.js`: `TONES`
- `app/ui/web/usagemodal.js`: `BAR_FILL`
- `app/ui/web/welcome.js`
- `app/ui/src/main.rs`: `FILES`
