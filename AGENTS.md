# whystack

This repository holds the programs that manage my agentic setup: the `whystack` CLI and whystack-ui, in `app/`. The stack itself is the repo whykothari/whystack-default, cloned into `stack/`. Its rules are in `stack/AGENTS.md`. Read them before you edit the stack. The README shows how the parts fit.

## Rules

- The repository is private, but keep it safe to make public. Put no secrets, tokens, private emails, device paths, or private business data in it. Secrets go in the macOS Keychain.
- Keep whystack standalone. It may name and clone only its stack repo, whykothari/whystack-default. It must not read, call, or name my other repos. A setup repo may call whystack, never the reverse.
- Edit the stack in stack/, a clone of whystack-default that this repo ignores. Commit and push stack changes from inside stack/. On a Mac whose ~/.whystack/stack is a different clone, an edit here is not live until that clone pulls it. After an edit to a role or tool plugin, run app/bin/whystack link.
- app/ must work with any stack repo of the same shape: roles/, tools/, agents/, skills-registry/, mcp-registry/, and both marketplaces at its top. whystack finds the stack in stack/ of this clone, else in ~/.whystack/stack.
- A mode is a role or a sub-role. `whystack mode` picks it per project, in `.whystack/config.toml` at the top of the project. In a workspace, each folder right inside it is a project, with git or without, and in a project that is no git repo, a git repo right inside it is a sub-project. Nothing else makes a sub-project, and only that one level counts. A project that I add one by one in whystack-ui is a project too, with the same sub-project rule. A linked git worktree is no project. It is a worktree, a child of its project, the main checkout. It can have its own mode, and `whystack mode` in it changes only the worktree. "none" in it gives back the default settings of the project. A switch in the main checkout does not change its worktrees. When a worktree folder is gone, whystack removes the record of the worktree and the agent entries that it added for that path. Elsewhere, the top is the top of the git repo, else the nearest folder with that file. The computer holds core only: never link a role to it. whystack hides no project file from git. A switch tells me to start a new session and never reloads one.
- Users get the app and the CLI. Onboarding puts a stack in ~/.whystack/stack: their own stack or whystack-default, cloned from GitHub. Machine files stay in ~/.whystack/state and ~/.whystack/projects. Keep each command working in such a home.
- whystack-ui gets its data only from provider folders, provider CLIs and APIs, and `~/.agents`. Provider folders are folders such as `~/.claude`, `~/.codex`, and the settings folders of the agent apps. These exceptions are cleared:
  - the LiteLLM price list, the ACP registry, and the public MCP registry
  - Homebrew, npm, PATH, `/Applications`, and the Claude login in the Keychain, but only for installed agents
  - git on the stack and on project folders, and the files that whystack keeps for itself
  Ask me before you add a source that is not in this list. An MCP server inside an app, such as Pencil or Rhino, stays app-managed. The app adds it to each agent, and whystack reads it from the agent config.
- Keep `app/bin/whystack` compatible with the bash 3.2 that macOS ships.
- `app/ui/` is whystack-ui. Its dev server can use any dev tool. The local app and the hosted page stay lean: Rust std, plus only the crates that I approve. `app/ui/DEPENDENCIES.md` lists each crate and outside program of the app with its metrics. Add a row there, and ask me, before you add a crate.
- Write no code comments in `app/`. A hack gets an issue, not a comment. `app/tests/comments.sh` holds each file to its comment count in `app/tests/comments-baseline.txt`, and the count only goes down.
- After a change, run `app/bin/whystack check`. After a change to `app/bin/whystack`, also run `app/tests/cli.sh`. After a change in `app/`, also run `app/tests/comments.sh`. After a change to the stack, follow the checks in `stack/AGENTS.md`.
- Before a merge, run `cargo test` and `cargo deny check` in `app/ui`. CI skips its checks on pull requests while CI credits are low.
