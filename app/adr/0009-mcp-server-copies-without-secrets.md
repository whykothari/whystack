# 0009. Saved MCP server copies hold no secrets

Status: Accepted, 2026-12-01, recovered from code comments

## Context

whystack-ui keeps a copy of each MCP server that it saw, so a server that is off in every agent stays on the list. A server definition can hold a key in many places. The copy stays on this computer and never reaches the page.

## Decision

- The copy keeps the names of headers and env keys, but not their values. The values go in the Keychain.
- These are secrets: each header and env value that is text and not a `${VAR}`; the whole argument list; and a URL with a query.
- `${input:x}` asks for the value in the editor. A fallback such as `${KEY:-text}` holds text, so it is a secret.
- `headersHelper` can hold a key inline, so it is a secret whole.
- An argument such as `--api-key x` can hold a secret, and the page cannot tell which one does.
- A URL can hold a key in its query, its user-info, or its path (`/mcp/<token>`). A URL with any of them, or with a path that is not in `PLAIN_PATHS`, goes whole to the Keychain. The copy and the page keep only its scheme and host.
- The OAuth server URL follows the same rule, as a key of `oauth`.
- To compare two servers, use the endpoint with its whole path and query: `/mcp?tenant=a` is not `/mcp?tenant=b`. The endpoint stays in memory and never goes to the page or to disk.
- The copy says which keys had a secret. `"kept": false` says that no Keychain took them, so the user must add them again by hand.
- A copy that is already redacted has its old secrets in the Keychain. A new secret found in it joins that item. If the join fails, the copy stays as it was, with the secret still in it, so the secret is never lost.
- Each read tries the Keychain again, so a Keychain that you unlocked since takes the secrets now.
- Before a toggle, read the Keychain itself, past the cache. Write a different or missing value again once and read it back.
- Each marked secret must be in the item, or Claude would get the server with an empty value.
- The copy file is 0600. True means the copy is on disk. The page offers no off switch without it.
- A linked folder can lead out of the stack, so only a plain file in the stack is read.
- The diff of a mode run hides each env and header value, line by line, at any depth, in TOML and JSON.

## Consequences

- A secret in the copy file leaks to backups and to anyone who reads `~/.whystack/state`.
- A copy that drops a secret it could not save makes the server unusable when you turn it on again.

## Code

- `app/ui/src/mcpsync.rs`: `take_secrets`, `redact`, `redact_stored`, `keychain_holds`, `save_catalog`, `catalog`
- `app/ui/src/mcp.rs`: `clean_url`, `disk_url`, `endpoint`, `PLAIN_PATHS`
- `app/ui/src/modediff.rs`: `hide_in_text`, `hide_secrets`
