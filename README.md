<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/repository/readme-header-dark.svg">
    <img alt="whystack" src="assets/brand/repository/readme-header-light.svg" width="400">
  </picture>
</h1>

whystack groups skills, plugins, and agent settings into roles. Link core on your computer and choose a role for each project.

Your stack lives in `~/.whystack/stack`. This repo holds the programs that manage it.

- `crates/`, `plugins/`, and `bin/` manage a stack: the `whystack` command, whystack-ui (a local page), and whystack-mcp (the server for agents). They work with any stack repo of the same shape.
- `assets/brand/` is the brand kit: the mark, logos, app icons, and colors. whystack-ui and this README take their icons and logos from it.
- [whystack-registry](https://github.com/whykothari/whystack-registry) supplies the starter roles and the items in the `whystack` registry. For development, clone it into `registry/` here. Git ignores that folder.

```mermaid
flowchart LR
  subgraph repo["whystack repo"]
    subgraph app["crates/ and plugins/"]
      cli["crates/cli (whystack)"]
      mcp["crates/mcp (whystack-mcp)"]
      plugin["plugins/whystack (whystack plugin)"]
      ui["crates/ui (whystack-ui)"]
    end
  end
  shops["Registries"] -- "install" --> stack
  subgraph stack["Your stack<br/>~/.whystack/stack"]
    lock["whystack.lock"]
    roles["roles/<br/>core, design,<br/>engineering, marketing"]
    tools["plugins/"]
    skills["skills/"]
    hooks["hooks/"]
    styles["output-styles/"]
    agents["agents/<br/>AGENTS.md, stack.toml"]
    mods["mods/"]
    market[".claude-plugin/ .agents/<br/>marketplaces"]
  end
  app -- "manages" --> stack
  cli -- "whystack link" --> mac["This computer<br/>~/.agents  ~/.claude  ~/.codex"]
  cli -- "whystack mode engineering" --> project["A project<br/>.whystack/config.toml and agent files"]
```

## Get started

| You want to | Do this |
| --- | --- |
| Use the skills or plugins without whystack | See the [whystack-registry README](https://github.com/whykothari/whystack-registry#get-started). |
| Link core into your computer | Run `whystack link`. The computer gets core only. Pick a mode per project with `whystack mode <name> <folder>`. |
| See and manage the stack in a page | Run `whystack ui`. See [whystack-ui](#whystack-ui). |
| Set up a stack | Run `whystack init` or open `whystack ui`. See [A stack of your own](#a-stack-of-your-own). |

`whystack link` adds your stack as a marketplace in Claude Code and Codex. It installs role, tool, and hook plugins with each plugin off. `whystack mode` turns on the role and its `inherit` list for one project. Leave the core plugin off. The computer already links its skills.

## Harness compatibility

Muse Code gets the MCP servers of a mode only. For the other agents:

| Agent | Skills and rules | Plugins | MCP servers | Hooks | Mode per project | Usage |
| --- | --- | --- | --- | --- | --- | --- |
| Claude Code | Yes | Yes | Yes | Yes | Yes | Tokens and limits |
| Codex | Yes | Yes | Yes | Yes | Yes | Tokens and limits |
| Antigravity | Yes | Yes | Yes | Yes | Yes | Tokens and limits |
| GitHub Copilot | Yes | Yes | Yes | Yes | Yes | Tokens |
| VS Code | Yes, shared with Copilot | Shared with Copilot | Yes | Shared with Copilot | Yes | No log on this computer |
| Cursor | Skills only | Yes | Yes | Yes | Yes | No log on this computer |
| Grok Build | Yes | Yes | Yes | Yes | Yes | Tokens |
| OpenCode | Yes | It runs no such plugins | Yes | It has no command hooks | Yes | Tokens |
| Pi | Yes | It runs no such plugins | Yes | It has no command hooks | Yes | Tokens |

Output styles and mods work in Claude Code only. In a project, a mode turns on plugins in Claude Code and Codex. The other agents get the skills and MCP servers of the mode, not its hooks. Limits of single agents:

- Cursor and VS Code have no project setting that turns off an MCP server. On this computer, whystack turns a server off by taking its entry out of the settings file, and it keeps a copy to turn it on again. Cursor has no setting that turns off a skill either.
- An MCP server that is off on this computer in Antigravity, Grok Build, or OpenCode stays off in every project.
- Antigravity cannot read a secret from the environment, so a mode leaves out a server that needs one.
- Grok Build, Pi, and GitHub Copilot read project files only after you trust the folder in the agent.
- A project with an `opencode.jsonc` file gets no mode in OpenCode, because whystack cannot keep its comments.

## Use a role

| Where | Do this |
| --- | --- |
| Any session | Ask in plain words, or call a sub-role with a task: `/copywriter headline` in Claude, `$copywriter headline` in Codex. |
| A project | In the project folder, run `whystack mode software-engineer`, then start a new session there. |
| A project, from Claude | Run `/mode software-engineer` in a session. The whystack-mod plugin adds `/mode`. It runs `whystack mode` in the folder of the session. `/mode` alone shows the mode. |
| A project, from the page | Open the project in whystack-ui and pick a mode. |
| Stop | `whystack mode none` |

Each role is a group of modes: `roles/<role>/<role>/` is the mode of the role, and `roles/<role>/<sub-role>/` is a sub-role. Each mode folder holds `<mode>.toml`, `plugin.json`, and a skill of the same name, and it is a plugin of its own. A sub-role holds its whole lists and inherits nothing from its role. Sync with role in whystack-ui copies the changes that you pick, and a save on the role offers the same change to its sub-roles. `whystack mode` merges core, the mode file, and the project's `.whystack/config.toml` into `.claude/settings.local.json`, `.codex/config.toml`, and the project files of each other connected agent, at the top folder of the project. That is the top of the git repo. A folder with no git can get a mode too. In a workspace of whystack-ui, each folder right inside the workspace is a project, with git or without. A project that is no git repo can hold sub-projects: each git repo right inside it. Nothing else makes a sub-project, and only that one level counts. A git repo deeper down is no project. A linked git worktree is a worktree of its project: it can have its own mode, and "none" in it gives back the default settings of the project. Outside a workspace, the top is the top of the git repo, else the nearest folder with `.whystack/config.toml`, else the folder itself. The home folder gets no mode, as it holds the config of the whole computer. The project wins. Lists replace, except `inherit` and `skills`, which add up. `.whystack/config.toml` holds the mode pick and the project's own changes. whystack hides none of these files from git: you decide what to commit. A switch takes out the keys of the old mode and keeps your own. Start a new agent session after a switch. Codex finds the top of a project by `.git`, and by `.whystack` too when you add it to `project_root_markers` in `~/.codex/config.toml`. Claude Code finds it by `.git` only and has no such key. So in a project with no git, start Claude in the top folder itself: a Claude session in a subfolder gets no mode. The Claude status line shows the mode of the project, and an arrow to a pick in `.whystack/config.toml` that is not applied yet. In a subfolder of a project with no git, it says that the mode is not loaded. `claude --settings <top>/.claude/settings.local.json` loads the mode settings in a subfolder too, but not the MCP servers of the mode.

`.whystack/config.toml` can turn on plugins and MCP servers, and the file can come from someone else, in git or from a setup script of the repo. Each file in a `.codex` folder needs the same approval before whystack trusts the repo in Codex. So `whystack mode` lists the keys of the file other than `mode`, and asks before it applies a file that this computer has not approved, tracked by git or not. With no terminal, it stops: read the file, then run `whystack mode <name> --yes`, `/mode <name> --yes`, or click "I read the file. Apply it" in whystack-ui.

A mode names its skills and plugins, and can pick outside plugins by name. Each MCP server comes with a plugin in `plugins/`, so a mode gets a server when `inherit` names its plugin. `whystack check` fails on a name that the stack does not offer.

```toml
# roles/marketing/cmo/cmo.toml
skills = ["marketing", "cmo"]   # the skills of this mode, by name in skills/ of the stack
plugins = ["canva@claude-plugins-official"] # optional outside plugins, as name@marketplace
```

The outside plugins that the role file lists and a sub-role leaves out are off in the project.

## Stack config

whystack brings skills, plugins, MCP servers, and hooks. It does not manage agent settings, such as the theme, the model, the sandbox, or the domains that agent shell commands can reach. You set them in each agent.

`agents/stack.toml` of the stack holds the skills that are off, the plugins, the plugin marketplaces, and the hooks. `whystack link` copies only these into `~/.claude/settings.json` and `~/.codex/config.toml`, and leaves every other key as it is. It adds the skills that are off to the settings of Copilot, Antigravity, Grok Build, OpenCode, and Pi, and links `agents/AGENTS.md` as the rules file of each connected agent. Cursor has no file for either. A role or a mode sets only skills, plugins, and MCP servers, so `whystack check` fails on a `[network]`, `[claude]`, or `[codex]` table in a role config.

## Commands

| Command | What it does |
| --- | --- |
| `whystack link` | Link the agent files, and the core skills and their tools, into this computer. A role is never linked to the computer. Copy the listed skills of each mode into its plugin. Copy the skills off, plugins, and hooks of `stack.toml`. `--dry-run` writes nothing. |
| `whystack refresh [mode...] [--check]` | Copy the listed skills of each mode again from `skills/`. `--check` only names the modes whose copies differ. |
| `whystack mode <name> [folder]` | Pick the mode of a project, with git or without. `none` removes it. No name shows the mode. |
| `whystack check` | Check every skill, config, link, and marketplace. |
| `whystack status`, `whystack log` | Count local changes. Show the changelog of this computer. |
| `whystack deps` | Write the dependencies of each role in `.claude-plugin/marketplace.json` from `inherit` in its config. |
| `whystack undo [folder \| --computer]` | Undo the last change that whystack made in a project, or with `--computer` on this computer. After a Restore, `--computer` brings whystack back. |
| `whystack stats` | Count how often each connected agent loaded each skill in the last 30 days. |
| `whystack init [--default \| --empty \| --this-mac \| --from <git URL or folder>]` | Put a stack in `~/.whystack/stack`. See [A stack of your own](#a-stack-of-your-own). |
| `whystack registry list \| add \| remove \| update` | Manage the registries that the Add menus read. See [Registries](#registries). |
| `whystack ui` | Open whystack-ui. In a clone with no whystack-ui on PATH, it builds one with cargo first. |
| `whystack doctor` | Check the home, the stack, the state folder, the records, the vault key, git, and the versions of whystack-cli and whystack-ui. It changes nothing. |
| `whystack cleanup [--dry-run]` | Remove what a stopped run left. |
| `whystack self-update` | Get the newest whystack-cli, whystack-ui, and whystack-mcp together. In a clone, use `git pull`. |
| `whystack purge [--yes]` | Take whystack off this computer. It puts your files back as they were before whystack, then removes the records and the vault key. It keeps the stack and the programs. With no `--yes` it only lists the steps. |
| `whystack version` | Print the version. |

`whystack link` puts the command in `~/.local/bin/whystack`. The installer puts it there too, in `~/.local/share/whystack`. The command is a small bash starter for whystack-cli, which the installer puts next to it. In a clone, the starter builds whystack-cli and whystack-mcp with cargo, and `whystack link` also links `~/.local/bin/whystack-mcp`. The command needs git.

## A stack of your own

Run `whystack init` to set up `~/.whystack/stack`. The first page of whystack-ui uses the same command.

| Start | Command | What you get |
| --- | --- | --- |
| Starter roles | `whystack init --default` | Core and the roles in the registry's `starter.toml`, with their sub-roles, inherited roles, skills, and plugins. |
| Empty | `whystack init --empty` | Core with empty lists and an empty `whystack.lock`. This works offline. |
| This Mac | `whystack init --this-mac` | Core with the skills, plugins, hooks, and MCP servers that your agents have now. It shows each change first. The Restore button in whystack-ui puts your files back. |
| Your stack | `whystack init --from <git URL or folder>` | A clone that keeps its `origin`, or a link to an existing local folder. |

Starter roles and Empty each create a new git repo with one commit and no `origin`.

| Path | What it holds |
| --- | --- |
| `roles/core/core/` | `core.toml` names the skills and plugins that every mode gets. Its plugin can have any name. The computer links it, so no role plugin depends on it. |
| `roles/<role>/<mode>/` | The mode config, plugin manifest, and copies of its skills. |
| `skills/` | The skills that modes name. |
| `whystack.lock` | The source and revision of each item from a registry. |
| `plugins/` | A plugin holds the skills and MCP servers of one outside program. Each MCP server is a plugin. |
| `hooks/` | Each folder holds a hook plugin. List it in both marketplaces. |
| `mods/` | Claude Code mods, such as the optional status line in `mods/statusline/statusline.sh`. |
| `output-styles/` | whystack links the folder for agents and each Markdown file for Claude. |
| `agents/AGENTS.md`, `agents/claude/CLAUDE.md` | The rules that every agent reads. |
| `agents/stack.toml` | Disabled skills, plugins, hooks, and extra registries. |
| `.claude-plugin/`, `.agents/plugins/` | The Claude Code and Codex marketplaces. New stacks use the name `whystack-home`. |

Then make modes in whystack-ui: on the Roles page, click New role. The wizard picks the tools, MCP servers, and skills, and shows each file diff before Apply. Each new MCP server becomes a plugin of its own in `plugins/`, and the mode names it in `inherit`. A role gets a skill in `skills/` and `roles/<role>/<role>/<role>.toml` of the same name. A sub-role gets `roles/<role>/<sub-role>/` with a copy of the role lists, and a skill that loads only when called. `whystack link` leaves out each agent file that the stack does not have, such as the status line.

To install both commands and clone your stack into `~/.whystack/stack` in one step: `curl -fsSL https://tools.whykothari.com/whystack/install.sh | bash -s -- --stack <git URL>`.

The installer needs public GitHub releases. To install from a private clone, run `bin/whystack ui`. Cargo builds whystack-ui.

### Registries

A registry is a git repo that supplies items for your stack. The three built-in registries are `whystack` (whystack-registry), `claude-plugins-official` (Claude Code), and `openai-curated` (Codex).

Run `whystack registry add <owner/repo or git URL>`, or use Add a marketplace in the ⋯ menu of the Marketplace page, to add a stack, a Claude or Codex marketplace, or a repo with `skills/`. The `[registries]` table in `agents/stack.toml` travels with your stack.

If two registries offer the same item, the Add menu shows both entries and names each registry. Choose the source you want. If the name is in use, whystack asks before it replaces the installed copy.

whystack caches each catalog in `~/.whystack/cache/registries/<name>/`. At install time it fetches the files from the registry, another GitHub or git repo, or a folder in that repo. A source can specify a commit or ref. Skills go in `skills/`. Plugins go in `plugins/`, `hooks/`, or `mods/`. To add an MCP server, install its plugin.

`whystack.lock` records the registry, entry, commit, and git tree for each installed item. An update skips items without a record. Each update or replacement keeps one backup per item in `~/.whystack/state/backup/`. Undo restores the previous files and lock record once. The write lock in `~/.whystack/state/write.lock` keeps two commands from writing to the stack at the same time.

whystack-ui refreshes a copy older than 24 hours in the background. `whystack registry update` does it at once. When a refresh fails, the old copy stays, and `whystack registry list` shows the error. `whystack mode` never reads the network.

The Marketplace page lists the items of every registry. + installs an item and opens its page. Manage marketplaces in the ⋯ menu refreshes or removes a registry.

When you search on the Marketplace page, whystack also searches [skills.sh](https://skills.sh) from your computer. Install first shows the skills.sh security audits (Agent Trust Hub, Socket, Snyk), the source at its commit, and the SKILL.md text. whystack refuses a skill that an audit marks high or critical. A skill with no audit installs only after you tick "I read the source". whystack copies the skill from GitHub, not from skills.sh, and adds its repository as a marketplace. skills.sh sees your search words and the repository that you check.

A registry can keep skills where the skills CLI looks for them: `skills/`, `skills/<category>/`, `.claude/skills/`, `.agents/skills/`, and the other agent folders, or a `SKILL.md` at the top.

When a registry has a newer version of an installed item, the Marketplace page and the Plugins, Hooks, Skills, or Roles page show an Update button. After an update, Undo shows there once.

## whystack-ui

whystack-ui is a local page that shows a stack and runs the `whystack` commands. One Rust binary serves it on macOS and Linux.

| View | Where | What it shows |
| --- | --- | --- |
| Manage | `127.0.0.1:4747` | The stack, this Mac with its installed agents and their setup, the agent providers it finds, projects, skill usage, and buttons for `whystack link` and `check`. The providers list shows the last saved read at once, then reads each CLI again. Providers groups agents and chat apps by company. It also shows installed agents from the public ACP registry. Add provider installs an agent with npm, uv, or Homebrew, and shows the command first. An agent with none of these gets a link to its site. The sidebar footer has a Usage button and an update button, as in T3 Code. The update button checks the agent CLIs and desktop apps of the providers, and a pill above it names an update that is out. Each update runs through the installer that put the program there. Usage opens a modal: tokens and API cost estimates per provider, day, and model from the session logs of Claude Code, Codex, GitHub Copilot, Antigravity, Grok Build, OpenCode, and Pi, with prices from the public LiteLLM list, the plan limits that `claude`, `codex`, and `agy` report, and the skill and tool counts. MCP servers shows each server per agent. `claude mcp list`, the Codex app-server, and `opencode mcp list` start each server and say if it answers. Antigravity lists its servers with `agy mcp list`, which says only if each one is on. `pi mcp list` and `grok mcp doctor` also start each server. Cursor, VS Code, and Copilot have no such check, so the page reads their settings files only. Sign-in runs the `mcp` login command of Claude Code, Codex, Grok Build, OpenCode, and Pi, so each agent keeps its own tokens. The Claude Code sign-in opens in your terminal, because `claude mcp login` needs one. whystack never reads the Claude login. On a provider page, the list also holds the servers of the stack and the servers that only one agent has. Each agent gets a switch per server. For Claude it runs `claude mcp add-json --scope user` with the definition on stdin. When Claude refuses stdin, as inside a Claude Code session, the page passes the definition as an argument only when it has no secret field, and asks you to start whystack ui from a terminal otherwise. It runs `claude mcp remove` to turn it off; a server with an OAuth client of its own gets no off switch, as removing it deletes the client secret that Claude keeps. For Codex it sets `enabled` in `~/.codex/config.toml` and keeps the rest of the table, and a server that Codex lacks goes in as a new table there. For each other agent it edits the settings file of that agent. It leaves an MCP file with comments as it is and gives the reason. The page keeps a copy of each server in its state folder, so an off server stays on the list. Secret values, such as headers, env values, arguments, and a URL with a query or a password, go in the Keychain, not in that copy. |
| Hosted | The public page | A launch page. Its `browse.html` shows the registry on main of whystack-registry, install steps, recent changes, and feedback forms |

On first run, the page shows each agent on this Mac with its skills, the skills with no use in the last 30 days, and the skills that differ from a copy in another agent. It reads your files and session logs, and changes nothing. Then choose [how to start](#a-stack-of-your-own) and select the folders that hold your projects. The command and page use `~/.whystack/stack` or `$WHYSTACK_HOME/stack`. Use `--first-run` with a scratch `HOME` to test setup from a clone.

The Projects page lists each folder in each workspace as a project, with its sub-projects. You can also add one project folder that is in no workspace, with git or without. Its explorer shows, edits, makes, and deletes only agent setup files, such as `AGENTS.md`, `CLAUDE.md`, `.mcp.json`, and the files in `.claude/` and `.codex/`. It never lists a file that looks like a secret, and it asks before a delete.

To run it from a clone: `cargo run --release -p whystack-ui`. The Cargo workspace is at the top of the repo. To work on the page: `bacon --project crates/ui`. It rebuilds after a Rust change, and the page reloads after a change in `crates/ui/web/`. The launch page is only in the export: `cargo run -p whystack-ui -- --export site`.

A `v*` tag builds the release for macOS and Linux. Each push to main of whystack deploys the hosted page. whystack-registry has no CI, so after a registry push, run the pages workflow by hand. CI clones whystack-registry, so it passes only while that repo is public.

## Agent plugin

The whystack plugin lets an agent change whystack only through the whystack MCP tools. The agent plans a change, shows it to you, and applies it after you agree. The harness asks you before each apply. With no MCP tools, the agent runs `whystack ui` and you make the change on the page. The plugin starts `whystack-mcp --write`, so `whystack-mcp` must be on PATH.

The whystack-mod plugin is for Claude Code only. `/whystack-mod` opens a pane with the root, the mode, the plugins, MCP servers and skills of the session, and the whystack MCP tools. Its buttons open whystack-ui and refresh the pane. `/mode` shows or switches the mode of the repo.

The package of whystack holds both plugins and their marketplace files, in `~/.local/share/whystack`. `whystack link` adds that folder as the marketplace `whystack-plugins`, with no download. It installs both plugins in Claude, and the whystack plugin in Codex. Each release gives the plugins its own version. After an upgrade, link updates a plugin whose installed version is older. If an install or update fails, link warns and goes on. To install them by hand, use the package folder or a clone:

| Agent | Command |
| --- | --- |
| Claude Code | `claude plugin marketplace add ~/.local/share/whystack`, then `claude plugin install whystack@whystack-plugins` and `claude plugin install whystack-mod@whystack-plugins` |
| Codex | `codex plugin marketplace add ~/.local/share/whystack`, then `codex plugin add whystack@whystack-plugins`, then add `default_tools_approval_mode = "writes"` under `[plugins."whystack@whystack-plugins".mcp_servers.whystack]` in `~/.codex/config.toml`, so Codex asks before each write tool |
| Antigravity | `agy plugin install ~/.local/share/whystack/plugins/whystack` |

## Layout

Your whystack home, `~/.whystack` (`$WHYSTACK_HOME` overrides it):

```
~/.whystack/
  stack/                        your stack or a link to it
  cache/registries/             a local catalog for each registry
  state/backup/                 one undo per installed item
  state/write.lock              one writer at a time
  state/                        machine files: whystack.db (the mode and undo records of each project), the changelog, whystack-ui data, workspaces
```

This repo:

```
whystack/
  registry/                     a clone of whystack-registry, ignored by git
  crates/
    base/ stack/ projects/      the library crates, one for each domain. A crate uses only the crates before it
    providers/ engine/ health/
    cli/                        whystack-cli, the Rust CLI
    mcp/                        whystack-mcp, the MCP server for agents
    ui/                         whystack-ui: Rust server in src/, page in web/
  plugins/
    whystack/                   the whystack agent plugin: MCP entry and skill
    whystack-mod/               the whystack-mod plugin for Claude Code
  bin/whystack                  the whystack command: a bash 3.2 starter for whystack-cli
  tests/cli.sh                  the tests of the whystack command, with its parts in cli-*.sh
  assets/brand/                 the brand kit
  .claude-plugin/ .agents/      whystack-plugins, the marketplace of whystack and whystack-mod
  .github/                      checks, hosted page, releases, issue forms
```

To set up a clone for development, clone whystack, then clone whystack-registry into `registry/`.

```bash
git clone https://github.com/whykothari/whystack-registry.git registry
```

## How to

To add a skill, role, tool, or MCP server, see [How to](https://github.com/whykothari/whystack-registry#how-to) in the whystack-registry README.

## Licence

[Apache 2.0](LICENSE). The brand files in `assets/brand/` and `crates/ui/web/icons/` are not under Apache 2.0. All rights are reserved for them: see [assets/brand/LICENSE](assets/brand/LICENSE). Some skills and mods are adapted from other projects. Each keeps its own `LICENSE`.
