# whystack

My agent stack: skills, standards, and config, organized as job roles. It works in every agent that reads Agent Skills, such as Claude Code and Codex.

The repo has two parts:

- `stack/` is the stack itself: roles, tools, agent config, and Claude Code mods.
- `app/` manages a stack: the `whystack` command and whystack-ui, a local page. They work with this stack or with a stack repo of your own.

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
  cli -- "whystack use engineering" --> project["A project<br/>local config, git never sees it"]
```

## Get started

| You want to | Do this |
| --- | --- |
| Use the skills in any agent | `npx skills add whykothari/whystack` |
| Install one role as a Claude plugin | `/plugin marketplace add whykothari/whystack`, then `/plugin install marketing@whystack` |
| Install one role as a Codex plugin | `codex plugin marketplace add whykothari/whystack`, then `codex plugin add marketing@whystack` and `codex plugin add whystack@whystack` |
| Link the whole stack into your computer | Clone the repo, then run `app/bin/whystack link --roles "core engineering marketing"` |
| See and manage the stack in a page | Run whystack-ui. See [whystack-ui](#whystack-ui). |

Claude installs `whystack@whystack`, the core skills, with each role. Codex has no plugin dependencies, so add it by hand. In another agent, install `stack/roles/core`, the role folder, and the folder of each tool that the role uses. Each is an Agent Plugins package.

Use the links or the plugins on one computer, not both, so no skill shows twice.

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

A tool holds the skills and MCP servers for one outside program or service. Each tool is its own plugin. A role lists its tools in `dependencies` in `.claude-plugin/marketplace.json`, so Claude, `whystack link`, and `whystack use` add them with the role.

## Use a role

| Where | Do this |
| --- | --- |
| Any session | Ask in plain words, or call a sub-role with a task: `/copywriter headline` in Claude, `$copywriter headline` in Codex. |
| A project | In the repo, run `whystack use software-engineer`, then start a new session there. |
| Stop | `whystack use none` |

`whystack use` merges `config/<role>.toml` and `config/<sub-role>.toml` into `.claude/settings.local.json` and `.codex/config.toml`. It lists both files in `.git/info/exclude`, so git never sees them. It also adds the MCP servers of core, the role, and each tool that the role uses.

```toml
# stack/roles/marketing/config/cmo.toml
[network]
allow = ["ads.example.com"]     # optional domains for agent shell commands
[claude]                        # optional keys for Claude, such as model or permissions
[codex]                         # optional keys for Codex, such as model or sandbox_mode
```

## Stack config

`stack/agents/stack.toml` is one config for every agent harness. `whystack link` unpacks it into `~/.claude/settings.json` and `~/.codex/config.toml`. It sets only its own keys, so each computer keeps its model, permissions, projects, and env.

Agent shell commands run in a sandbox and reach only the listed domains. A role adds domains in its config. A project adds them in its own `.agents/stack.toml`, which it commits. `whystack allow <domain>` adds one. `whystack sync` copies each domain that you allowed in Claude into the project file.

## Commands

| Command | What it does |
| --- | --- |
| `whystack link --roles "<roles>"` | Link the agent files, and the skills of these roles and their tools, into this computer. Unpack `stack.toml`. `--dry-run` writes nothing. |
| `whystack use <role> [dir]` | Apply a role or sub-role config to a project. `none` removes it. |
| `whystack allow <domain> [dir]` | Let agent shell commands in a project reach a domain. |
| `whystack check` | Check every skill, config, link, and marketplace. CI runs it on each push. |
| `whystack sync` | Commit the stack changes on this computer, pull, push, and link again. |
| `whystack status`, `whystack log` | Count local changes. Show the changelog of this computer. |
| `whystack stats` | Count how often agents loaded each skill in the last 30 days. |

`whystack link` puts the command in `~/.local/bin/whystack`.

## whystack-ui

whystack-ui is a local page that shows a stack and runs the `whystack` commands. One Rust binary serves it on macOS and Linux.

| View | Where | What it shows |
| --- | --- | --- |
| Manage | `localhost:4747` | The stack, the links on this computer, the agent providers it finds, projects, skill usage, and buttons for `whystack status`, `log`, `link`, and `check`. MCP sign-in runs `claude mcp` and `codex mcp` login, logout, and list, so each agent keeps its own tokens. |
| Dev | `localhost:4747`, with a dev code | Diffs between branches, lint marks, and each file |
| Hosted | The public page | The stack on main, install steps, recent changes, and feedback forms |

On first run, whystack-ui asks for a folder. Give it a whystack clone, or a stack repo of your own with `roles/`, `tools/`, and `agents/` at its top. It saves the folder in `~/.config/whystack/repo`, and the `whystack` command reads the same file.

To run it from a clone: `cargo run --release --manifest-path app/ui/Cargo.toml`. To work on the page: `bacon --project app/ui`. It rebuilds after a Rust change, and the page reloads after a change in `app/ui/web/`.

The dev code only hides the dev view. The binary holds a salted PBKDF2 hash of each code in `app/ui/src/devs.json`.

A `v*` tag builds the release for macOS and Linux. Each push to main deploys the hosted page.

## Layout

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
| Add a sub-role | Add its skill, invoke-only, and `config/<name>.toml`. Add a row to the team table of the role skill. |
| Add a task | Add `<task>.md` to the sub-role folder, and list it in the Task section of the sub-role. |
| Add a role | Copy the shape of `stack/roles/marketing`. Add it to both marketplaces. |
| Add a tool | Copy the shape of `stack/tools/pen-design`. Add it to both marketplaces, and to the `dependencies` of each role that uses it. |
| Add an MCP server | Add it to the `mcp.json` of the tool, the role, or `stack/roles/core` when every role uses it. Use type `stdio` with a command from PATH, such as `npx`, or type `streamable-http`. Put no secrets in it. |
| Change a harness setting | Edit `stack/agents/stack.toml`. Run `whystack link`. |
| Let agents reach a domain | In the project, run `whystack allow <domain>`. Commit `.agents/stack.toml`. |
| Test a new model | Run `/eval`. The candidates stay blind, and a judge from another model family scores them. |
| Add a whystack-ui dev | Run `cargo run --manifest-path app/ui/Cargo.toml -- --new-dev <username>`. Give the code to the dev. Add the printed entry to `app/ui/src/devs.json`, then tag a release. |

## Licence

[MIT](LICENSE). Some skills and mods are adapted from other projects. Each keeps its own `LICENSE`.
