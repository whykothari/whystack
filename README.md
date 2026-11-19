# whystack

This is my very opinionated agentic stack of plugins, skills and tools organized as job roles. Each role holds the skills, standards, quality bar, and config of one job. It works in every agent that reads Agent Skills.

```mermaid
flowchart LR
  subgraph ws["whystack"]
    subgraph roles["roles/"]
      core["core"]
      eng["engineering"] --> fe["frontend"]
      eng["engineering"] --> be["backend"]
      mkt["marketing"] --> cw["copywriter"]
      mkt --> seo["seo-analyst"]
      dsg["design"] --> uiux["ui-ux"]
      core --> dsg
      core --> eng
      core --> mkt
    end
    subgraph tools["tools/"]
      pen["pen-design"]
    end
    dsg -. "uses" .-> pen
    agents["agents/<br/>AGENTS.md, styles,<br/>stack.toml for every harness"]
    mods["mods/<br/>Claude Code mods"]
  end
  ws -- "whystack link" --> mac["This Mac<br/>~/.agents/skills  ~/.claude  ~/.codex"]
  mac -- "whystack use engineering" --> repo["Any project repo<br/>git-excluded local config"]
```

## Roles

| Role | Sub-roles | Task skills |
| --- | --- | --- |
| core | every role gets these | Load by themselves: grilling, lingo, unslop, and humanizer for outbound text. Call when needed: automate-me, bro, correct, eval, find-skills, grill-me, handoff, how, in-your-own-words, ketchup, reflect, show-me-your-work, teach, why |
| design | ui-ux | none |
| engineering | software-engineer | benchmark-checklist, blast-radius, brainstorming, git-guardrails-claude-code, pr, research, tdd, technical-writing, to-spec, why-mode, wizard |
| marketing | cmo, copywriter, seo-analyst | logo |

## Tools

| Tool | Skills | Used by |
| --- | --- | --- |
| pen-design | pen-design | design |

A tool holds everything about one outside program or service: its skills and its MCP servers. Each tool is its own plugin. A role lists the tools it uses in `dependencies` in `.claude-plugin/marketplace.json`, so Claude installs them with the role, and `whystack link` and `whystack use` add them too. Codex has no plugin dependencies, so add each tool plugin there by hand.

A role skill (`marketing`) holds the shared standards and quality bar and routes to its sub-roles. It loads by itself when a request fits. A sub-role skill (`copywriter`) loads only when you call it or when its role reads it, so it costs no context until then. It loads its role first. A task file in a sub-role folder (`copywriter/headline.md`) loads only for that task.

## Use a role

| Where | Do this |
| --- | --- |
| Any session, any agent | Ask in plain words, or call a sub-role with a task: `/copywriter headline` in Claude, `$copywriter headline` in Codex. |
| A project, with the role's config | In the repo: `whystack use software-engineer`. Then start a new session there, in the desktop app or the CLI. |
| Stop | `whystack use none` |

`whystack use` merges `config/<role>.toml` and `config/<sub-role>.toml`, and writes them as local files that git never sees: `.claude/settings.local.json` and `.codex/config.toml`, both listed in `.git/info/exclude`. It also adds the MCP servers from `roles/core/mcp.json`, the role's `mcp.json`, and the `mcp.json` of each tool that the role uses: to Claude at local scope, which Claude keeps in `~/.claude.json`, and to `.codex/config.toml`. The repo keeps only its own project context.

```toml
# roles/marketing/config/cmo.toml
[network]
allow = ["ads.example.com"]     # optional domains for agent shell commands
[claude]                        # optional keys for Claude, such as model or permissions
[codex]                         # optional keys for Codex, such as model or sandbox_mode
```

## Stack config

`agents/stack.toml` is one config for every agent harness. `whystack link` unpacks it into `~/.claude/settings.json` and `~/.codex/config.toml`. It sets only its own keys, so each Mac keeps its model, permissions, projects, and env. A key that more than one harness has goes in a generic section, such as `[ui]` or `[network]`. A key that only one harness has goes in `[claude]` or `[codex]`.

Agent shell commands run in a sandbox and reach only the listed domains. The stack list starts empty. A role adds domains in its config, and a project in its own `.agents/stack.toml`, which the project commits. `whystack allow <domain>` adds one. When you tell Claude "don't ask again" for a domain, `whystack sync` copies it into the project file.

## Install

| Who | Command |
| --- | --- |
| Me, on my Macs | `whystack link --roles "core engineering marketing"` links the agent files and the skills of these roles. |
| Anyone, any agent | `npx skills add whykothari/whystack` |
| Anyone, one role as a plugin in Claude | `/plugin marketplace add whykothari/whystack`, then `/plugin install marketing@whystack`. Claude also installs `whystack@whystack`, the shared skills. |
| Anyone, one role as a plugin in Codex | `codex plugin marketplace add whykothari/whystack`, then `codex plugin add marketing@whystack`. Codex has no plugin dependencies, so also run `codex plugin add whystack@whystack` for the shared skills. |
| Anyone, one role as a plugin in another agent | Install `roles/core` (`whystack`), the role folder, and the folder of each tool that the role uses. Each is an Agent Plugins package with `plugin.json`, `skills/`, and `mcp.json`. |

On my Macs I use links only, never the plugins, so no skill shows twice.

The Claude plugins `whystack-company`, `whystack-engineering`, and `whystack-marketing` are now `whystack`, `engineering`, and `marketing`. If Claude says that an old name is not cached, install the new name once, for example `/plugin install engineering@whystack`.

## Commands

| Command | What it does |
| --- | --- |
| `whystack use <role> [dir]` | Apply a role or sub-role config to a repo. `none` removes it. |
| `whystack allow <domain> [dir]` | Let agent shell commands in a project reach a domain. |
| `whystack check` | Check every skill and config. The GitHub check runs it on each push. |
| `whystack stats` | Count how often agents loaded each skill in the last 30 days. |
| `whystack link --roles "<roles>"` | Link the agent files, the skills of these roles, and the skills of the tools they use into this Mac, and unpack `agents/stack.toml`. `--dry-run` shows the unpack and writes nothing. |
| `whystack sync` | Find whystack changes on this Mac, commit them, pull, push, and link again. |
| `whystack status`, `whystack log` | Count local changes, show the changelog of this Mac. |

## whystack-ui

`ui/` is whystack-ui, a page that shows the stack. One Rust binary serves it on macOS and Linux.

| View | Where | What it shows |
| --- | --- | --- |
| Hosted | The public page | The stack on main, install steps, recent changes, and feedback forms. |
| Manage | `localhost:4747` | The stack, the links on this computer, projects, skill usage, and buttons for `whystack status`, `log`, `link`, and `check`. |
| Dev | `localhost:4747`, with a dev code | Diffs between branches, lint marks, and each file. |

Run it from the clone with `cargo run --release --manifest-path ui/Cargo.toml`. To work on the page, run `bacon --project ui`. It rebuilds after a Rust change, and the page reloads after a change in `ui/web/`.

The dev code only hides the dev view. The binary holds a salted PBKDF2 hash of each code in `ui/src/devs.json`, and keeps a dev's code in `~/.config/whystack/dev-code`.

A `v*` tag builds the release for macOS and Linux. Each push to main deploys the hosted page.

## Layout

```
whystack/
  roles/<role>/
    skills/<skill>/SKILL.md   Agent Skills format
    config/<name>.toml        one per role and sub-role
    plugin.json               Agent Plugins manifest
    mcp.json                  MCP servers of the plugin, Agent Plugins format
  tools/<tool>/
    skills/<skill>/SKILL.md   Agent Skills format
    plugin.json               Agent Plugins manifest
    mcp.json                  MCP servers of the tool
  agents/
    AGENTS.md                 my global agent rules
    stack.toml                one config for every harness
    claude/                   Claude files: status line, keybindings, privacy guard
    styles/                   output styles
  mods/                       Claude Code mods
  ui/                         whystack-ui: Rust server in src/, page in web/
  bin/whystack
  .github/                    checks, hosted page, releases, issue forms
  .claude-plugin/             Claude marketplace: role and tool plugins, and mods
  .agents/plugins/            Codex marketplace: role and tool plugins only
  skills.sh.json              tells npx skills where the roles and tools are
```

## How to

| Task | Do this |
| --- | --- |
| Add a skill | Put the folder in `roles/<role>/skills/`, or in `tools/<tool>/skills/` when it is about one outside program. Run `whystack check`. |
| Change a harness setting | Edit `agents/stack.toml`. Run `whystack link`. |
| Let agents reach a domain | In the project: `whystack allow <domain>`. Commit `.agents/stack.toml`. |
| Add a sub-role | Add its skill, invoke-only, and `config/<name>.toml`. Add a row to the role skill's team table. |
| Add a task | Add `<task>.md` to the sub-role folder and list it in the sub-role's Task section. |
| Add a role | Ask first. Copy the shape of `roles/marketing`. |
| Add a tool | Copy the shape of `tools/pen-design`. Add it to both marketplaces, and add it to the `dependencies` of each role that uses it. |
| Add a whystack-ui dev | Run `cargo run --manifest-path ui/Cargo.toml -- --new-dev <username>`. Give the code to the dev. Add the printed entry to `ui/src/devs.json`, then tag a release. |
| Test a new model | Run `/eval`. Candidates stay blind, and a judge from another model family scores them. |
| Add an MCP server | Add it to `tools/<tool>/mcp.json` when it belongs to one tool, to `roles/<role>/mcp.json`, or to `roles/core/mcp.json` when every role uses it. Use type `stdio` with a command from PATH, such as `npx`, or type `streamable-http`. The MCP check in `bin/whystack` lists the rules. Put no secrets in it. |

## Licence

[MIT](LICENSE). Some skills and mods are adapted from other projects. Each keeps its own `LICENSE`.
