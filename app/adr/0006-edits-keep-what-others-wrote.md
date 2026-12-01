# 0006. Edits keep what other programs wrote

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The agents, whystack-ui, the user, and whystack all write the same files. Two browser tabs can send a change at the same time. A file that whystack cannot read could look empty.

## Decision

- Only a missing file starts empty. Any other read error, such as text that is not UTF-8, stops the edit. A change never saves a short or empty list over a file that it could not read.
- A refresh never saves an empty list over copies that it could not read.
- A reply with no item list is a failed check. It does not replace the last good list with an empty one.
- A failed read keeps the last good data: the last notices, the last update list, and the last good limits. The next read tries again.
- A read that is not fresh can give a list from an earlier time that the page has already.
- Edit config files as text, one line at a time, so the comments and the order of the file stay. Every other line stays as it is. A table that loses its last key loses its header too. A table that the file names with a bare key keeps that header.
- After a text edit, check the result. TOML must read back with the same keys and the new value. In `whystack mode`, check that only `mode` or only `mcp_off` changed before the write.
- A TOML list that was on one line stays on one line, so an edit back and forth leaves the file as it was.
- A top-level TOML key goes before the first table header, or TOML reads it as a key of that table.
- A mutex holds each read-change-write: the list of workspaces, the saved MCP copies, the connected agents, the agent config files, and the saved limits. Two changes at once cannot drop each other.
- A create is all or nothing. On an error, the new folder goes, and each marketplace loses only the entry that this request added. The marketplace is read again first, so an edit made meanwhile stays.
- When `whystack deps` fails after a role edit, the config gets its old text back, byte for byte.
- A textarea gives `\n` line ends. The page compares text with `\r\n` turned into `\n`. A file that had Windows line ends keeps them on save.
- New TOML tables come with LF line ends. A CRLF file keeps CRLF on every line, so its line ends do not mix.
- The server checks TOML and JSON before it saves a stack file.

## Consequences

- A rewrite from parsed data drops the user's comments and order.
- A missing lock lets two tabs drop each other's change with no error.
- A read error treated as empty deletes the user's list on the next save.

## Code

- `app/ui/src/toolplugins.rs`: `read_config`, `set_line`, `edit_toml`
- `app/ui/src/workspace.rs`: `list_text`, `parse`
- `app/ui/src/mcpsync.rs`: `catalog`
- `app/ui/src/edit.rs`: `toml_array`, `first_table`, `role_tools_json`, `all_or_nothing`
- `app/ui/src/connected.rs`, `app/ui/src/limits.rs`
- `app/bin/whystack`: `set_mcp_off`, `set_mode`, `project_allow`
- `app/ui/web/edit.js`: `editor`, `toDisk`
- `app/ui/web/sidefoot.js`
