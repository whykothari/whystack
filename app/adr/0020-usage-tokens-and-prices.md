# 0020. Usage, tokens, and prices come from local logs

Status: Accepted, 2026-12-01, recovered from code comments

## Context

The Usage modal shows token counts, cost estimates, and skill and MCP use for the last 30 days. The session logs can hold many gigabytes. Prices come from the public LiteLLM price list. Nothing about the user may leave the computer.

## Decision

- Read the session logs on this computer, the way T3 Code does. Only the counts leave the module, and nothing leaves the computer.
- Count per hour, provider, and model. The page groups the hours into local days itself. Round the day count, because a day with a clock change has 23 or 25 hours.
- Read a log file again only when it changed. A file with the same size and time keeps its count. A Claude log only grows, so read only its new lines. Codex keeps the model and the running total from earlier lines, so a changed Codex log is read again in full.
- Codex logs carry the model and the speed only at the start of a turn, so the reader keeps them.
- Read a log to the end of its last full line. A line that is still being written waits for the next read.
- A session is a log file. Claude's subagent logs belong to the session that started them.
- An advisor call inside an assistant line runs on another model, so it is a request of its own.
- Count each record on the day of its own timestamp, as a session can run for weeks. A record with no timestamp counts on the day of the file. Days before the window drop out.
- Codex compresses older logs to `.jsonl.zst`. Those count too, unless the plain file is still there. A compressed log larger than the limit once decoded is skipped, so a bad file cannot fill the memory.
- The walk skips the Claude project folders that hold no session log, as a computer can have many thousand.
- Keep the counts on disk for the next start. A failed write costs only time at the next start.
- Raise `READ_VERSION` or `COUNT_VERSION` when the reading rules change, so the saved records are read again.
- Download the price list at most once a day and keep a slim copy. The model makers' own API price wins over a cloud or a reseller for a bare model name.
- A request whose prompt is above a tier threshold pays that rate for every token.
- Drop each model without an input or output rate, so the page never shows a cost too low. Bare family names stay without a price.
- The first record of a row decides if it has a price. Some models have a real price of 0, so a cost of 0 alone does not mean "no price".
- The weekly average uses the 3 weeks before the last 7 days. Weeks before the first use do not count, so a new setup is not compared with empty weeks.
- The chart puts about one date label per 72px, so the labels never touch. A part under 2px stays true to scale, and a 3px mark shows that the provider has use. The exact values are in the table.

## Consequences

- A full read on each visit takes minutes on a large log folder.
- A model with a missing rate shows a cost that is too low.

## Code

- `app/ui/src/tokens.rs`: `claude_line`, `plan`, `READ_VERSION`, `SEEN`
- `app/ui/src/usage.rs`: `read_lines`, `Counts`, `COUNT_VERSION`
- `app/ui/src/prices.rs`: `parse`, `table`, `FIRST_PARTY`, `NO_PRICE`
- `app/ui/web/usagemodal.js`: `buckets`, `weekAverage`, `costAmount`
- `app/ui/web/welcome.js`: `change`
