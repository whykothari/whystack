# 0001. The bash CLI runs on the bash that macOS ships

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The `whystack` command, the release packer, and the installer are bash scripts. Users run them on a new Mac with no extra tools. macOS ships bash 3.2 and an old `python3`. A value in a path or a config can hold a quote, a backtick, or a space.

## Decision

- Write `app/bin/whystack`, `app/release/pack-default`, and `app/ui/web/install.sh` for the bash 3.2 that macOS ships.
- The TOML checks need `tomllib`, from Python 3.11. macOS ships an older `python3`, so `whystack check` stops with a clear message when `tomllib` is missing.
- Never put a value into a template. Stdin keeps a quote or backslash in a path out of the template (`as_json`). Stdin keeps a backtick or `{{` in a value out of the template (`as_toml`).
- Python merges the files, so no path goes into a template. A folder name with a quote stays safe (`role_config`).
- Give lists one item per line, so a path with a space stays whole. Use no temp file, unlike a heredoc.
- `pack-default` needs git, jq, and perl. It packs only files that git tracks.
- The Linux builds use musl, so they need no special glibc version.
- The installer reads the checksum file from the same release. The check finds a broken download, not a changed release.
- No test answers a question, so stdin is never the terminal. From a terminal, a question would wait forever.
- `WHYSTACK_REAL_CLAUDE=1` also checks the real `claude` CLI. Run it from a terminal outside Claude Code, which refuses stdin. The test keeps the Claude config in a scratch HOME, so it never touches the real `~/.claude.json`. The test makes the link first, so the copy never writes through it into the real `claude`.

## Consequences

- A bash 4 feature (associative arrays, `mapfile`, `${x,,}`) breaks the command on a new Mac.
- A value in a template can break the script or run code when a path holds a quote or a backtick.
- A test that reads the terminal hangs in CI.

## Code

- `app/bin/whystack`: `as_json`, `as_toml`, `role_config`, `cmd_check`
- `app/release/pack-default`
- `app/ui/web/install.sh`
- `app/tests/cli.sh`
