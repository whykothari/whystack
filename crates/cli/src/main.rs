mod commands;
mod terminal;

use commands::{
    check, cleanup, deps, doctor, init, link, log, mode, purge, refresh, registry, self_update, stats, status, ui,
    undo, version,
};
use std::process::ExitCode;
use terminal::fail;
use whystack_stack::find_stack;

fn state_writable() -> Result<(), String> {
    let state = whystack_base::whystack_folders::state_dir()?;
    if !state.is_dir() {
        return Ok(());
    }
    let probe = state.join(format!(".write-{}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(_) => Err(format!(
            "cannot write {}. When an agent runs whystack, its sandbox blocks this. Use the whystack MCP tools, or ask the user to run the command in a terminal",
            find_stack::short(&state)
        )),
    }
}

fn main() -> ExitCode {
    if whystack_base::refuse_test_build("whystack") {
        return ExitCode::from(1);
    }
    whystack_projects::project::use_mode_source(whystack_engine::mode::project_list::projects);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "mode") && args.get(1).is_some_and(|a| a == "--applied") {
        return mode::applied(args.get(2).map(String::as_str));
    }
    let rest = args.get(1..).unwrap_or_default();
    if !matches!(
        args.first().map(String::as_str),
        None | Some("init" | "ui" | "purge" | "version" | "--version" | "help" | "-h" | "--help")
    ) {
        find_stack::load();
        if let Err(e) = whystack_base::purge_lock::gate() {
            return fail(&e, 1);
        }
    }
    match args.first().map(String::as_str) {
        Some("init") => return init::run(rest),
        Some("ui") => return ui::run(rest),
        Some("version" | "--version") => return version::run(rest),
        Some("doctor") => return doctor::run(rest),
        Some("cleanup") => return cleanup::run(rest),
        Some("purge") => return purge::run(rest),
        Some("self-update") => return self_update::run(rest),
        None | Some("help" | "-h" | "--help") => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    version::warn_on_mismatch();
    if let Err(e) = find_stack::cli_root() {
        return fail(&e, 1);
    }
    let writes = match args.first().map(String::as_str) {
        Some("mode") => {
            rest.iter().any(|a| !a.starts_with('-')) && !rest.iter().any(|a| a == "--check" || a == "--dry-run")
        }
        Some("link") => !rest.iter().any(|a| a == "--dry-run"),
        Some("undo" | "deps") => true,
        Some("refresh") => !rest.iter().any(|a| a == "--check"),
        Some("registry") => rest.first().is_some_and(|a| a != "list"),
        _ => false,
    };
    if writes && let Err(e) = state_writable() {
        return fail(&e, 1);
    }
    match args.first().map(String::as_str) {
        Some("mode") => mode::run(rest),
        Some("link") => link::run(rest),
        Some("status") => status::run(rest),
        Some("undo") => undo::run(rest),
        Some("check") => check::run(),
        Some("deps") => deps::run(),
        Some("refresh") => refresh::run(rest),
        Some("registry") => registry::run(rest),
        Some("log") => log::run(rest.first().map(String::as_str)),
        Some("stats") => stats::run(),
        Some(other) => fail(&format!("{other} is no command. Run whystack help"), 2),
        None => ExitCode::SUCCESS,
    }
}

const USAGE: &str = r#"Usage: whystack <command>

  status         Count the files changed in the stack. --quiet prints nothing when clean.
  log [part]     Show the changelog of this device. Parts: agents stack skills styles claude codex mods.
  check          Check skills, links, role configs, agents/stack.toml, MCP files, and both marketplaces.
  deps           Write the dependencies of each mode in .claude-plugin/marketplace.json from inherit in its config.
  mode <name> [folder] [--yes] [--only-mode] [--check] [--dry-run]  Pick the mode of a project: a role, or a sub-role such as software-engineer. It writes
                 .whystack/config.toml at the top of the project and sets up the agents there. "none" removes it.
                 In a workspace, the top is the folder right inside it. A project that you added in
                 whystack-ui is a top too. When a project is no git repo, a git repo right inside it is a
                 project too. Elsewhere, it is the top of the git repo, else the nearest folder with
                 .whystack/config.toml, else the folder. A linked git worktree is no project: it is a worktree
                 of its main checkout, and the mode goes only to the worktree. "none" there gives back the
                 settings of the main checkout without its mode. A switch in the main checkout leaves its
                 worktrees alone. When a worktree folder is gone, mode and status remove its record.
                 No name prints the current mode. Start a new agent session after a switch.
                 --check names each file to approve and each file that whystack cannot read, and changes nothing.
                 --only-mode skips the other settings in the project file on this computer, and changes no line of them.
                 In a terminal, whystack asks before it trusts the project in Codex.
                 --dry-run writes nothing. It prints a JSON line with the new text of each file that the run would change.
  stats          Count how often each connected agent loaded each skill in the last 30 days.
  undo [folder | --computer]  Undo the last change that whystack made in a project, or with --computer on this computer.
  doctor         Check the home, the stack, the state folder, the records, the vault key, git, and the versions
                 of whystack-cli and whystack-ui. It changes nothing.
  cleanup [--dry-run]  Remove what a stopped run left: plan folders, installer scripts, and stack clones older than
                 1 day.
  self-update    Get the newest whystack-cli, whystack-ui, and whystack-mcp together. In a clone, use git pull.
  purge [--yes]  Take whystack off this computer: put your files back as they were before whystack, then remove the
                 records and the vault key. It keeps the stack and the programs. With no --yes it only lists the steps.
  version        Print the version. --version does the same.
  init [--default | --empty | --this-mac [--yes] | --from <git URL or folder>]
                 Put a stack in ~/.whystack/stack. --default installs core, starter roles and their dependencies
                 from the whystack registry. --empty makes a stack with only core. --this-mac shows
                 what your agents have here, asks, then moves it into a stack. --from clones your stack, or links to a stack folder.
  refresh [mode...] [--check]  Copy the skills that each mode lists from skills/ into its plugin, over the old copies.
                 No mode means every mode. --check names each mode whose copies differ, and changes nothing.
  registry list | add <owner/repo or git URL> [--ref <ref>] [--name <name>] | remove <name> [--yes] | update [name]
                 The registries that the Add menus read. whystack, claude-plugins-official and openai-curated
                 are built in. The list of extra registries is in
                 agents/stack.toml, and the copies are in cache/registries. A folder on this computer cannot be a registry.
  ui [options]   Open whystack-ui, the page that shows and edits the stack. In a clone, it builds whystack-ui once.
  link           Link the agent files, the core skills and the skills of the tools that core uses, and unpack agents/stack.toml.
                 It also copies the skills that each mode lists into the plugin of the mode, as refresh does.
                 A role is never linked to the computer. Pick one per project with whystack mode.
                 --dry-run shows the links and settings that would change and writes nothing.

The MCP server for agents is its own program: whystack-mcp [--write]. It offers plan and read tools on stdin and
stdout. --write adds the apply tools, which the agent harness asks the user about before each run."#;
