# whystack core architecture

This document is the target design for the code in `app/`. The owner settled it in a design review in November 2026. The code does not have this shape yet. A UI change and a set of moves will bring it there, one PR per step.

## Why whystack exists

whystack has two equal jobs:

- Keep one stack for every agent and every project.
- Give one control panel for the agents on this Mac, their MCP servers, their updates, and the projects.

Usage, limits, prices, and tokens are a support view. They do not shape the core.

The typical user is one technical person, alone, with 2 to 4 agents. The owner is the first user, but every part must work for a stranger with `~/.whystack`. The page must do every job with no terminal.

The user picks a mode and checks limits each day. The user edits the stack and updates agents each week. A user stops when whystack is too slow to change, when it breaks the agents, or when it is too much work to keep current.

## Layers

```mermaid
flowchart TD
  cli["whystack (app/cli)<br/>face, no rules"]
  ui["whystack-ui (app/ui)<br/>face, no rules"]
  subgraph core["app/core: 5 domains"]
    stack["stack<br/>load, resolve, check"]
    projects["projects<br/>picks, machine state"]
    engine["engine<br/>plan, apply, undo"]
    providers["providers<br/>installs, sign-in, updates"]
    health["health<br/>install, doctor, migrate"]
  end
  subgraph low["Low level"]
    adapters["Adapters<br/>per-agent code"]
    table["Agent table<br/>one row per agent"]
    base["Base<br/>runner, writer, store"]
  end
  subgraph outside["Outside whystack"]
    stackfiles["stack/<br/>plain files in git"]
    agentdirs["Agent folders<br/>~/.claude, ~/.codex, ~/.agents"]
    projfiles["Project files<br/>.whystack/config.toml"]
    state["State<br/>SQLite, Keychain"]
  end
  cli --> core
  ui --> core
  core --> low
  low --> outside
```

### Faces

There are two programs, `whystack` (the CLI) and `whystack-ui` (the local page). Both are Rust. Both depend on the core library in one Cargo workspace. A face has no rules. It shows data, asks the user, and calls the core.

### Domains

| Domain | Owns | First doc line |
| --- | --- | --- |
| `core/stack` | Roles, tools, modes, and `stack.toml`. It loads, resolves, and checks them. It is the one home for each stack rule. | The stack, as plain files in git. |
| `core/projects` | Projects, sub-projects, workspaces, and the machine as one target. It keeps the picks of each project. | Where a stack goes. |
| `core/engine` | Every write to an agent folder or a project. It plans, applies, records, and undoes. | The only part that changes a project or the machine. |
| `core/providers` | Agent acts: detect, install, update, sign-in, and auth state. Usage and prices are a support view here. | The agents on this Mac. |
| `core/health` | `init`, `self_update`, `doctor`, `migrate`, `purge`, and `cleanup`. | whystack's own install, updates, and health. |

Call rules:

- A face calls domains. A domain never calls a face.
- Engine may call Providers. Providers never calls Engine.
- Stack is outside Engine. Git is the undo of the stack.

### Low level

- Adapters: the special code for each agent. Engine adapters own the files that whystack writes for an agent. Providers adapters own the acts of an agent.
- Agent table: Rust code with one row per agent: provider, product, binary, and paths.
- Base: shared parts that name no agent. A test checks this. Base holds:
  - the runner, which starts outside programs
  - the safe writer: atomic write, backup, record
  - the store: SQLite through `rusqlite`
  - the Keychain, toml, and a web client
  - lanes: a queue by key, so two jobs on one installer do not run at the same time

## Engine flow

```mermaid
flowchart TD
  s["Stack<br/>mode files"] --> plan
  p["Projects<br/>mcp_off, agents_off"] --> plan
  pr["Providers<br/>installed agents, auth"] --> plan
  plan["Plan<br/>files + sum"] --> approve["Approve<br/>the face asks the user"]
  approve --> apply["Apply<br/>back up, write, all or nothing"]
  apply --> record["Record<br/>whystack.db"]
  undo["Undo<br/>newest row only"] --> record
```

1. Engine asks Providers which agents are installed. It plans writes for all of them.
2. Each Engine adapter lists what it can write. Claude and Codex get all. Copilot CLI and Cursor CLI get MCP off only. Other agents get only the shared `~/.agents` files, marked "skills only".
3. The plan has a sum. The face shows the files and asks the user. The apply sends the sum back. If a file changed after the plan, Engine plans again and asks again.
4. Apply backs up each file, writes all or nothing, and records the result.
5. If the plan needs an MCP sign-in, Engine asks Providers to start it. The face confirms first.
6. Undo reverses the files and the record of the newest row.
7. An update reuses the agent set of the last record.

`whystack link` and `whystack mode` both call `engine::apply` after `engine::plan`. `--dry-run` stops after the plan.

### Per-project choices

The user can untick an MCP server or an agent in Pick a mode. Both unticks live in the project file `.whystack/config.toml`, as `mcp_off` and `agents_off`, because they are per use case. The next pick keeps both. The engine record still logs what each apply wrote.

### Pick a mode on the page

The steps on the page map to Engine:

| Page step | Engine |
| --- | --- |
| Project | Choose the target. |
| Mode | Next runs the plan. It changes nothing. |
| Settings | Only when the project has a config. Cancel, Merge, or Override is a plan input. |
| Apply | Send the sum. Apply all or nothing. |
| Done, or "Something broke" | Show the record, with Undo. |

A pick in a project can also change `~/.codex/config.toml` and `~/.claude.json`. The plan must show these files.

## State, history, and undo

- Machine state goes in `~/.whystack/state/whystack.db` (SQLite). Engine records and old file copies go there, per project. This replaces the one-step undo files in `~/.whystack/projects/<project>/`.
- Secrets stay in the macOS Keychain. They never go in the store, a log, or program args.
- whystack makes a daily copy of the store. Agents get deny rules on the state folder.
- The stack stays plain files in git.

History map (proposed, not yet confirmed by the owner):

| Page | Shows | Action |
| --- | --- | --- |
| Projects, This computer | Engine records of mode changes | Undo on the newest row |
| Updates | Provider jobs, by lane | Retry, Cancel, no undo |
| What changed | Stack commits on `main` | None |

One restart rule for Engine and Providers: nothing starts again by itself after a restart. Update jobs move from `update-jobs-<port>.json` to the store.

## Runner rules

Base has one runner. It has 5 rules:

1. No shell. A command is a list of args.
2. Secrets go on stdin only.
3. A time limit stops the whole process group.
4. One error type.
5. One log line for each act.

Free parts: one program lookup, a folder field in the spec, UTF-8 decode, and one test for each rule. Cut until a need comes: an env allow list and an output cap.

An install script runs as a file. The runner downloads `install.sh` to a temp file, then runs `/bin/bash <file>`. This replaces the `bash -c` call in `app/ui/src/updates.rs`.

## Shipping

- One release tag ships both programs. The installer and `self_update` replace both.
- Each program checks the version of the other at start. `doctor` explains a mismatch.
- `whystack ui` starts `whystack-ui` and opens the page.
- `app/bin/whystack` stays at its path, so `whystack migrate` works for an old clone.

## Folders

```text
app/
  core/     the library: 5 domains, adapters, agent table, base
  cli/      the whystack program
  ui/       the whystack-ui program and its web files
  bin/      the bash CLI, until the Rust CLI replaces it
stack/      roles, tools, agents, mods
```

This matches the `crates/` habit of uv and Zed. Pages keep names by what the user sees. A page may call more than one domain.

## Code rules

- A file has at most 400 lines.
- Each file starts with one doc line that says what it holds.
- Rust std only, with no async. Add a crate only with the owner's yes and a row in `app/ui/DEPENDENCIES.md`.
- A stack rule has one home, in `core/stack`. A move from bash to Rust keeps a compare test until the bash code goes.

## Known gaps

- Pick a mode has no agent list yet, so the user cannot untick an agent.
- Pick a mode cannot start an MCP sign-in.
- These files are over 400 lines: `app/bin/whystack` (2,133), `app/ui/src/updates.rs` (1,474), `app/ui/web/updaterun.js` (1,041), `app/ui/web/pickmode.js` (811), `app/ui/src/modediff.rs` (614), and `app/ui/web/welcome.js` (409).
- `app/ui/src/updates.rs` runs install strings with `bash -c`.
