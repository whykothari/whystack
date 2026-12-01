# 0025. Project and stack file editors

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The page shows the agentic setup of each project and lets the user edit its files. It also edits stack files. A project can hold secret files and links that lead out of it.

## Decision

- The explorer never lists or reads a file name that can hold a secret, such as `.env.local`, `credentials.json`, or `auth.json`.
- A folder on the way can be a link. One that stays in the project is read, but not edited. One that leaves it is not followed, so the page shows nothing from outside the project.
- Only a path from the setup list reaches the disk. A writable path is a top file, a file in a setup folder, or a nested `AGENTS.md`, `CLAUDE.md`, or `GEMINI.md`. No part may be empty, `.` or `..`.
- The walks and the write check share `MAX_PARTS`, so the page can open each file that it makes.
- In a git repo, git lists nested agent files fast and skips ignored folders. A new ignored file would not show, so the page does not make it. A folder that is not a git repo gets a short walk.
- A nested file in a hidden folder outside the setup folders is left out of the walk, the git list, and the write check.
- A template fits only its own kind of file. Another kind starts empty. JSON starts as an empty object, because an empty file is not valid JSON.
- Each open or New file gets a number. A late reply for an older one is dropped.
- Typed text that is not saved stays by key. A save draws the page again, and the other editors keep their text.
- The server says if git has a committed copy. The default home has no git, so nothing keeps one.
- The stack screens read only the files they need. Of all other files under `roles/`, `tools/`, and `agents/`, they need only the name. The walk skips links, dot folders, and `node_modules`. git writes while it reads, so a second thread feeds stdin.
- The page names files from the stack folder. The marketplace files stay at the top of the repo.
- Group facts go in the group heading once. A group of one or two keeps its load badges.
- The search text lives outside the page, so Back to Skills keeps it.
- After the first check, the tool list also shows the servers outside the stack. Their link has `@` before the name, as no tool name can hold it.
- A plugin card is not one link, because it holds links to other plugins.

## Consequences

- An explorer that lists `.env` shows secrets on the screen.
- A file that the page makes but cannot list again looks lost to the user.

## Code

- `app/ui/src/workspace.rs`: `looks_secret`, `writable`, `hidden_nested`, `file_json`, `MAX_PARTS`
- `app/ui/src/repo.rs`: `walk`, `wanted`, `is_top`
- `app/ui/web/projects.js`: `USE_FILES`
- `app/ui/web/edit.js`: `editor`, `toolsArea`, `groupFacts`
- `app/ui/web/plugins.js`
