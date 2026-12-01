# 0008. Secrets go to the Keychain and travel on stdin

Status: Accepted, 2026-12-01, recovered from code comments

## Context

MCP definitions and agent configs can hold tokens. Other accounts on the computer can see the arguments of a process. The command output of an agent CLI can hold env values. The repo must stay safe to make public, and secrets go in the macOS Keychain.

## Decision

- Keep secrets in the macOS Keychain, through the `security` command. Each item is a generic password whose service name starts with `whystack-ui`.
- A secret goes to `security` on its stdin as hex, never in the arguments of a process. The item holds the secret as hex text, given with `-w` as one word of hex digits. `find-generic-password -w` gives the hex text back as it was.
- Where there is no Keychain, each call fails, and the caller keeps no secret.
- A locked Keychain can ask for a password in a window. The page does not wait for it.
- A config or an MCP definition can hold a token. Its JSON goes to `jq` on stdin or through a file descriptor, never as an argument.
- `claude mcp add-json` gets the definition on stdin, with `-` for the JSON.
- A child that gets a secret runs in a process group of its own. The whole group goes when it ends or takes too long, so no process that it started keeps the pipe alive.
- `kill_group` kills each process left in the group of a child that ran with `process_group(0)`. A group with no process left gives an error, which does not matter.
- The input goes in from its own thread, so the time limit also covers a child that stops reading.
- At most `MAX_STDIN` (16 KiB) goes on stdin. A pipe takes at least this much at once on macOS and Linux, so the write never waits.
- A command that closes stdin early, as Claude does when it refuses stdin, breaks the pipe. That is a refusal, not an error.
- The output of such a command can hold secrets, so only success comes back.
- The page secret is in a 0600 file, never in the arguments of a process.
- The undo files keep old values, such as a token, so only the owner can read them.
- Each test runs in its own thread, so a test that turns the Keychain off does not turn it off for another.

## Consequences

- A token in an argument shows in `ps` to every account on the computer.
- A secret written as plain text leaks if the item text has a special character.
- A stuck child keeps a secret in a pipe until the computer restarts.

## Code

- `app/ui/src/keychain.rs`: `set`, `get`, `delete`, `set_line`, `run`, `kill_group`
- `app/ui/src/mcpsync.rs`: `run_with_input`, `MAX_STDIN`, `TOGGLE_LIMIT`
- `app/bin/whystack`: `role_pick`, `key_paths`, `claude_add`
- `app/ui/src/main.rs`: `save_token`
