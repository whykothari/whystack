<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/repository/readme-header-dark.svg">
    <img alt="whystack" src="assets/brand/repository/readme-header-light.svg" width="400">
  </picture>
</h1>

My agent stack: skills, standards, and config, organized as job roles. It works in every agent that reads Agent Skills, such as Claude Code and Codex.

The repo holds the programs and the brand. The stack itself is a repo of its own:

- `crates/`, `plugins/`, and `bin/` manage a stack: the `whystack` command, whystack-ui (a local page), and whystack-mcp (the server for agents). They work with any stack repo of the same shape.
- `assets/brand/` is the brand kit: the mark, logos, app icons, and colors. whystack-ui and this README take their icons and logos from it.
- [whystack-default](https://github.com/whykothari/whystack-default) is the default stack: roles, tools, agent config, Claude Code mods, and both marketplaces. A clone of it goes in `stack/` here, which git ignores.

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
  subgraph stack["whystack-default repo<br/>cloned into stack/ or ~/.whystack/stack"]
    roles["roles/<br/>core, design,<br/>engineering, marketing"]
    tools["plugin-registry/"]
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
| Use the skills or plugins without whystack | See the [whystack-default README](https://github.com/whykothari/whystack-default#get-started). |
| Link core into your computer | Run `whystack link`. The computer gets core only. Pick a mode per project with `whystack mode <name> <folder>`. |
| See and manage the stack in a page | Run `whystack ui`. See [whystack-ui](#whystack-ui). |
| Set up a stack | Run `whystack init`, or answer "Use the default stack?" when whystack-ui first runs. See [A stack of your own](#a-stack-of-your-own). |

`whystack link` adds the stack as a marketplace in Claude and Codex, and installs each role and tool plugin turned off. `whystack mode` turns on the plugins of one mode in one project: the role and its `inherit` list. Core is not a plugin there, as the computer links it. In another agent, install `roles/core` of the stack, the role folder, and the folder of each tool that the role uses. Each is an Agent Plugins package.

The computer links core only. Roles come per project. Do not also install the core plugin for your user, so no skill shows twice.

## Use a role

| Where | Do this |
| --- | --- |
| Any session | Ask in plain words, or call a sub-role with a task: `/copywriter headline` in Claude, `$copywriter headline` in Codex. |
| A project | In the project folder, run `whystack mode software-engineer`, then start a new session there. |
| A project, from Claude | Run `/mode software-engineer` in a session. The whystack-mod plugin adds `/mode`. It runs `whystack mode` in the folder of the session. `/mode` alone shows the mode. |
| A project, from the page | Open the project in whystack-ui and pick a mode. |
| Stop | `whystack mode none` |

Each role is a group of modes: `roles/<role>/<role>/` is the mode of the role, and `roles/<role>/<sub-role>/` is a sub-role. Each mode folder holds `<mode>.toml`, `plugin.json`, and a skill of the same name, and it is a plugin of its own. A sub-role holds its whole lists and inherits nothing from its role. Sync with role in whystack-ui copies the changes that you pick, and a save on the role offers the same change to its sub-roles. `whystack mode` merges core, the mode file, and the project's `.whystack/config.toml` into `.claude/settings.local.json` and `.codex/config.toml`, at the top folder of the project. That is the top of the git repo. A folder with no git can get a mode too. In a workspace of whystack-ui, each folder right inside the workspace is a project, with git or without. A project that is no git repo can hold sub-projects: each git repo right inside it. Nothing else makes a sub-project, and only that one level counts. A git repo deeper down is no project. A linked git worktree is a worktree of its project: it can have its own mode, and "none" in it gives back the default settings of the project. Outside a workspace, the top is the top of the git repo, else the nearest folder with `.whystack/config.toml`, else the folder itself. The home folder gets no mode, as it holds the config of the whole computer. The project wins. Lists replace, except `inherit` and `skills`, which add up. `.whystack/config.toml` holds the mode pick and the project's own changes. whystack hides none of these files from git: you decide what to commit. A switch takes out the keys of the old mode and keeps your own. Start a new agent session after a switch. Codex finds the top of a project by `.git`, and by `.whystack` too when you add it to `project_root_markers` in `~/.codex/config.toml`. Claude Code finds it by `.git` only and has no such key. So in a project with no git, start Claude in the top folder itself: a Claude session in a subfolder gets no mode. The Claude status line shows the mode of the project, and an arrow to a pick in `.whystack/config.toml` that is not applied yet. In a subfolder of a project with no git, it says that the mode is not loaded. `claude --settings <top>/.claude/settings.local.json` loads the mode settings in a subfolder too, but not the MCP servers of the mode.

`.whystack/config.toml` can turn on plugins and MCP servers, and the file can come from someone else, in git or from a setup script of the repo. Each file in a `.codex` folder needs the same approval before whystack trusts the repo in Codex. So `whystack mode` lists the keys of the file other than `mode`, and asks before it applies a file that this computer has not approved, tracked by git or not. With no terminal, it stops: read the file, then run `whystack mode <name> --yes`, `/mode <name> --yes`, or click "I read the file. Apply it" in whystack-ui.

A mode names its skills and plugins, and can pick outside plugins by name. Each MCP server comes with a plugin in `plugin-registry/`, so a mode gets a server when `inherit` names its plugin. `whystack check` fails on a name that the stack does not offer.

```toml
# roles/marketing/cmo/cmo.toml
skills = ["marketing", "cmo"]   # the skills of this mode, by name in skill-registry/ of the stack
plugins = ["canva@claude-plugins-official"] # optional outside plugins, as name@marketplace
```

The outside plugins that the role file lists and a sub-role leaves out are off in the project.

## Stack config

whystack brings skills, plugins, MCP servers, and hooks. It does not manage agent settings, such as the theme, the model, the sandbox, or the domains that agent shell commands can reach. You set them in each agent.

`agents/stack.toml` of the stack holds the skills that are off, the plugins, the plugin marketplaces, and the hooks. `whystack link` copies only these into `~/.claude/settings.json` and `~/.codex/config.toml`, and leaves every other key as it is. A role or a mode sets only skills, plugins, and MCP servers, so `whystack check` fails on a `[network]`, `[claude]`, or `[codex]` table in a role config.

## Commands

| Command | What it does |
| --- | --- |
| `whystack link` | Link the agent files, and the core skills and their tools, into this computer. A role is never linked to the computer. Copy the listed skills of each mode into its plugin. Copy the skills off, plugins, and hooks of `stack.toml`. `--dry-run` writes nothing. |
| `whystack refresh [mode...] [--check]` | Copy the listed skills of each mode again from `skill-registry/`. `--check` only names the modes whose copies differ. |
| `whystack mode <name> [folder]` | Pick the mode of a project, with git or without. `none` removes it. No name shows the mode. |
| `whystack check` | Check every skill, config, link, and marketplace. |
| `whystack status`, `whystack log` | Count local changes. Show the changelog of this computer. |
| `whystack deps` | Write the dependencies of each role in `.claude-plugin/marketplace.json` from `inherit` in its config. |
| `whystack undo [folder \| --computer]` | Undo the last change that whystack made in a project, or with `--computer` on this computer. |
| `whystack stats` | Count how often each connected agent loaded each skill in the last 30 days. |
| `whystack init [--default \| --empty \| --from <git URL or folder>]` | Put a stack in `~/.whystack/stack`. See [A stack of your own](#a-stack-of-your-own). |
| `whystack registry list \| add \| remove \| update` | Manage the registries that the Add menus read. See [Registries](#registries). |
| `whystack ui` | Open whystack-ui. In a clone with no whystack-ui on PATH, it builds one with cargo first. |
| `whystack doctor` | Check the home, the stack, the state folder, the records, the vault key, git, and the versions of whystack-cli and whystack-ui. It changes nothing. |
| `whystack cleanup [--dry-run]` | Remove what a stopped run left. |
| `whystack self-update` | Get the newest whystack-cli, whystack-ui, and whystack-mcp together. In a clone, use `git pull`. |
| `whystack purge [--yes]` | Take whystack off this computer: the mode of each project, the links to the stack, the records, and the vault key. It keeps the stack and the programs. With no `--yes` it only lists the steps. |
| `whystack version` | Print the version. |

`whystack link` puts the command in `~/.local/bin/whystack`. The installer puts it there too, in `~/.local/share/whystack`. The command is a small bash starter for whystack-cli, which the installer puts next to it. In a clone, the starter builds whystack-cli and whystack-mcp with cargo, and `whystack link` also links `~/.local/bin/whystack-mcp`. The command needs git.

## A stack of your own

whystack works with any stack repo that keeps `roles/`, `skill-registry/`, `plugin-registry/`, `agents/`, and both marketplaces at its top. `whystack init` puts one in `~/.whystack/stack`, and whystack-ui runs the same command on first run. `--default` copies whystack-default from GitHub. `--empty` writes a bare stack and needs no network. Both give you a git repo of your own, with one commit and no `origin`. `--from` clones your stack, which keeps its `origin`, or links `~/.whystack/stack` to its folder. The bare stack holds:

| Path | What it holds |
| --- | --- |
| `roles/core/core/` | `core.toml` names the skills and plugins that every mode gets. Its plugin can have any name. The computer links it, so no role plugin depends on it. |
| `skill-registry/` | The skills that modes name. |
| `plugin-registry/` | Empty. A plugin holds the skills and MCP servers of one outside program. Each MCP server is a plugin. |
| `agents/AGENTS.md`, `agents/claude/CLAUDE.md` | The rules that every agent reads. |
| `agents/stack.toml` | Empty. `whystack link` copies only the skills off, plugins, and hooks that you add. |
| `.claude-plugin/`, `.agents/plugins/` | Both marketplaces, named whystack-home. |

Then make modes in whystack-ui: on the Roles page, click New role. The wizard picks the tools, MCP servers, and skills, and shows each file diff before Apply. Each new MCP server becomes a plugin of its own in `plugin-registry/`, and the mode names it in `inherit`. A role gets a skill in `skill-registry/` and `roles/<role>/<role>/<role>.toml` of the same name. A sub-role gets `roles/<role>/<sub-role>/` with a copy of the role lists, and a skill that loads only when called. `whystack link` leaves out each agent file that the stack does not have, such as the status line.

To install both commands and clone your stack into `~/.whystack/stack` in one step: `curl -fsSL https://tools.whykothari.com/whystack/install.sh | bash -s -- --stack <git URL>`.

The installer downloads the release files from GitHub with no sign-in, so it works only while the whystack repo is public. `--default` copies whystack-default the same way, so it works only while that repo is public, or with your GitHub access to it. While it is private, install from a clone: clone the repo with your GitHub access, then run `bin/whystack ui`, which builds whystack-ui with cargo.

### Registries

A registry is a git repo that new plugins, skills, and MCP servers come from. Three registries are built in: `whystack` (whystack-default), `claude-plugins-official` (the official Claude marketplace), and `openai-curated` (the official Codex marketplace). When two registries have a plugin or skill of the same name, whystack lists only the first one in that order, so the Claude copy wins over the Codex copy. A Claude marketplace plugin also turns on in Codex, because `whystack link` adds `claude-plugins-official` to Codex. An `openai-curated` plugin turns on only in Codex. `whystack registry add <owner/repo or git URL>` adds another one: a stack, a Claude or Codex marketplace, or a repo with `skills/`. The list is in `[registries]` in `agents/stack.toml`, so it moves with your stack. For a marketplace, the cached copy holds only its catalog: the marketplace files and the plugin manifests, not the plugin files. The agent downloads a plugin when a mode turns it on.

| You pick | What whystack does |
| --- | --- |
| A skill or plugin of a stack | Copies it into `skill-registry/` or `plugin-registry/` of your stack. Skills and plugins get the source and commit in `SOURCE.toml`. Later changes in the registry do not change your copy. |
| A plugin of a marketplace | Writes its name, `name@marketplace`, in the mode. The agent installs it. Run `whystack link` after you add the registry. |
| An MCP server that a plugin brings | Adds that plugin. |

whystack keeps a shallow copy of each registry in `~/.whystack/state/cache/registries/<name>/`. whystack-ui refreshes a copy older than 24 hours in the background. `whystack registry update` and the Refresh button do it at once. When a refresh fails, the old copy stays, and the Registries page shows its age and the error. `whystack mode` never reads the network.

## whystack-ui

whystack-ui is a local page that shows a stack and runs the `whystack` commands. One Rust binary serves it on macOS and Linux.

| View | Where | What it shows |
| --- | --- | --- |
| Manage | `127.0.0.1:4747` | The stack, the links on this computer, the agent providers it finds, projects, skill usage, and buttons for `whystack status`, `log`, `link`, and `check`. The providers list shows the last saved read at once, then reads each CLI again. Each provider card has buttons to install, sign in, sign out, and update it. The page also lists the public ACP registry. The sidebar footer has a Usage button and an update button, as in T3 Code. The update button checks the agent CLIs and desktop apps of the providers, and a pill above it names an update that is out. Each update runs through the installer that put the program there. Usage opens a modal: tokens and API cost estimates per provider, day, and model from the Claude Code and Codex session logs, with prices from the public LiteLLM list, the plan limits that `claude` and `codex` report, and the skill and tool counts. MCP servers shows each server per agent. `claude mcp list`, the Codex app-server, and `opencode mcp list` start each server and say if it answers. Antigravity lists its servers with `agy mcp list`, which says only if each one is on. Cursor, VS Code, and Copilot have no such check, so the page reads their settings files only. Sign-in runs `claude mcp` and `codex mcp` login and logout, so each agent keeps its own tokens. On a provider page, the list also holds the servers of the stack and the servers that only one agent has. Claude and Codex get a switch per server. For Claude it runs `claude mcp add-json --scope user` with the definition on stdin. When Claude refuses stdin, as inside a Claude Code session, the page passes the definition as an argument only when it has no secret field, and asks you to start whystack ui from a terminal otherwise. It runs `claude mcp remove` to turn it off; a server with an OAuth client of its own gets no off switch, as removing it deletes the client secret that Claude keeps. For Codex it sets `enabled` in `~/.codex/config.toml` and keeps the rest of the table, and a server that Codex lacks goes in as a new table there. The page keeps a copy of each server in its state folder, so an off server stays on the list. Secret values, such as headers, env values, arguments, and a URL with a query or a password, go in the Keychain, not in that copy. |
| Hosted | The public page | The stack on main of whystack-default, install steps, recent changes, and feedback forms |

On first run, whystack-ui asks "Use the default stack?": yes copies whystack-default into `~/.whystack/stack`, no starts an empty stack there, or you clone or link your own stack. The page runs `whystack init`, so the command and the page make the same home. Both commands use `stack/` of the whystack clone that they come from, else `~/.whystack/stack` (or `$WHYSTACK_HOME/stack`). A worktree of whystack uses `stack/` of the main clone. The page also asks for the folders that hold your projects. `--first-run` shows this page in a build from a clone, to test it with a scratch `HOME`.

The Projects page lists each folder in each workspace as a project, with its sub-projects. You can also add one project folder that is in no workspace, with git or without. Its explorer shows, edits, makes, and deletes only agent setup files, such as `AGENTS.md`, `CLAUDE.md`, `.mcp.json`, and the files in `.claude/` and `.codex/`. It never lists a file that looks like a secret, and it asks before a delete.

To run it from a clone: `cargo run --release -p whystack-ui`. The Cargo workspace is at the top of the repo. To work on the page: `bacon --project crates/ui`. It rebuilds after a Rust change, and the page reloads after a change in `crates/ui/web/`.

A `v*` tag builds the release for macOS and Linux. Each push to main of whystack deploys the hosted page. whystack-default has no CI, so after a stack push, run the pages workflow by hand. CI clones whystack-default, so it passes only while that repo is public.

## Agent plugin

The whystack plugin lets an agent change whystack only through the whystack MCP tools. The agent plans a change, shows it to you, and applies it after you agree. The harness asks you before each apply. With no MCP tools, the agent runs `whystack ui` and you make the change on the page. The plugin starts `whystack-mcp --write`, so `whystack-mcp` must be on PATH. `whystack mcp` is gone. After an update from an older version, run `whystack link`, which updates the plugin.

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
  stack/                        the stack: a clone of whystack-default or of your own stack, a link to a stack folder, or the bare stack
  state/                        machine files: whystack.db (the mode and undo records of each project), the changelog, whystack-ui data, workspaces
```

This repo:

```
whystack/
  stack/                        a clone of whystack-default, ignored by git. Commit stack changes from inside it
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

To set up a clone for development, clone whystack, then clone whystack-default into `stack/`:

```bash
git clone https://github.com/whykothari/whystack-default.git stack
```

## How to

To add a skill, role, tool, or MCP server, see [How to](https://github.com/whykothari/whystack-default#how-to) in the whystack-default README.

## Licence

[Apache 2.0](LICENSE). The brand files in `assets/brand/` and `crates/ui/web/icons/` are not under Apache 2.0. All rights are reserved for them: see [assets/brand/LICENSE](assets/brand/LICENSE). Some skills and mods are adapted from other projects. Each keeps its own `LICENSE`.
