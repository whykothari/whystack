<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/repository/readme-header-dark.svg">
    <img alt="whystack" src="assets/brand/repository/readme-header-light.svg" width="400">
  </picture>
</h1>

My agent stack: skills, standards, and config, organized as job roles. It works in every agent that reads Agent Skills, such as Claude Code and Codex.

The repo has two parts, plus the brand:

- `stack/` is the stack itself: roles, tools, agent config, and Claude Code mods.
- `app/` manages a stack: the `whystack` command and whystack-ui, a local page. They work with this stack or with a stack repo of your own.
- `assets/brand/` is the brand kit: the mark, logos, app icons, and colors. whystack-ui and this README take their icons and logos from it.

```mermaid
flowchart LR
  subgraph repo["whystack repo"]
    subgraph stack["stack/"]
      roles["roles/<br/>core, design,<br/>engineering, marketing"]
      tools["tools/<br/>pen-design"]
      agents["agents/<br/>AGENTS.md, stack.toml"]
      mods["mods/<br/>Claude Code mods"]
    end
    subgraph app["app/"]
      cli["bin/whystack"]
      ui["ui/ (whystack-ui)"]
    end
  end
  app -- "manages" --> stack
  cli -- "whystack link" --> mac["This computer<br/>~/.agents  ~/.claude  ~/.codex"]
  cli -- "whystack mode engineering" --> project["A project<br/>.whystack/config.toml and agent files"]
```

## Get started

| You want to | Do this |
| --- | --- |
| Use the skills in any agent | `npx skills add whykothari/whystack` |
| Install one role as a Claude plugin | `/plugin marketplace add whykothari/whystack`, then `/plugin install marketing@whystack` |
| Install one role as a Codex plugin | `codex plugin marketplace add whykothari/whystack`, then `codex plugin add marketing@whystack` and `codex plugin add whystack@whystack` |
| Link core into your computer | Run `whystack link`. The computer gets core only. Pick a mode per project with `whystack mode <name> <folder>`. |
| See and manage the stack in a page | Run `whystack ui`. See [whystack-ui](#whystack-ui). |
| Start a stack of your own | Run `whystack init`, or answer "Use the default stack?" when whystack-ui first runs. See [A stack of your own](#a-stack-of-your-own). |

`whystack link` adds the stack as a marketplace in Claude and Codex, and installs each role and tool plugin turned off. `whystack mode` turns on the plugins of one mode in one project: the role and its `inherit` list. Core is not a plugin there, as the computer links it. In another agent, install `stack/roles/core`, the role folder, and the folder of each tool that the role uses. Each is an Agent Plugins package.

The computer links core only. Roles come per project. Do not also install the core plugin for your user, so no skill shows twice.

## What is in the stack

### Roles

| Role | Sub-roles | Task skills |
| --- | --- | --- |
| core | every role gets these | Load by themselves: grilling, lingo, unslop, and humanizer for outbound text. Call when needed: automate-me, bro, correct, eval, find-skills, grill-me, handoff, how, in-your-own-words, ketchup, reflect, show-me-your-work, teach, why |
| design | ui-ux | none |
| engineering | software-engineer | benchmark-checklist, blast-radius, brainstorming, git-guardrails-claude-code, pr, research, tdd, technical-writing, to-spec, why-mode, wizard |
| marketing | cmo, copywriter, seo-analyst | logo |

A role skill, such as `marketing`, holds the shared standards and quality bar, and routes to its sub-roles. It loads by itself when a request fits. A sub-role skill, such as `copywriter`, loads only when you call it or when its role reads it. A task file, such as `copywriter/headline.md`, loads only for that task. So a skill costs no context until a task needs it.

### Tools

| Tool | Skills | Used by |
| --- | --- | --- |
| pen-design | pen-design | design |
| apify | none, MCP server `apify` | engineering, marketing |
| blender | none, MCP server `blender` | design |
| canva | none, MCP server `canva` | design, marketing |
| context7 | none, MCP server `context7` | engineering |
| dataforseo | none, MCP server `dataforseo` | marketing |
| excalidraw | none, MCP server `excalidraw` | design, engineering |
| figma | none, MCP server `figma` | design, engineering |
| gmail | none, MCP server `gmail` | design, engineering, marketing |
| google-calendar | none, MCP server `google-calendar` | design, engineering, marketing |
| google-docs | none, MCP server `google-docs` | design, engineering, marketing |
| google-drive | none, MCP server `google-drive` | design, engineering, marketing |
| google-sheets | none, MCP server `google-sheets` | engineering, marketing |
| google-slides | none, MCP server `google-slides` | design, marketing |
| granola | none, MCP server `granola` | design, engineering, marketing |
| higgsfield | none, MCP server `higgsfield` | design, marketing |
| infisical-docs | none, MCP server `infisical-docs` | engineering |
| lucid | none, MCP server `lucid` | design, engineering |
| moodys | none, MCP server `moodys` | marketing |
| openai-docs | none, MCP server `openaiDeveloperDocs` | engineering |
| shopify | none, MCP server `shopify` | engineering, marketing |
| sketchup | none, MCP server `sketchup` | design |
| slack | none, MCP server `slack` | design, engineering, marketing |
| tldraw | none, MCP server `tldraw` | design, engineering |

A tool holds the skills and MCP servers for one outside program or service. Each tool is its own plugin. A role lists its tools in `inherit = [...]` in `config/<role>.toml`. A sub-role can add more, also other roles or sub-roles, and the lists add up. `whystack deps` writes them as the `dependencies` of the role in `.claude-plugin/marketplace.json`, and `whystack check` fails when the two differ.

## Use a role

| Where | Do this |
| --- | --- |
| Any session | Ask in plain words, or call a sub-role with a task: `/copywriter headline` in Claude, `$copywriter headline` in Codex. |
| A project | In the project folder, run `whystack mode software-engineer`, then start a new session there. |
| A project, from Claude | Run `/mode software-engineer` in a session. The whystack-ui mod adds `/mode`. It runs `whystack mode` in the folder of the session. `/mode` alone shows the mode. |
| A project, from the page | Open the project in whystack-ui and pick a mode. |
| Stop | `whystack mode none` |

Each role is a group of skills, and `config/<role>.toml` is its mode. A sub-role adds a profile in that mode: `config/<sub-role>.toml` and a skill of the same name. `whystack mode` merges core, the role file, the profile file, and the project's `.whystack/config.toml` into `.claude/settings.local.json` and `.codex/config.toml`, at the top folder of the project. That is the top of the git repo. A folder with no git can get a mode too. In a workspace of whystack-ui, each folder right inside the workspace is a project, with git or without. A project that is no git repo can hold sub-projects: each git repo right inside it. Nothing else makes a sub-project, and only that one level counts. A git repo deeper down is no project. A linked git worktree is a worktree of its project: it can have its own mode, and "none" in it gives back the default settings of the project. Outside a workspace, the top is the top of the git repo, else the nearest folder with `.whystack/config.toml`, else the folder itself. The home folder gets no mode, as it holds the config of the whole computer. The project wins. Lists replace, except `inherit` and `[network] allow`, which add up. `.whystack/config.toml` holds the mode pick and the project's own changes. whystack hides none of these files from git: you decide what to commit. A switch takes out the keys of the old mode and keeps your own. Start a new agent session after a switch. Codex finds the top of a project by `.git` or `.whystack`, set by `project_root_markers` in `stack/agents/stack.toml`. Claude Code finds it by `.git` only and has no such key. So in a project with no git, start Claude in the top folder itself: a Claude session in a subfolder gets no mode. The Claude status line shows the mode of the project, and an arrow to a pick in `.whystack/config.toml` that is not applied yet. In a subfolder of a project with no git, it says that the mode is not loaded. `claude --settings <top>/.claude/settings.local.json` loads the mode settings in a subfolder too, but not the MCP servers of the mode.

`.whystack/config.toml` can change any Claude or Codex key, and the file can come from someone else, in git or from a setup script of the repo. Each file in a `.codex` folder needs the same approval before whystack trusts the repo in Codex. So `whystack mode` lists the keys of the file other than `mode`, and asks before it applies a file that this computer has not approved, tracked by git or not. With no terminal, it stops: read the file, then run `whystack mode <name> --yes`, `/mode <name> --yes`, or click "I read the file. Apply it" in whystack-ui.

A mode or profile can pick by name what it gets. A list that it leaves out means everything that the role offers. `whystack check` fails on a name that the role does not offer.

```toml
# stack/roles/marketing/config/cmo.toml
mcp = []                        # optional: the servers of stack/roles/core/mcp.json to keep. The role and tool servers come with their plugins
plugins = ["canva@claude-plugins-official"] # optional; a profile picks from the list in config/<role>.toml
[network]
allow = ["ads.example.com"]     # optional domains for agent shell commands
[claude]                        # optional keys for Claude, such as model or permissions
[codex]                         # optional keys for Codex, such as model or sandbox_mode
```

The plugins that the role file lists and the profile leaves out are off in the project.

## Stack config

`stack/agents/stack.toml` is one config for every agent harness. `whystack link` unpacks it into `~/.claude/settings.json` and `~/.codex/config.toml`. It sets only its own keys, so each computer keeps its model, permissions, projects, and env.

Agent shell commands run in a sandbox and reach only the listed domains. A role adds domains in its config. A project adds them in `[network] allow` in its `.whystack/config.toml`. `whystack allow <domain>` adds one.

## Commands

| Command | What it does |
| --- | --- |
| `whystack link` | Link the agent files, and the core skills and their tools, into this computer. A role is never linked to the computer. Unpack `stack.toml`. `--dry-run` writes nothing. |
| `whystack mode <name> [folder]` | Pick the mode of a project, with git or without. `none` removes it. No name shows the mode. `whystack use` is the old name, for one release. |
| `whystack allow <domain> [dir]` | Let agent shell commands in a project reach a domain. |
| `whystack migrate [--yes]` | Move an older setup, a clone with state in `~/.local/state/whystack`, into `~/.whystack`. Then it runs `whystack link` and applies the mode of each project again. In an older clone, the first run after the pull is `app/bin/whystack migrate`, because the old link points to `bin/whystack`, which is gone. |
| `whystack check` | Check every skill, config, link, and marketplace. CI runs it on each pull request to main that is ready for review. |
| `whystack status`, `whystack log` | Count local changes. Show the changelog of this computer. |
| `whystack stats` | Count how often agents loaded each skill in the last 30 days. |
| `whystack init [--default \| --empty \| --from <git URL or folder>] [folder]` | Make a stack, by default `~/.whystack`. See [A stack of your own](#a-stack-of-your-own). |
| `whystack ui` | Open whystack-ui. In a clone with no whystack-ui on PATH, it builds one with cargo first. |

`whystack link` puts the command in `~/.local/bin/whystack`. The installer puts it there too, in `~/.local/share/whystack`, with the skeleton and the default stack (`default/`) that `whystack init` copies. The command needs git, jq, python3 3.11 or later (for tomllib), and chezmoi.

## A stack of your own

`app/` works with any stack repo that keeps `roles/`, `tools/`, and `agents/` at its top. `whystack init` makes one, by default in `~/.whystack`, and whystack-ui runs the same command on first run. `--default` copies the default stack, `--empty` makes the bare stack from `app/skeleton/`, and `--from` clones your stack or links `~/.whystack` to its folder. The bare stack holds:

| Path | What it holds |
| --- | --- |
| `roles/core/` | The skills and MCP servers that every mode gets. Its plugin can have any name. The computer links it, so no role plugin depends on it. |
| `tools/` | Empty. A tool holds the skills and MCP servers of one outside program. |
| `agents/AGENTS.md`, `agents/claude/CLAUDE.md` | The rules that every agent reads. |
| `agents/stack.toml` | Empty. `whystack link` sets only the keys that you add. |
| `.claude-plugin/`, `.agents/plugins/` | Both marketplaces, named after the folder. |

Then make roles and profiles in whystack-ui, on the Roles page. A role gets a skill and `config/<role>.toml` of the same name. A profile gets `config/<profile>.toml` and a skill that loads only when called. `whystack link` leaves out each agent file that the stack does not have, such as the status line.

To install both commands and clone your stack into `~/.whystack` in one step: `curl -fsSL https://tools.whykothari.com/whystack/install.sh | bash -s -- --stack <git URL>`.

The installer downloads the release files from GitHub with no sign-in, so it works only while the whystack repo is public. While it is private, install from a clone: clone the repo with your GitHub access, then run `app/bin/whystack ui`, which builds whystack-ui with cargo.

## whystack-ui

whystack-ui is a local page that shows a stack and runs the `whystack` commands. One Rust binary serves it on macOS and Linux.

| View | Where | What it shows |
| --- | --- | --- |
| Manage | `127.0.0.1:4747` | The stack, the links on this computer, the agent providers it finds, projects, skill usage, and buttons for `whystack status`, `log`, `link`, and `check`. The providers list shows the last saved read at once, then reads each CLI again. Each provider card has buttons to install, sign in, sign out, and update it. The page also lists the public ACP registry. The sidebar footer has a Usage button and an update button, as in T3 Code. The update button checks the agent CLIs and desktop apps of the providers, and a pill above it names an update that is out. Each update runs through the installer that put the program there. Usage opens a modal: tokens and API cost estimates per provider, day, and model from the Claude Code and Codex session logs, with prices from the public LiteLLM list, the plan limits that `claude` and `codex` report, and the skill and tool counts. MCP servers shows each server per agent. `claude mcp list`, the Codex app-server, and `opencode mcp list` start each server and say if it answers. Antigravity lists its servers with `agy mcp list`, which says only if each one is on. Cursor, VS Code, and Copilot have no such check, so the page reads their settings files only. Sign-in runs `claude mcp` and `codex mcp` login and logout, so each agent keeps its own tokens. On a provider page, the list also holds the servers of the stack and the servers that only one agent has. Claude and Codex get a switch per server. For Claude it runs `claude mcp add-json --scope user` with the definition on stdin. When Claude refuses stdin, as inside a Claude Code session, the page passes the definition as an argument only when it has no secret field, and asks you to start whystack ui from a terminal otherwise. It runs `claude mcp remove` to turn it off; a server with an OAuth client of its own gets no off switch, as removing it deletes the client secret that Claude keeps. For Codex it sets `enabled` in `~/.codex/config.toml` and keeps the rest of the table, and a server that Codex lacks goes in as a new table there. The page keeps a copy of each server in its state folder, so an off server stays on the list. Secret values, such as headers, env values, arguments, and a URL with a query or a password, go in the Keychain, not in that copy. |
| Hosted | The public page | The stack on main, install steps, recent changes, and feedback forms |

On first run, whystack-ui asks "Use the default stack?": yes copies the default stack into `~/.whystack`, no starts an empty stack there, or you clone or link your own stack. The page runs `whystack init`, so the command and the page make the same home. Both commands look first in the whystack home, `~/.whystack` (or `$WHYSTACK_HOME`), and use it when it has `roles/`. An older stack saved in `~/.config/whystack/repo` still works until you have a home. It also asks for the folders that hold your projects. `--first-run` shows this page in a build from a clone, to test it with a scratch `HOME`.

The Projects page lists each folder in each workspace as a project, with its sub-projects. You can also add one project folder that is in no workspace, with git or without. Its explorer shows, edits, makes, and deletes only agent setup files, such as `AGENTS.md`, `CLAUDE.md`, `.mcp.json`, and the files in `.claude/` and `.codex/`. It never lists a file that looks like a secret, and it asks before a delete.

To run it from a clone: `cargo run --release --manifest-path app/ui/Cargo.toml`. To work on the page: `bacon --project app/ui`. It rebuilds after a Rust change, and the page reloads after a change in `app/ui/web/`.

A `v*` tag builds the release for macOS and Linux. Each push to main deploys the hosted page.

## Layout

Your whystack home, `~/.whystack` (`$WHYSTACK_HOME` overrides it), starts as a plain folder with no git, with the default stack or an empty one. Keep it in git yourself if you want to. A home made from your own stack, with `whystack init --from`, is a link to that stack or a clone of it.

```
~/.whystack/
  roles/ tools/ agents/ mods/   the stack, as in stack/ below
  .claude-plugin/ .agents/      the marketplaces of the home, named whystack-home
  state/                        machine files: plugin hashes, the changelog, whystack-ui data, workspaces
  projects/<path>/              what whystack mode needs to undo the mode of each project
```

This repo:

```
whystack/
  stack/
    roles/<role>/
      skills/<skill>/SKILL.md   Agent Skills format
      config/<name>.toml        one per role and sub-role
      plugin.json               Agent Plugins manifest
      mcp.json                  MCP servers of the role
    tools/<tool>/
      skills/<skill>/SKILL.md
      plugin.json
      mcp.json                  MCP servers of the tool
    agents/
      AGENTS.md                 global agent rules
      stack.toml                one config for every harness
      claude/                   status line, keybindings, privacy guard hook
      styles/                   output styles
    mods/                       Claude Code mods
  app/
    bin/whystack                the whystack command, bash 3.2
    skeleton/                   the bare stack that whystack init makes
    release/pack-default        packs stack/ as the default stack of each release
    ui/                         whystack-ui: Rust server in src/, page in web/
  .claude-plugin/               Claude marketplace: roles, tools, and mods
  .agents/plugins/              Codex marketplace: roles and tools
  skills.sh.json                tells npx skills where the roles and tools are
  .github/                      checks, hosted page, releases, issue forms
```

## How to

| Task | Do this |
| --- | --- |
| Add a skill | Put the folder in `stack/roles/<role>/skills/`, or in `stack/tools/<tool>/skills/` when it is about one outside program. Run `whystack check`. |
| Add a sub-role | In whystack-ui, open the role and make a profile. Or add its skill, invoke-only, and `config/<name>.toml`. Add a row to the team table of the role skill. |
| Add a task | Add `<task>.md` to the sub-role folder, and list it in the Task section of the sub-role. |
| Add a role | In whystack-ui, use New role on the Roles page. Or copy the shape of `stack/roles/marketing`, and add it to both marketplaces. |
| Add a tool | Copy the shape of `stack/tools/pen-design`. Add it to both marketplaces, and to `inherit` in the config of each role that uses it. Then run `whystack deps`. |
| Add an MCP server | Add it to the `mcp.json` of the tool, the role, or `stack/roles/core` when every role uses it. Use type `stdio` with a command from PATH, such as `npx`, or type `streamable-http`. Put no secrets in it. |
| Change a harness setting | Edit `stack/agents/stack.toml`. Run `whystack link`. |
| Let agents reach a domain | In the project, run `whystack allow <domain>`. It goes into `.whystack/config.toml`. |
| Test a new model | Run `/eval`. The candidates stay blind, and a judge from another model family scores them. |

## Licence

[MIT](LICENSE). Some skills and mods are adapted from other projects. Each keeps its own `LICENSE`.
