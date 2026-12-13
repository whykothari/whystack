# whystack core architecture

This document is the target design for the code in `crates/`, `plugins/`, `bin/`, and `tests/`. The owner settled it in a design review in November 2026. The 7 steps in the order of work below gave the code this shape.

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
  cli["whystack (crates/cli)<br/>face, no rules"]
  ui["whystack-ui (crates/ui)<br/>face, no rules"]
  mcp["whystack-mcp (crates/mcp)<br/>face, no rules"]
  subgraph core["5 domains, one crate each"]
    stack["stack<br/>load, resolve, check"]
    projects["projects<br/>picks, machine state"]
    engine["engine<br/>plan, apply, undo"]
    providers["providers<br/>installs, sign-in, updates"]
    health["health<br/>install, doctor, purge"]
  end
  subgraph low["Low level"]
    adapters["Adapters<br/>per-agent code, in engine and providers"]
    table["Agent table<br/>one row per agent"]
    base["Base (crates/base)<br/>runner, writer, store"]
  end
  subgraph outside["Outside whystack"]
    stackfiles["stack/<br/>plain files in git"]
    agentdirs["Agent folders<br/>~/.claude, ~/.codex, ~/.agents"]
    projfiles["Project files<br/>.whystack/config.toml"]
    state["State<br/>SQLite, Keychain"]
  end
  cli --> core
  ui --> core
  mcp --> core
  core --> low
  low --> outside
```

### Faces

There are three programs: `whystack` (the CLI), `whystack-ui` (the local page), and `whystack-mcp` (the server for agents). All are Rust. Each depends on the domain crates in one Cargo workspace, whose `Cargo.toml` is at the top of the repo, as in uv and Zed. A face has no rules. It shows data, asks the user, and calls a domain.

The face for agents is `whystack-mcp`, the MCP server in `crates/mcp`. It works like the servers of Canva, GitHub, and Supabase:

- Each tool has a tier in one table: read, write, or risky. The tier sets the standard MCP marks (`readOnlyHint`, `destructiveHint`). Write and risky tools also set `anthropic/requiresUserInteraction`, so Claude Code asks the user before each call, also in auto mode. For Codex, `whystack link` writes `default_tools_approval_mode = "writes"` on the whystack server of the plugin, so Codex asks before each tool that is not read-only. Without it, Codex runs an apply tool with no ask.
- A change takes two calls. `plan` changes nothing and returns the plan and its sum. An apply tool (`mode_apply` or `link_apply`) writes only when the files still match that sum.
- `whystack-mcp` offers only the read tools. `whystack-mcp --write` adds the apply tools. The plugin starts it with `--write`.
- The plugin starts `whystack-mcp` from PATH. The installer puts the program in `~/.local/bin`. In a clone, the starter builds it together with whystack-cli, and `whystack link` links it into `~/.local/bin`.
- A bypass mode skips every ask. Claude Code still asks for a tool with `anthropic/requiresUserInteraction`. agy with `--dangerously-skip-permissions` and Codex with its bypass flag do not. The sum still stops a write to files that changed after the plan.

The plugin in `plugins/whystack` brings the server to an agent. It holds `mcp.json` (and `mcp_config.json` for agy) and the `whystack` skill. The skill stays, because only Claude Code has mods. `plugins/whystack-mod` is a second plugin, `whystack-mod`, for Claude Code only. Its mod in `hooks/` adds `/whystack-mod`, a status pane, and `/mode`. It is a separate plugin, because Claude Code refuses a mod command with the name of a skill of the same plugin, such as `/whystack` next to `/whystack:whystack`. Each part tells the agent to use the MCP tools and never the CLI for a change, and to run `whystack ui` when it has no tools. The marketplace files at the top of this repo list it as `whystack` in the marketplace `whystack-plugins`. The Claude marketplace also lists `whystack-mod`. The stack marketplace has the name `whystack`, and a harness keeps one marketplace per name. The release packs the marketplace files and `plugins/` next to the whystack command. `whystack link` adds that folder, or the clone, as the marketplace in Claude and Codex, so it downloads nothing. It installs the plugin, and `whystack-mod` in Claude. The release writes its tag as the version of both plugins. When the installed version differs, link runs `claude plugin update`, and `codex plugin add` again. These installs and updates are `Try` acts: a failure prints a warning, and the apply goes on. agy installs it from a folder: `agy plugin install plugins/whystack`.

An agent shell cannot change whystack around the server. The harness sandbox lets a shell write only in its project and temp folders, so a CLI write fails on `~/.whystack/state` and names the MCP tools. A change to `.whystack/config.toml` still needs the user's approval, as before.

### Domains

| Domain | Owns | In one line |
| --- | --- | --- |
| `crates/stack` | Roles, tools, modes, skills, hooks, and `stack.toml`. It loads, resolves, and checks them. It is the one home for each stack rule. | The stack: roles, tools, and modes, as plain files. |
| `crates/projects` | Projects, sub-projects, workspaces, and the machine as one target. It reads the mode of each project from the `project_modes` table of Engine, through a reader that each program sets at start. | Where a stack goes. |
| `crates/engine` | Every write to an agent folder or a project. It plans, applies, records, and undoes. It keeps the picks of each project in `project_modes`. | The only part that changes a project or the machine. |
| `crates/providers` | Agent acts: detect, install, update, sign-in, and auth state. Usage and prices are a support view here. | The agents on this computer. |
| `crates/health` | `init`, `self_update`, `doctor`, `purge`, and `cleanup`. | whystack's own install, updates, and health. |

Call rules:

- A face calls domains. A domain never calls a face.
- Each domain is one crate. Its `Cargo.toml` lists only the domains below it, so Cargo refuses a call in the wrong direction. The order is base, stack, projects, providers, engine, health.
- Engine may call Providers. Providers never calls Engine.
- Stack is outside Engine. In a cloned stack, git is the undo of the stack. A stack folder with no git, linked with `whystack init --from`, has no undo for a stack edit. The page says so before it saves.
- Health and Providers write no project file and no agent folder by themselves. `purge` calls `engine::apply` for such a write. `init` writes only the whystack home. A sign-in writes only through the agent's own command, so the agent keeps its own token.
- A page edit outside the stack, such as a workspace list file or an MCP server in `~/.codex/config.toml`, is an Engine job too: `Edit`. It gets a plan, a record, and an Undo, as a mode change does.
- An MCP server inside an app, such as Pencil, stays app-managed. Engine reads it from the agent config and never writes it.

### Stack layouts

`crates/stack` loads a stack from one of 2 roots. Both have the same shape: `roles/`, `tools/`, `agents/`, and both marketplaces at the top.

| Setup | Stack root | Stack undo |
| --- | --- | --- |
| Clone of this repo | `stack/`, a clone of whystack-default | git |
| Home | `~/.whystack/stack`: a clone of a stack repo, a link to a stack folder, or a bare stack | git, else none |

### Project rules

`crates/projects` finds the target of a pick. These rules come from `AGENTS.md`:

- In a workspace, each folder right inside it is a project, with git or without.
- In a project that is no git repo, a git repo right inside it is a sub-project. Only that one level counts.
- A project that the user adds one by one follows the same sub-project rule.
- A linked git worktree is no project. It is a worktree of its main checkout. The worktree rules are below.
- Elsewhere, the top is the top of the git repo, else the nearest folder with `.whystack/config.toml`.
- The computer holds core only. Engine never links a role to it.
- A switch tells the user to start a new session. It never reloads one.

### Worktrees

A worktree is a kind of its own. It is a child of its project, the main checkout, and it is not a project.

- The agent makes the worktree from the main checkout. Claude Code and Codex copy the ignored files that `.worktreeinclude` lists. Cursor runs the commands in `.cursor/worktrees.json`. So a new worktree starts with a copy of the mode files of the main checkout. whystack-ui shows that copy.
- whystack finds a linked worktree when its git dir is not its common git dir. It does this before the one-level rule, because a Claude Code worktree sits deep, in `<project>/.claude/worktrees/<name>`.
- A worktree can have its own mode. `whystack mode` in a worktree changes only the worktree folder and its own agent entries.
- The worktree has no default backup of its own. Its default is the default of the project: the saved original in the state record of the main checkout. When the main checkout has no mode, its files are the default. "none" in a worktree gives back that default.
- The state record of a worktree is keyed by its own path. It holds the undo of the MCP servers and the other lists, and the path of the main checkout.
- A switch in a worktree puts back only the keys that a mode sets. Hand edits stay. On the first pick, whystack takes out the copied mode of the main checkout the same way.
- A switch in the main checkout does not change its worktrees.
- When a worktree folder is gone, the next `whystack mode`, `whystack status`, and page load remove its state record, its entry in `~/.claude.json`, and its Codex trust entry. They do this only for a record that whystack made for a worktree.
- whystack-ui lists the worktrees of each git project with `git worktree list --porcelain`, under their project, with a worktree tag and their mode.
- Each state record also keeps an id of its folder: the inode of the git dir when `.git` is a file, as in a worktree, else the inode of the folder. So `git init` keeps the id. A new clone or worktree at the path of a gone one has a new id, so whystack removes the old record and changes no file of the new folder. A file system that reuses inode numbers, such as ext4, can miss this.

### Low level

- Stack parts: `crates/stack/src` has one folder for each part of a stack: `roles/`, `skills/`, `plugins/`, `registry/`, and `hooks/`. `registry/` reads `skills-registry/` and `mcp-registry/`, and copies the skills that each mode lists into its plugin. `hooks/` reads and edits the `[claude.hooks]` and `[codex.hooks]` tables of `agents/stack.toml`, and gives `whystack link` the hooks of each agent.
- Engine domains: `crates/engine/src` has one folder per domain, and `utils/` for the tools that two or more domains use. Each domain has its jobs, its own history table, and its own `adapters/` folder. Each job is a `Job`, so `engine::plan` and `engine::apply` run every domain the same way, and `engine::undo` undoes the newest record of a project in any domain.
  - `mode/`: the mode of a project or a worktree, and the forget of gone worktrees. It keeps `project_modes`.
  - `device/`: the links from the agent folders to the stack, the copy of the skills off, plugins, and hooks of `agents/stack.toml`, and the whystack plugin. The `device_links` table lists each link that whystack made, with its target. link and purge remove only a link on that list that still points to its target, or a link into a known stack folder. They never remove a broken link of another tool.
  - `plugins/`: the role and tool plugins in each agent, and the plugin switches of the page.
  - `mcp_servers/`: the MCP server switches of the page.
  - `utils/`: the runner of a job, the staged files, the history store, the lock, and the undo.
- Adapters: the special code for each agent, in the `adapters/` folder of each Engine domain and in `crates/providers/src/agents/adapters`. An agent has one file for each port that it fills. Each domain owns a port, and an adapter fills it. No domain names an agent in its rules. The agent paths come from the Providers adapters.
  - `engine::mode::adapters::ModeAdapter`: the files that whystack writes for an agent in a project, and how to undo them.
  - `engine::device::adapters::DeviceAdapter`: the settings file that `whystack link` copies into, the keys that whystack owns there, and the install of the whystack plugin.
  - `engine::plugins::adapters::PluginAdapter`: the plugin installs of `whystack link` and a mode, and the plugin switches of the page.
  - `engine::mcp_servers::adapters::ServerAdapter`: the on and off switch of an MCP server.
  - `providers::port::AgentActs`: the acts of an agent, such as the sign-in check.
  - 3 adapters fill the mode port: Claude, Codex, and one standard adapter. The standard adapter serves each agent that reads only the shared `~/.agents` files, such as VS Code, OpenCode, and Grok. Claude and Codex also fill the device, plugin, and server ports.
  - A new agent with its own files is one new adapter file for each port that it needs, and one row. The `project_modes` row keeps the data of each agent under its own JSON key, so it needs no new field.
- Agent table: `adapters::AGENTS`, with one row per agent: company, product, binaries, config folder, and its install as one type, `Install`: none, an npm package, or a script URL.
- Base: shared parts that name no agent. A test checks this. Base holds:
  - the runner, which starts outside programs
  - the safe writer: atomic write, backup, record
  - the store: SQLite through `rusqlite`, which the owner approved on 2026-12-02. It bundles its own SQLite on macOS and Linux, so `cargo deny` checks one version. As in T3 Code, it uses WAL, and on macOS `checkpoint_fullfsync`, so a hard shutdown does not break the file.
  - the vault: one key in the Keychain (Secret Service on Linux), and secrets encrypted with it in the store
  - toml and a web client
  - lanes: a queue by key, so two jobs on one installer do not run at the same time
  - the script fetch, for a vendor installer and for whystack's own installer
  - the test doubles: with the feature `testing`, the Keychain, the vault key, and the secret store stay in memory. Each crate above Base turns the feature on for its tests only. A program that has it refuses to start.

## Engine flow

```mermaid
flowchart TD
  s["Stack<br/>mode files"] --> plan
  p["Projects<br/>mcp_off, agents_off"] --> plan
  pr["Providers<br/>installed agents, auth"] --> plan
  plan["Plan<br/>first check, then final sum"] --> approve["Approve<br/>the face asks the user"]
  approve --> apply["Apply<br/>back up, write, all or nothing"]
  apply --> record["Record<br/>whystack.db"]
  undo["Undo<br/>newest row only"] --> record
```

1. Engine asks Providers which agents are installed. The agent set is the installed agents minus `agents_off`.
2. Each adapter lists what it can write. A mode sets only skills, plugins, and MCP servers, never an agent setting. Claude gets `enabledPlugins` in `.claude/settings.local.json` and its MCP servers through `claude mcp`. Codex gets `plugins` and `mcp_servers` in `.codex/config.toml`. Other agents get only the shared `~/.agents` files, marked "skills only".
   - An adapter writes only for an agent that is connected: you turned it on on the Providers page, and whystack found it installed (`connected_agents::usable`). Claude and Codex connect on their own when they are signed in. The mode tells you which installed agents it leaves out. mode none and undo still take out the files that a mode wrote before. `whystack link` and the plugin installs follow the same rule.
3. Engine makes a first check. It shows the files and the existing config. It writes nothing and has no sum.
4. If the project has a config, the user picks Cancel, Merge, or Override. For every project, the user can untick agents and servers. Then Engine makes the final plan with a sum. The sum covers the new content of every file, every plugin act, and the Codex trust entry. It also covers each `.codex` file in the project, because the trust entry makes Codex load it.
5. The face shows the final plan and asks the user. The Codex trust entry has its own line and its own tick, because it trusts a folder for Codex. With no tick, the plan has no trust entry. The apply sends the sum back.
6. Apply takes the engine lock first, then plans again and compares the sum. If it differs, nothing is written, and the face asks again.
7. Apply writes in the order of the next section, then the record. The Codex trust entry goes last. Just before it, Engine checks the hash of each `.codex` file in the project again. The plan holds the hash that each of these files must have after Apply's own writes. If one differs, Engine writes no trust entry. It rolls back the files of this apply with the Undo checks, marks the record "rolled back", and the face asks again.
8. If the plan needs an MCP sign-in, Engine asks Providers to start it after the apply. The face confirms first. A failed sign-in does not undo the apply. The record marks the server "needs sign-in".

`whystack link` and `whystack mode` both call `engine::apply` after `engine::plan`. `--dry-run` stops after the plan.

### All or nothing

An apply has two kinds of steps: file writes and agent acts. Engine records both before it runs them, so it can put back each one.

1. Engine writes a pending record and commits it to the store before any change. The record holds the old copy, the old hash, and the new hash of each file. For each key that changes, it holds the old value and the value that Apply writes, or a mark for a deleted key. It also lists the acts.
2. Agent acts run next. Each act is safe to run twice. After each act, Engine saves its undo step in the record. Each kind of act must name its undo step, so a new kind of act cannot skip it. A new link has an unlink. A replaced link has the old link. A file that a link moved to `state/backup` moves back. `claude mcp add-json` has `claude mcp remove`. A new role plugin install has `claude plugin uninstall` when its own run fails. A later Undo keeps the plugin, because another project can use it, and runs `claude plugin disable` after it puts back the files, so the role stays off outside its project. A reinstall keeps the plugin. When its own run fails, `claude plugin disable` turns it off first, and then the undo copy puts back its old setting. Another plugin or marketplace command keeps its result, because plugins serve all projects. The undo copy of `~/.claude.json` puts back a server that `claude mcp remove` took out.
3. If an act fails, Engine runs the undo steps of the acts that ran, puts back the keys that they changed, and marks the record "rolled back".
4. After the acts, Engine reads the files again. A plugin command can change an agent config, such as `~/.codex/config.toml`. Engine writes JSON and TOML files per key, so a key that an act wrote stays. If an act changed a key that the user approved, Engine writes the approved value over it.
5. Engine writes each file to a temp file, then renames it over the old file. If a write fails, Engine rolls back the acts and the files.
6. Engine checks the result, then marks the record done. Before `mode none`, Engine lists each key that the mode took from you and its value before the mode, and each Claude MCP server of the mode. After the writes, it reads the files again. It warns about each key that is not back to its old value. It skips a key that you changed after the mode, because `mode none` keeps your edit.

Apply, Undo, and this rollback all take one lock: an OS file lock on `engine.lock` in the state folder, through `std::fs::File::lock`. The process holds it from the final plan check to the done mark, so the page and the CLI never run them at the same time. The OS frees the lock when a process stops, so a pending record is stale only when Engine can take the lock.

`purge --yes` closes whystack before it changes anything. It takes an exclusive lock on `<state>.purge.lock`, next to the state folder, and waits for running changes. Each change holds that lock in shared mode. While purge holds it, each page request, each MCP tool call, and each CLI command stops with "whystack purge is running". `init`, `ui`, and `mode --applied` stay open. `init` writes no state, `ui` starts the page, which has its own check, and agent hooks read `mode --applied`. Purge removes the lock file at the end. A change that locked the old file checks after the lock that the file is still there, so it cannot run beside a second purge.

At start, and under the lock at the start of every Apply and Undo, Engine looks for a stale pending record. So an open page also sees a crash of the CLI. If it finds one, it rolls back with the same checks as Undo: a file or key goes back only if it still has the new value, so a later edit stays. It runs the saved undo step of each act that ran. Then Engine marks the record "rolled back".

### Undo

Undo first runs the saved undo step of each act, newest first, then works per file and checks before it writes:

- A JSON or TOML file, in a project or in the home, such as `.claude/settings.local.json`, `~/.codex/config.toml`, or `~/.claude.json`: Undo removes or puts back only the keys that the apply changed, if each key still has the value that the apply wrote. The record holds that value, so Undo compares values, not the file hash. An agent also writes some of these files, so Undo never puts back a whole file.
- The old value of a key is the value from before the apply, read before whystack runs an agent command such as `claude plugin install`. So Undo does not put back a value that such a command wrote.
- A JSON or TOML file that the apply made: Undo removes only the keys of the mode, so the keys that the user or an agent added stay. It deletes the file when no key is left.
- Any other file that the apply made: Undo deletes it if it still has the hash that the apply wrote.
- Any other file: Undo puts back the old copy if the file still has the hash that the apply wrote.
- A file or key that changed after the apply: Undo skips it and shows it to the user. Inside an object that the apply made, Undo removes only the keys that still have the value that the apply wrote, so keys that an agent added later stay.
- If the vault key is not available, such as when the user clicks Deny, Undo stops before it changes a file, and the record keeps its Undo.
- If the vault key changed, such as after the Keychain item was deleted, Undo of a change with a sealed copy stops, and whystack drops its undo copies. The vault seals only the values that hold a secret, by the check in `crates/engine/src/utils/secret_values.rs`. A value from before the mode, or an old file copy, holds a secret when it has an MCP server entry (`mcpServers` or `mcp_servers`), a key name in objects and lists, but not the name of an MCP server, with token, secret, password, passwd, auth, credential, cookie, api_key, apikey, or private_key in it or that ends in key, a `Bearer ` value, a URL with a user and password, a `url` with a query or an unusual path, or such a word, a `-u`, `--user`, `-H`, or `--header` option with a value that has a colon, or a URL with a query or an unusual path in a `command`, `args`, `headers`, or `notify` value. A plugin id, a domain, or a project path under `enabledPlugins`, `plugins`, `domains`, or `projects` is a name, not a secret. A whole-file copy of JSON or TOML holds a secret when one of its values does, or when a TOML comment has such a word. Another whole-file copy holds a secret when one word of its text is such a name. A copy of a key holds a secret only when the key had a value before. A value that the mode wrote stays plain, because the project file holds it while the mode is on, and `whystack mode none` compares it with the file. When the vault clears the old copies of a record, it also clears the mode row that the record kept for Undo. Other values stay plain. With no vault key, whystack keeps no copy that holds a secret, old or new, a record with a missing copy has no Undo, and crash recovery changes no file of a record with a missing or unreadable copy. So with a changed key, `whystack mode none` and a switch to another mode put back each plain old value, remove each key that still has the value the mode wrote, leave a key as it is when an older record sealed its written value, and lose only the secret old values. whystack MCP secrets then need a new sign-in.

Each project shows its own records. Only the newest done record of a project has Undo, and only one time. After an Undo, Engine marks that record "undone", and no older record gets Undo. The next apply makes a new record with Undo. A rolled-back record has nothing to undo, so it never has Undo.

### Mode ownership

The Engine mode domain keeps, in `project_modes`, for each project, the keys that the active mode owns, with the value that each key had before the first apply of that mode. A repeat apply of the same mode keeps these first values, even when it changes no key. A switch to another mode, or `whystack mode none`, first puts back these first values, with the Undo value checks: whystack keeps the value that the mode wrote, and a key that the user changed after the apply stays. Then it applies the new mode. The vault encrypts each first value that holds a secret, by the rule above. Other first values and the key paths stay plain.

### Per-project choices

The user can untick an MCP server or an agent in Pick a mode. Both unticks live in the project file `.whystack/config.toml`, as `mcp_off` and `agents_off`, because they are per use case. The next pick keeps both. The engine record still logs what each apply wrote.

- Merge starts with the unticks in the project file.
- Override starts with no unticks. The user can untick again, and Engine saves the new unticks.
- The user can untick any server of the mode. An app-managed server is not in the list.
- `agents_off` skips the files of that agent. It does not remove the shared `~/.agents` files, because every agent reads them.

A stack update applies the mode again. It reads `agents_off` again, and it asks Providers again for the installed agents. An agent update is a Providers job and writes no project file.

### Pick a mode on the page

The steps on the page map to Engine:

| Page step | Engine |
| --- | --- |
| Project | Choose the target. |
| Mode | Next runs the first check. It changes nothing. |
| Settings | Only when the project has a config. Cancel, Merge, or Override. |
| Apply | The agent list and the server list, with unticks, for every project. Each untick makes the final plan again. Then show the plan and its sum, and apply all or nothing. |
| Done, or "Something broke" | Show the record, with Undo. |

A pick in a project can also change `~/.codex/config.toml` and `~/.claude.json`. The plan must show these files.

## State, history, and undo

- Machine state goes in `whystack.db` (SQLite) in the state folder of the setup, as the old bash CLI set it: `~/.whystack/state` in a home, and `$XDG_STATE_HOME/whystack` (or `~/.local/state/whystack`) for a clone or a stack repo. Engine records and old file copies go there, per project. This replaces the one-step undo folders of each project that the old bash CLI kept.
- whystack keeps its own secrets, such as the MCP server tokens that it syncs, in a vault. This is the way of Claude Desktop, T3 Code, and VS Code:
  - The Keychain holds one random 256-bit key. So the user sees at most one Keychain prompt. T3 Code does the same, and uses one item for all secrets.
  - The name of the Keychain item holds a hash of the state folder. So a copied state folder cannot read or delete the key of the first one, as in T3 Code.
  - The store holds each secret encrypted with that key (AES-256-GCM), with a new nonce for each write.
  - The crypto comes from what the build already has, as T3 Code uses its runtime's own crypto: `ring`, which `rustls` brings in, makes the key and the nonces and does AES-256-GCM. So the vault adds no crypto crate.
  - A secret never goes in a log or in program args.
- An old file copy can hold an agent's token, because an agent config holds tokens. The vault encrypts each old copy that holds a secret, by the rule in Undo. Other copies stay plain, so their Undo works with no vault key. The state folder also keeps today's guard: mode 700, and agents get deny rules on it.
- The vault key never leaves the Keychain item, except into the memory of whystack. A copy of the store without the key holds no readable secret that the check finds. A secret that the check misses stays plain in the store, behind the mode 700 guard.
- If the Keychain item is lost, the encrypted data is lost. whystack then asks the user to enter the MCP tokens again, and the sealed old copies lose Undo. Plain copies keep it.
- The store has one history table per Engine domain: `mode_history`, `device_history`, `plugin_history`, and `server_history`. A record id is unique across the tables. A record keeps its files in one JSONB column, with the path, the kind, the old and new hash, and the old copy of each file, sealed when it holds a secret. `project_modes` keeps one row per project, with one JSONB key per agent. The tables start again from empty at this version, with no import of an older store.
- Engine keeps the old copies of the newest record of each project only, because only that record has Undo. When a new record is done, Engine deletes the copies of the older records. After an Undo, it deletes the copies of the undone record. The record rows stay as history.
- Step 5 does not import the old one-step undo folders. A project that has a mode from the bash CLI shows no mode after the update. The release note tells the user to run `whystack mode none` in each such project before the update.
- whystack keeps no backup copies of the store, as T3 Code and Codex keep none of their own SQLite files. Each write and each change of the tables runs in one SQLite transaction, so a crash leaves the old state. If the store is lost, the user loses the history and the one Undo, and enters the MCP tokens again.
- On Linux, the vault keeps its key in Secret Service (GNOME Keyring or KWallet), through the `secret-tool` program. The key goes on stdin, as runner rule 2 says. This is the way of T3 Code on Linux. If no unlocked Secret Service runs, such as on a server, whystack does not keep secrets in a plain file. So a feature that needs a whystack secret stays off there, and old copies with a token are not kept. When the key is missing and the old values of a project hold a secret, such as a token key or an `Authorization` header, a mode switch stops before it changes a file. Old values with no secret are kept with no seal, and the switch says so. Today `crates/base/src/security/macos_keychain.rs` is off on all of Linux. The dev server of whystack-ui (`--watch`) does not use the Keychain on any system. It keeps its vault key in `vault.key` in its own state folder, because that home is only for tests. It does not start on a state folder that has a Keychain vault key or a store with no `vault.key`. When a state folder has `vault.key`, whystack uses that file, and it opens neither key when the Keychain holds a different one.

History map:

| Page | Shows | Action |
| --- | --- | --- |
| Projects, This computer | Engine records of mode changes | Undo on the newest record |
| Updates | Provider jobs, by lane | Cancel a queued job, Retry a finished job |
| What changed | Stack commits on `main` | None |

One restart rule for Engine and Providers: nothing starts again by itself after a restart.

Update jobs:

- Cancel works only on a queued job.
- The store keeps the process group of each running job and the time whystack started its first process. At start, Providers checks if that group still runs, and that its first process started at that time, so a new process that took the old number does not count. If it runs, the job shows "still running" and its lane stays busy. Retry stays off until the group stops.
- At the first start with the store, Providers reads each `update-jobs-<port>.json` once, adds its jobs to the store, and deletes the file. An old job has no process group. A queued old job stays "not started". A running old job becomes "cut short", as today. Its lane stays busy until the user confirms that the installer stopped. So a Retry and a new job in that lane both wait for that answer.

## Runner rules

Base has one runner. It has 5 rules:

1. No shell command strings. A command is a program and a list of args.
2. Secrets go on stdin only.
3. A time limit stops the whole process group.
4. One error type.
5. One log line for each act.

Free parts: one program lookup, a folder field in the spec, UTF-8 decode, and one test for each rule. Cut until a need comes: an env allow list and an output cap.

A vendor install script is no exception to rule 1. Base downloads the script to a file in the state folder, with mode 600. Then the runner starts the program `/bin/bash` with the file as its one arg. `self_update` gets whystack's own installer the same way. The agent table holds the script URL. An npm install stays a direct `npm` command, and an agent with no install command still sends the user to its download page.

## Shipping

- One release tag ships the 3 programs: whystack-cli, whystack-ui, and whystack-mcp. The installer and `self_update` replace all 3.
- The release build puts the tag into each program as its version. `whystack version`, `whystack-ui --version`, and `whystack-mcp --version` print it.
- At start, whystack-cli and whystack-ui each ask the other for its version, and print a warning when the 2 versions differ. It keeps no cache, so the answer is never old. `doctor` explains a mismatch.
- A build from a clone has the version `0.1.0-dev`. Nothing compares it, because it is no release.
- A program that gives no version gets no warning at start. `doctor` names it.
- `whystack ui` starts `whystack-ui` and opens the page.

## Health

`crates/health` holds the rules. Each health command has a file in `crates/cli/src/commands/` that only reads the options and prints.

| Command | What it does | Writes |
| --- | --- | --- |
| `init` | Puts a stack in `~/.whystack/stack`: a clone, or a link to a folder. | The whystack home only |
| `doctor` | Checks the home, the stack, the state folder, the records, the vault key, git, and the 2 versions. Each failed check names the command that repairs it. | Nothing |
| `cleanup` | Removes what a stopped run left: plan folders, installer scripts, and stack clones. A run holds a file lock in its plan folder and its stack clone, and the system frees the lock when the run stops, so cleanup removes such a folder as soon as its lock is free. An installer script, and a folder with no lock, wait 1 day. `whystack mode`, `status`, and the page already remove the records of worktrees that are gone. | Temp files only |
| `self_update` | Runs the installer, which replaces the 3 programs. In a clone it tells the user to use `git pull`. | The programs |
| `purge` | Takes whystack off the computer, in this order: mode none in each project, the agent entries of each gone project or worktree, the links to the stack, then the records and the vault key. It stops at the first failure, so the old settings stay available. | Projects and links through Engine, then the state folder |

- `purge` lists its steps and changes nothing. Only `purge --yes` acts, because it has no undo.
- `purge` keeps the stack, the programs, `state/backup`, and the settings that `whystack link` merged into `~/.claude/settings.json` and `~/.codex/config.toml`.
- `cleanup` takes `--dry-run`.

## Order of work

All 7 steps are in one PR. Each step leaves both faces working.

1. Make the Cargo workspace. Move the shared code of the page into one core library, with no change in behavior.
2. Add the runner to base. Move every outside program call to it, and remove `bash -c`.
3. Add the store and the vault, after the owner approves `rusqlite` and `ring` as a direct crate (it is in the build already, through `rustls`). Move the update jobs and the MCP secrets into it, and delete each old Keychain item after its move. Add the Linux key through `secret-tool`, with its row in `crates/ui/DEPENDENCIES.md`.
4. Move the stack rules into `crates/stack`, with a compare test against `bin/whystack`.
5. Add `engine::plan` and `engine::apply` with records and undo, and the Rust CLI in `crates/cli` with `mode` and `link`. In the same step, the page and the CLI `mode`, `link`, `allow`, `status`, and `undo` all use them, because these commands read or write the project state. So no face keeps a second undo state. The owned rows in the store replace the old state folders. This step does not import the old undo folders, and it has no `migrate`.
6. Port the other commands and flags to the Rust CLI, `--check` and `--dry-run` included.
7. Make `bin/whystack` a small bash 3.2 script that builds or finds the Rust CLI and starts it. The compare test goes with the bash rules.

## Folders

After the 7 steps, one more change gave these folders. The 4 crates moved from `app/` to `crates/`. The core library became one crate for each domain. The plugins moved to `plugins/`. The MCP server became its own program. The starter and the tests moved to `bin/` and `tests/`, so `app/` is gone.

```text
Cargo.toml       the workspace, with each crate in its list
crates/
  base/          shared parts that name no agent
  stack/         the stack domain
  projects/      the projects domain
  providers/     the providers domain, with its adapters and the agent table
  engine/        the engine domain, with its adapters
  health/        the health domain
  cli/           the whystack-cli program: main.rs routes, terminal.rs prints,
                 and commands/ has one file per command, as in cargo
  mcp/           the whystack-mcp program: main.rs starts, lib.rs speaks MCP,
                 and tools.rs has the 5 tools, as small MCP servers do
  ui/            the whystack-ui program: src/ is flat with one file per job, as in
                 codex-rs/app-server (main, transport, routes, web_files, page_token,
                 pairing), and web/ holds the page
plugins/
  whystack/      the agent plugin: MCP entry and skill
  whystack-mod/  the Claude Code mod
bin/             a small bash starter for the CLI
tests/           the tests of the command, and the comment check
stack/           roles, tools, agents, mods
```

This matches the `crates/` habit of uv and Zed. Pages keep names by what the user sees. A page may call more than one domain.

## Code rules

- A source file in `crates/`, `plugins/`, `bin/`, or `tests/`, tests included, has at most 400 lines. A file that a step moves must meet this rule. Other files meet it when a step touches them.
- Write no code comments. A hack gets an issue. `tests/comments.sh` holds each file to its comment count in `tests/comments-baseline.txt`, and the count only goes down. `/delete-comment` repeats the clean-up.
- Rust std only, with no async. Add a crate only with the owner's yes and a row in `crates/ui/DEPENDENCIES.md`.
- A stack rule has one home, in `crates/stack`. A move from bash to Rust keeps a compare test until the bash code goes.

## Known gaps

- Pick a mode has no agent list yet, so the user cannot untick an agent.
- Pick a mode cannot start an MCP sign-in.
- Override saves no `mcp_off` today (`crates/ui/web/pickfolds.js`, `offPick`).
- The sum today is made before Settings, so it does not cover Merge, Override, or the unticks. The Full diff preview gives a stamp of the final change, and Apply checks it, but only when the user opened Full diff (`previewStamp` in `crates/ui/web/projects.js`).
- The link list of the computer (`crates/engine/src/device/link_stack.rs`) and the project file lists (`crates/engine/src/mode/mode_diff`, `crates/projects/src/project/refuse_links.rs`) still name agents. They are not behind a port yet.
- The Codex trust approval is in `crates/engine/src/mode/use_mode.rs`, not in the Codex adapter. The plan summary in `crates/engine/src/utils/plan_outcome.rs` and the file kinds in `crates/engine/src/utils/change_history.rs` also name Codex or Claude.
- The support views of Providers (usage, tokens, limits, and the MCP list parsers) have code per agent that is not in an adapter.
- The page has no button for `doctor`, `cleanup`, `self_update`, or `purge`. They are CLI commands only.
- whystack-mcp is not in the version check at start, and `doctor` does not name it.
- The workspace list files (`crates/projects/src/workspace`) are written with `safe_write`, not through an Engine `Edit`, so a list edit has no record and no Undo.
- 2 source files in `crates/` are over 400 lines: `crates/ui/web/app.css` (1,891) and `crates/ui/web/pickmode.js` (401). `openPickMode` alone is about 390 lines.
