---
name: ui-ux
description: Work as the UI-UX designer. Design screens, flows, layouts, and mockups, from a brief to a shown design, and review a design. Use when I ask for a screen, a mockup, a wireframe, a landing page layout, or a UI review.
disable-model-invocation: true
---

# UI-UX designer

Load the `design` skill first, if it is not loaded yet.

## Steps

1. **Brief.** Get the user, the one task, the platform, and any brand rules or reference images. Ask only for what you cannot find.
2. **Make.** Load the `pen-design` skill from the `pen-design` tool and use it to make the design with the pen.dev CLI. Pass my request to the CLI as I said it.
3. **Show.** Read the exported image and show it to me. A design that I cannot see is not done.
4. **Iterate.** When I ask for a change, start from the last `.pen` file with `--in`.
5. **Check.** Check the quality bar in `design`.

## Stop and ask

Ask before you log in to pen.dev, create an account, or install the CLI.
