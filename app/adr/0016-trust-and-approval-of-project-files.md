# 0016. A project file from someone else needs a yes

Status: Accepted, 2026-12-01, recovered from code comments

## Context

A project file can come from someone else's repo, and it can set any Claude or Codex key. Codex reads `.codex/config.toml` and `.codex/rules` only in a trusted project, and then it reads every key. A setup script can write these files too.

## Decision

- whystack lists the keys of a project file. It asks before it applies a file that this computer has not approved.
- Each file that this computer has not approved counts, whether git tracks it or not, as a setup script can write one. A file that `whystack allow` or `migrate` wrote is approved already.
- Codex reads `.codex/config.toml` of each folder from the top of the repo to the session folder, so each one counts. Every file in a `.codex` folder counts, as `.codex/rules` can let commands run outside the sandbox.
- A git repo right inside keeps its own `.codex` files and asks for them itself, as git leaves a nested repo out.
- whystack never changes a trust decision of the user. When git tracks the file, it asks before it trusts the repo.
- The page trusts a project in Codex only when you click its Trust button. Codex ignores the config of a project that you do not trust, so the page asks you to trust it first. Follow stays open, so you can clear a setting.
- A tracked `.codex/config.toml` is your own repo file: the change shows in git, and you decide to commit it.
- `--check` names each file to approve and changes nothing. It prints the sum of those files. whystack-ui runs it before Apply, so it asks before the run, not after.
- `--yes-for <sum>` approves only the files that `--check` showed. A file that changed since then asks again.
- whystack prints `whystack: approve: <path>` for each file that needs a yes. The page names only those files.
- `--only-mode` skips the other settings of the project file and leaves the file as it is. The agents get the mode, and the servers that `--mcp-off` names, which go in no file.
- An approved file stays approved after an edit that the user asked for. A file that was there and not approved stays not approved.
- A domain can be in the file but not applied yet, so `allow` applies the mode again.
- A redraw closes the inspector, so while whystack waits for the yes, the approval stays open and nothing redraws.

## Consequences

- Without the question, a cloned repo can set any agent key, such as a hook that runs a command.
- If whystack trusts a repo by itself, Codex runs `.codex/rules` from that repo with no review.

## Code

- `app/bin/whystack`: `cmd_mode`, `codex_files`, `cmd_allow`, `project_allow`, `approve`, `file_sum`, `trust_codex`
- `app/ui/src/mac.rs`: `use_json`
- `app/ui/src/toolplugins.rs`: `trust_codex_project`
- `app/ui/web/pickmode.js`: `approvalSum`, `useBody`
- `app/ui/web/manage.js`
- `app/ui/web/toolswitch.js`
