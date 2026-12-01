# 0017. Apply shows a diff first and makes only that change

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The Apply page runs `whystack mode` for a project. The person must see what changes before it changes, and see what changed after. Another program can change a file between the preview and the run.

## Decision

- Next changes nothing: it runs the check. Only Apply runs `whystack mode`.
- A preview compares the files now with the output of `whystack mode --dry-run`. The dry run prints one JSON line `{path, text}` for each file that it would change. The dry run writes nothing.
- Apply sends the stamp of the last preview. Apply runs only when it makes the change that the preview showed. The result says `"differs": true` when another program changed a file during the run.
- Before a run the app reads each file that `whystack mode` can write, and reads them again after. The project page shows the last diff.
- The app keeps diffs in memory only, so a restart clears them.
- A file in home gets no context lines, so its diff shows only the lines that whystack wrote.
- The diff uses the longest run of common lines. Common lines at the start and the end stay out of the table. A small change in a long file then costs only the lines that differ.
- The Apply page shows a rough count of the tokens that a mode adds to each new session, at 4 bytes a token. It has three parts: role skill names and descriptions, each tool, and the tool names of each other MCP server. A skill body loads only when used. Most agents put only tool names in a new session; Gemini CLI and OpenCode load the full lists. Core skills and servers outside the stack are in every mode, so they are not counted. A server has sizes only after a Codex check started it.
- A folder for the shell goes in quotes after the `~/`, so the shell still reads the home.
- Above `MAX_CELLS` the line match takes too long, so the diff shows all old lines out and all new lines in.
- The diff never shows an env value or a header.
- The Done page shows only `whystack: warning:` lines, as the person must act on them. A plugin that did not install shows too.
- A failure that the person cannot fix shows one message, with Try again and a bug report. The output can name folders and values of this computer, so it stays out of the report link.
- While Apply runs, the bar takes no click, so the run cannot lose its page.
- `whystack mode` writes the project files, so it can overwrite an edit in the file editor.

## Consequences

- An Apply without the stamp check can make a change that the person never saw.
- A diff with secrets puts a token on the screen and in screenshots.

## Code

- `app/ui/src/modediff.rs`: `record`, `preview`, `ops`, `CONTEXT`, `hide_in_text`
- `app/ui/src/mac.rs`: `use_json`
- `app/bin/whystack`: `dry_report`
- `app/ui/web/pickmode.js`: `warnings`, `broke`, `useBody`, `shellDir`
- `app/ui/web/projects.js`: `previewStamp`
- `app/ui/web/hosted.js`: `feedbackHref`
