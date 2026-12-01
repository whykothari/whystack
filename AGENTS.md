# whystack

This repository is my agentic setup. `stack/` holds the stack: roles, tools, skills, agent config, and Claude Code mods. `app/` holds the programs that manage a stack: the `whystack` CLI and whystack-ui. The README shows how the parts fit.

## Rules

- The repository is private, but keep it safe to make public. Put no secrets, tokens, private emails, device paths, or private business data in it. Secrets go in the macOS Keychain.
- Keep whystack standalone. It must not read, call, or name my other repos. A setup repo may call whystack, never the reverse.
- Edit agent files here. On a Mac with the clone setup, with no `~/.whystack`, the Mac links to the agent files and the core skills here, so an edit to them is live at once. Claude and Codex install a copy of each role and tool plugin, so run `app/bin/whystack link` after an edit to one. On a Mac with a whystack home, the links go to the home, which is a copy. An edit here reaches that Mac only when you copy it into the home by hand. Keep the clone setup for development, and never call an edit here live on a Mac with a home.
- Keep `app/` and `stack/` apart. `app/` must work with any stack repo of the same shape. A stack repo of its own keeps `roles/`, `tools/`, and `agents/` at its top.
- A role is a folder in `stack/roles/`: `skills/`, `config/`, `plugin.json`, and `mcp.json`. Put a new skill in the role that uses it, or in `core` when every role uses it. Ask me before you add a role.
- A tool is a folder in `stack/tools/` for one outside program or service, such as a CLI, an app, or an MCP server: `skills/`, `plugin.json`, and `mcp.json`. A role uses a tool when `inherit` in its `config/<role>.toml` lists the tool. `whystack deps` writes that list as the role's `dependencies` in the Claude marketplace. Role skills name a tool skill. They never link into `stack/tools/`, because a plugin cannot read files outside its folder.
- A mode is a role or a sub-role. `whystack mode` picks it per project, in `.whystack/config.toml` at the top of the project. In a workspace, each folder right inside it is a project, with git or without, and in a project that is no git repo, a git repo right inside it is a sub-project. Nothing else makes a sub-project, and only that one level counts. A project that I add one by one in whystack-ui is a project too, with the same sub-project rule. Elsewhere, the top is the top of the git repo, else the nearest folder with that file. The computer holds core only: never link a role to it. whystack hides no project file from git. A switch tells me to start a new session and never reloads one.
- Users get the app, the CLI, and a copy of the default stack in `~/.whystack`, which has no git. Keep each command working in such a home, and keep `whystack migrate` working for the older setup with a clone.
- Each role and sub-role has `config/<name>.toml`. A sub-role file overrides its role file. Lists replace, except `inherit`, which adds up and follows chains.
- Skills follow the Agent Skills format. Each skill folder stands alone, because `npx skills add` copies one folder.
- Role skills load by themselves. A core skill loads by itself only when most tasks need it, such as unslop. humanizer also loads by itself, but only for outbound text. Other core skills, sub-role skills, and task skills load only when I call them: set `disable-model-invocation: true` in `SKILL.md` and `allow_implicit_invocation: false` in `agents/openai.yaml`. A role skill reads its sub-role skills from the folders next to it.
- Put only keys that I chose in `stack/agents/stack.toml`. A key that more than one harness has goes in a generic section. A key that only one harness has goes in `[claude]` or `[codex]`. Never add machine state such as permissions, project paths, or env. The `[privacy]` flags are the one env exception.
- whystack-ui gets its data only from provider folders, provider CLIs and APIs, and `~/.agents`. Provider folders are folders such as `~/.claude`, `~/.codex`, and the settings folders of the agent apps. These exceptions are cleared:
  - the LiteLLM price list, the ACP registry, and the public MCP registry
  - Homebrew, npm, PATH, `/Applications`, and the Claude login in the Keychain, but only for installed agents
  - git on the stack and on project folders, and the files that whystack keeps for itself
  Ask me before you add a source that is not in this list. An MCP server inside an app, such as Pencil or Rhino, stays app-managed. The app adds it to each agent, and whystack reads it from the agent config.
- Keep `app/bin/whystack` compatible with the bash 3.2 that macOS ships.
- `app/ui/` is whystack-ui. Its dev server can use any dev tool. The local app and the hosted page stay lean: Rust std, plus only the crates that I approve. `app/ui/DEPENDENCIES.md` lists each crate and outside program of the app with its metrics. Add a row there, and ask me, before you add a crate.
- Write no code comments in `app/`. A hack gets an issue, not a comment. `app/tests/comments.sh` holds each file to its comment count in `app/tests/comments-baseline.txt`, and the count only goes down.
- After a change, run `app/bin/whystack check`. After a change to `app/bin/whystack`, also run `app/tests/cli.sh`. After a change in `app/`, also run `app/tests/comments.sh`. After a change to a mod, also run `claude plugin test stack/mods/<mod>`.
- Before a merge, run `cargo test` and `cargo deny check` in `app/ui`. CI skips its checks on pull requests while CI credits are low.
