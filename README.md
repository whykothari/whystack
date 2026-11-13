# whystack

My agentic setup, organised as a company. Each role holds the skills, standards, quality bar, and config of one job. It works in every agent that reads Agent Skills, and it has config for Claude Code and Codex.

```mermaid
flowchart LR
  subgraph ws["whystack · public"]
    roles["roles/<br/>company, engineering, marketing"]
    agents["agents/<br/>AGENTS.md, styles,<br/>Claude + Codex prefs"]
    mods["mods/<br/>Claude Code mods"]
  end
  me["why-me · private<br/>my taste per role"]
  setup["why-setup · private<br/>chezmoi, zsh, git, Brewfile"]
  setup -- "chezmoi apply links" --> mac["This Mac<br/>~/.agents/skills  ~/.claude  ~/.codex"]
  ws --> mac
  me --> mac
  mac -- "whystack use engineering" --> repo["Any project repo<br/>git-excluded local config"]
```

## Roles

| Role | Sub-roles | Task skills |
| --- | --- | --- |
| company | every role gets these | bro, eval, find-skills, grill-me, grilling, handoff, how, humanizer, lingo, reflect, correct, automate-me, save-taste, show, show-me-your-work, unslop, why |
| engineering | software-engineer | blast-radius |
| marketing | cmo, copywriter, seo-analyst | logo |

A role skill (`marketing`) holds the shared standards and quality bar and routes to its sub-roles. It loads by itself when a request fits. A sub-role skill (`copywriter`) loads only when you call it or when its role reads it, so it costs no context until then. It loads its role first. A task file in a sub-role folder (`copywriter/headline.md`) loads only for that task. My own preferences live in why-me as `<role>-taste`, and they win over the role.

## Use a role

| Where | Do this |
| --- | --- |
| Any session, any agent | Ask in plain words, or call a sub-role with a task: `/copywriter headline` in Claude, `$copywriter headline` in Codex. |
| A project, with the role's config | In the repo: `whystack use software-engineer`. Then start a new session there, in the desktop app or the CLI. |
| Stop | `whystack use none` |

`whystack use` merges `config/<role>.toml` and `config/<sub-role>.toml`, adds the MCP servers from `roles/company/mcp.json` and the role's `mcp.json`, and writes them as local files that git never sees: `.claude/settings.local.json` and `.codex/config.toml`, both listed in `.git/info/exclude`. The repo keeps only its own project context.

```toml
# roles/marketing/config/cmo.toml
[claude]                        # optional keys for Claude, such as model or permissions
[codex]                         # optional keys for Codex, such as model or sandbox_mode
```

## Install

| Who | Command |
| --- | --- |
| Me, on my Macs | why-setup runs `chezmoi apply`, which links the roles of the profile. |
| Anyone, any agent | `npx skills add whykothari/whystack` |
| Anyone, one role as a plugin in Claude | `/plugin marketplace add whykothari/whystack`, then `/plugin install marketing@whystack`. Claude also installs `whystack@whystack`, the shared skills. |
| Anyone, one role as a plugin in Codex | `codex plugin marketplace add whykothari/whystack`, then `codex plugin add marketing@whystack`. Codex has no plugin dependencies, so it installs `whystack@whystack` by default. Keep it enabled. |
| Anyone, one role as a plugin in another agent | Install `roles/company` (`whystack`) and the role folder. Each is an Agent Plugins package with `plugin.json`, `skills/`, and `mcp.json`. |

On my Macs I use links only, never the plugins, so no skill shows twice.

## Commands

| Command | What it does |
| --- | --- |
| `whystack use <role> [dir]` | Apply a role or sub-role config to a repo. `none` removes it. |
| `whystack check` | Check every skill and config. The GitHub check runs it on each push. |
| `whystack stats` | Count how often agents loaded each skill in the last 30 days. |
| `whystack sync` | Sync this Mac with whystack, why-setup, and why-me. |
| `whystack status`, `whystack log` | Count local changes, show the changelog of this Mac. |

## Layout

```
whystack/
  roles/<role>/
    skills/<skill>/SKILL.md   Agent Skills format
    config/<name>.toml        one per role and sub-role
    plugin.json               Agent Plugins manifest
    mcp.json                  MCP servers of the plugin, Agent Plugins format
  agents/
    AGENTS.md                 my global agent rules
    claude/  codex/           prefs with only the keys I set
    styles/                   output styles
  mods/                       Claude Code mods
  bin/whystack
  .claude-plugin/             Claude marketplace: role plugins and mods
  .agents/plugins/            Codex marketplace: role plugins only
  skills.sh.json              tells npx skills where the roles are
```

## How to

| Task | Do this |
| --- | --- |
| Add a skill | Put the folder in `roles/<role>/skills/`. Run `whystack check`. |
| Add a sub-role | Add its skill, invoke-only, and `config/<name>.toml`. Add a row to the role skill's team table. |
| Add a task | Add `<task>.md` to the sub-role folder and list it in the sub-role's Task section. |
| Add a role | Ask first. Copy the shape of `roles/marketing`, then add it to a profile in why-setup. |
| Save a preference | Run `/save-taste`. It opens a pull request in why-me. |
| Test a new model | Run `/eval`. Candidates stay blind, and a judge from another model family scores them. |
| Add an MCP server | Add it to `roles/<role>/mcp.json`, or to `roles/company/mcp.json` when every role uses it. Use type `stdio` or `streamable-http`, because Codex has no SSE transport. Put no secrets in it. |

## Licence

[MIT](LICENSE). Some skills and mods are adapted from other projects. Each keeps its own `LICENSE`.
