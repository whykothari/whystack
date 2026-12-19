# whystack

This repository holds the `whystack` CLI, whystack-ui, and whystack-mcp. The registry is a clone of whykothari/whystack-registry in `registry/`. Read `registry/AGENTS.md` before you edit the registry. Commit registry changes from inside `registry/`. The user keeps their stack in `~/.whystack/stack`.

- whystack is a local dev tool for one user on one Mac. Size security and robustness work for that threat model. A review finding outside it needs a stated reason before you accept it.
- Keep the repository safe to make public. `tests/public.sh` catches home paths, emails, and secrets. You must catch private business data.
- Ask me before you add a crate, an outside program, or a data source for whystack-ui. `tests/dependencies.sh` fails until each crate has its row in `crates/ui/DEPENDENCIES.md`.
- A hack gets an issue, not a code comment. `tests/comments.sh` holds the comment count, and the count only goes down.
- Run `tests/all.sh` before you push. CI does not run on pull requests now.
