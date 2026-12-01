# Architecture Decision Records

An ADR here is a decision that used to live in a code comment, or a new one. Each record states a rule, why it exists, and the code that follows it. Read the record before you change that code. When a rule changes, change the record in the same commit.

## Template

Copy this into `app/adr/NNNN-short-title.md`. Use the next free number.

```markdown
# NNNN. Title

Status: Proposed | Accepted, YYYY-MM-DD | Superseded by NNNN

## Context

A few lines: the problem, and the facts that force a choice.

## Decision

- One rule per line. Use active voice and short sentences.

## Consequences

What breaks if someone ignores the rule.

## Code

- `path/to/file`: `function_name`, `CONSTANT`
```

Write in ASD-STE-100 Simplified Technical English: active voice, at most 20 to 25 words a sentence, one word for one meaning. Put no secrets, tokens, private emails, or device paths in a record. In the Code part, name files and functions, not line numbers.

## Index

Paths: `bin/` is `app/bin/`, `src/` is `app/ui/src/`, and `web/` is `app/ui/web/`.

| No. | Title | Files |
| --- | --- | --- |
| [0001](0001-bash-cli-for-macos.md) | The bash CLI runs on the bash that macOS ships | `bin/whystack`, `app/release/pack-default`, `web/install.sh`, `app/tests/cli.sh` |
| [0002](0002-whystack-home-and-stack-lookup.md) | The whystack home and the stack lookup | `bin/whystack`, `src/setup.rs`, `src/mac.rs`, `app/release/pack-default`, `web/install.sh` |
| [0003](0003-migrate-from-the-older-setup.md) | whystack migrate moves the older setup into a home | `bin/whystack` |
| [0004](0004-projects-workspaces-and-project-top.md) | Projects, workspaces, and the project top | `bin/whystack`, `src/workspace.rs`, `src/repo.rs`, `src/mac.rs` |
| [0005](0005-safe-file-writes.md) | Safe file writes: one step, closed modes, no links | `src/atomic.rs`, `bin/whystack`, `src/edit.rs`, `src/workspace.rs`, `src/repo.rs`, `src/toolplugins.rs`, `src/setup.rs` |
| [0006](0006-edits-keep-what-others-wrote.md) | Edits keep what other programs wrote | `src/toolplugins.rs`, `src/workspace.rs`, `src/mcpsync.rs`, `src/edit.rs`, `src/connected.rs`, `src/limits.rs`, `bin/whystack`, `web/edit.js`, `web/sidefoot.js` |
| [0007](0007-one-stack-lock.md) | One lock for every writer of the stack | `bin/whystack`, `src/repo.rs`, `src/edit.rs`, `src/mac.rs` |
| [0008](0008-secrets-in-the-keychain-and-on-stdin.md) | Secrets go to the Keychain and travel on stdin | `src/keychain.rs`, `src/mcpsync.rs`, `bin/whystack`, `src/main.rs` |
| [0009](0009-mcp-server-copies-without-secrets.md) | Saved MCP server copies hold no secrets | `src/mcpsync.rs`, `src/mcp.rs`, `src/modediff.rs` |
| [0010](0010-mcp-sync-between-agents.md) | MCP servers turn on and off per agent through its own CLI | `src/mcpsync.rs`, `src/toolplugins.rs` |
| [0011](0011-project-mcp-status-and-sign-in.md) | Project MCP status and sign-in stay in each agent | `src/mcp.rs`, `src/providers.rs`, `web/pickmode.js` |
| [0012](0012-connected-agents-and-notices.md) | whystack asks only connected agents, and tells changes as notices | `src/connected.rs`, `web/notices.js`, `web/auth.js`, `web/manage.js` |
| [0013](0013-link-plugins-and-a-core-only-computer.md) | link installs plugins, and the computer holds core only | `bin/whystack`, `src/mac.rs` |
| [0014](0014-stack-config-inherit-and-names.md) | Stack config: inherit, names, and the MCP file contract | `bin/whystack`, `src/edit.rs`, `web/model.js` |
| [0015](0015-mode-switch-and-undo.md) | A mode switch keeps the old values and undoes only its own keys | `bin/whystack`, `src/mac.rs` |
| [0016](0016-trust-and-approval-of-project-files.md) | A project file from someone else needs a yes | `bin/whystack`, `src/mac.rs`, `src/toolplugins.rs`, `web/pickmode.js`, `web/manage.js`, `web/toolswitch.js` |
| [0017](0017-apply-preview-and-diff.md) | Apply shows a diff first and makes only that change | `src/modediff.rs`, `src/mac.rs`, `bin/whystack`, `web/pickmode.js`, `web/projects.js`, `web/hosted.js` |
| [0018](0018-update-queue-and-lanes.md) | Updates run in a server queue, one lane per installer | `src/updates.rs`, `web/updaterun.js`, `web/manage.js`, `web/sidefoot.js` |
| [0019](0019-update-dialog-acts-only-on-what-you-saw.md) | The update dialog acts only on what you saw | `web/updaterun.js`, `web/sidefoot.js` |
| [0020](0020-usage-tokens-and-prices.md) | Usage, tokens, and prices come from local logs | `src/tokens.rs`, `src/usage.rs`, `src/prices.rs`, `web/usagemodal.js`, `web/welcome.js` |
| [0021](0021-plan-limits-and-resets.md) | Plan limits and resets come from each CLI | `src/limits.rs`, `src/resets.rs`, `web/manage.js` |
| [0022](0022-local-server-secret-and-pairing.md) | The local server needs a page secret, and a person pairs each browser | `src/main.rs`, `src/pair.rs`, `src/web.rs`, `web/auth.js` |
| [0023](0023-outside-sources-and-provider-clis.md) | Outside sources and provider CLIs | `src/providers.rs`, `src/mac.rs`, `src/acp.rs`, `src/web.rs`, `web/manage.js` |
| [0024](0024-tool-plugins-per-project.md) | Tool plugins: added, on everywhere, or on per project | `src/toolplugins.rs`, `web/toolswitch.js`, `web/edit.js` |
| [0025](0025-project-and-stack-file-editors.md) | Project and stack file editors | `src/workspace.rs`, `src/repo.rs`, `web/projects.js`, `web/edit.js`, `web/plugins.js` |
| [0026](0026-monochrome-design-and-contrast.md) | A monochrome design that meets WCAG contrast | `web/app.css`, `web/manage.js`, `web/usagemodal.js`, `web/welcome.js`, `src/main.rs` |
| [0027](0027-layout-and-narrow-windows.md) | Layout: only main scrolls, and narrow windows reflow | `web/app.css`, `web/dom.js`, `web/welcome.js`, `web/sidefoot.js` |
| [0028](0028-keyboard-focus-and-screen-readers.md) | Keyboard, focus, and screen readers | `web/dom.js`, `web/app.js`, `web/navorder.js`, `web/palette.js`, `web/check.js`, `web/edit.js`, `web/updaterun.js`, `web/usagemodal.js`, `web/projects.js`, `web/sidefoot.js`, `web/app.css` |
| [0029](0029-redraws-late-replies-and-browser-storage.md) | Redraws keep state, late replies do not win, and storage can be off | `web/manage.js`, `web/usagemodal.js`, `web/updaterun.js`, `web/sidefoot.js`, `web/check.js`, `web/navorder.js`, `web/resize.js`, `web/app.js` |
| [0030](0030-hosted-page-and-routing.md) | The hosted page, export, and routes | `src/main.rs`, `web/hosted.js`, `web/dom.js`, `web/welcome.js`, `web/app.js`, `web/auth.js` |
