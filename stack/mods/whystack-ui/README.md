# whystack-ui mod

A Claude Code mod that adds the `/whystack` command. The command opens whystack-ui, the page that shows and edits your stack, in your default browser.

If whystack-ui already runs on `localhost:4747`, the command opens that page. If not, the command runs `whystack ui` apart from Claude Code, so the page keeps running after the session ends. `whystack ui` then opens the browser. In a clone of whystack with no `whystack-ui` on your PATH, the first start builds it, which can take a minute.

The command runs at once, also while Claude works, and it uses no model request.

Requires Claude Code 2.1.287 or later, and the `whystack` CLI on your PATH or in `~/.local/bin`.
