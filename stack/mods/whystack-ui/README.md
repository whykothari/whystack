# whystack-ui mod

A Claude Code mod that adds the `/whystack` command. The command opens whystack-ui, the page that shows and edits your stack, in your default browser.

If whystack-ui already runs on `127.0.0.1:4747`, the command opens that page. It opens it through `ui-open-4747.html` in the whystack state folder, a file that only you can read and that holds the page secret, so the browser can use the page. Another browser on the Mac can sign in from the page: it shows a code and a button, and macOS asks you to allow it. If not, the command runs `whystack ui` apart from Claude Code, so the page keeps running after the session ends. `whystack ui` then opens the browser. In a clone of whystack with no `whystack-ui` on your PATH, the first start builds it, which can take a minute.

The command runs at once, also while Claude works, and it uses no model request.

Requires Claude Code 2.1.287 or later, and the `whystack` CLI on your PATH or in `~/.local/bin`.

## /mode

`/mode` shows the mode of the repo that the session works in. `/mode <mode>`, such as `/mode design`, switches it. The command runs `whystack mode` in the folder of the session, the same command that a terminal and whystack-ui run. The pick goes in `.whystack/config.toml` at the top of the repo, and the computer keeps core only. whystack asks first when the project has a file that this computer has not approved yet, tracked by git or not, such as `.whystack/config.toml` with keys other than the mode, and for every file in a `.codex` folder, tracked, untracked, or ignored. Read each file it names, then run `/mode <mode> --yes`. Start a new session to use the new mode.
