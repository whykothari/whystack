# whystack-ui mod

A Claude Code mod that adds the `/whystack` command. The command opens whystack-ui, the page that shows and edits your stack, in your default browser.

If whystack-ui already runs on `127.0.0.1:4747`, the command opens that page. It opens it through `ui-open-4747.html` in the whystack state folder, a file that only you can read and that holds the secret of that start, so the browser can use the page. If not, the command runs `whystack ui` apart from Claude Code, so the page keeps running after the session ends. `whystack ui` then opens the browser. In a clone of whystack with no `whystack-ui` on your PATH, the first start builds it, which can take a minute.

The command runs at once, also while Claude works, and it uses no model request.

Requires Claude Code 2.1.287 or later, and the `whystack` CLI on your PATH or in `~/.local/bin`.

## /mode

`/mode` shows the mode of the repo that the session works in. `/mode <mode>`, such as `/mode design`, switches it. The command runs `whystack mode` in the folder of the session, the same command that a terminal and whystack-ui run. The pick goes in `.whystack/config.toml` at the top of the repo, and the computer keeps core only. When git tracks that file and it changes keys other than the mode, whystack asks first: read the file, then run `/mode <mode> --yes`. Start a new session to use the new mode.
