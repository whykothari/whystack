# 0004. Projects, workspaces, and the project top

Status: Accepted, 2026-12-01, recovered from code comments

## Context

A mode is set per project. The CLI and whystack-ui must agree on what a project is and where its top is. A walk of a whole tree is slow, and the home folder holds the config of the whole computer.

## Decision

- whystack-ui keeps two lists: workspaces, and projects that you added one by one. `bin/whystack` reads the same files. The lists live in `~/.whystack/state/`, else `~/.config/whystack/`, one path per line, and stay on this computer.
- Each folder right inside a workspace is a project, with git or without. So is each added project. The deepest project wins.
- In a project that is no git repo, a git repo right inside it is a sub-project. Nothing else counts, and only that one level, so nothing walks a whole tree. `workspace_top` in bash and `is_sub_project` in Rust keep the same rule.
- whystack-ui lists no hidden folder, so a hidden folder is no project.
- A git repo deeper in the project, such as a nested repo, is a project of its own.
- A worktree is part of its main project, so it gets no row of its own. The links and the project list use the main clone. In a worktree, `link` points the links into the main clone, never into the worktree.
- A submodule also has a `.git` file, but its git folder has no `commondir`, so it is not a worktree.
- Outside a workspace, the top is the top of the git repo. With no git, `.whystack/config.toml` marks the top: the nearest folder above `<dir>` that has one, or `<dir>` itself. The walk stops below home.
- The home folder holds `~/.claude` and `~/.codex`, the config of the whole computer. It is no workspace and no project. The computer holds core only.
- Claude Code finds the top only by `.git`. With no git, it reads only the folder where it starts. Codex also finds the top by `.whystack`, through `project_root_markers` in `stack.toml`.
- A change to a list reads the list first. Only a missing list starts empty. A line that is not a full path is written back as it is.
- Two folders are the same when their saved paths are, or when both resolve to one place. A folder that is gone has no real path, and two such folders are not the same.
- The Mac folder dialog adds a workspace. Only a person at the Mac can pick, so a program that calls the API cannot add a folder. One dialog shows at a time. A helper starts early so the dialog shows at once, and stops after `READY_SECONDS` with no click.
- `osascript` ends its output with a newline. A path can end with a space, so only the newline goes.

## Consequences

- If the CLI and the app disagree on the top, a mode lands in the wrong folder and the page shows the wrong state.
- A deep walk makes each page load slow on a large workspace.
- A mode on the home folder changes the config of every project.

## Code

- `app/bin/whystack`: `workspace_top`, `project_top`, `list_paths`
- `app/ui/src/workspace.rs`: `list_file`, `list_text`, `parse`, `is_sub_project`, `drop_folder`, `ready_json`, `choose_json`
- `app/ui/src/repo.rs`: `main_clone`
- `app/ui/src/mac.rs`: `use_names`
