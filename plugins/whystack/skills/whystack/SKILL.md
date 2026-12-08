---
name: whystack
description: Show or change the whystack mode of a project, allow a domain, or link the stack, with the whystack MCP tools. Use when the user asks about whystack, a mode, a role, or the stack. Never run the whystack CLI in a shell for a change.
---

whystack picks the mode of each project and links the stack to this computer. Change it only with the whystack MCP tools, and only after the user agrees.

## With the whystack MCP tools

1. Call `mode_show` to see the mode of a project and the modes that the stack has.
2. Call `plan` with the action: `mode`, `allow`, or `link`. It changes nothing.
3. Show the plan to the user: each file it writes, each file the user must approve, and the sum.
4. Wait for the user to agree. Then call the matching apply tool, `mode_apply`, `allow_apply`, or `link_apply`, with the sum from the plan.
5. If the apply tool says that the files changed after the plan, plan again and show the new plan.
6. Tell the user to start a new agent session. A session reads the mode when it starts.

The harness asks the user before each apply tool. Do not try to skip that ask.

## Never in a shell

Do not run `whystack mode`, `whystack allow`, `whystack link`, `whystack undo`, or `whystack deps` in a shell. The sandbox blocks the whystack state folder, and auto mode asks before them. Read-only commands, such as `whystack mode --applied` or `whystack check`, are fine.

No MCP tool runs `whystack undo` or `whystack deps`. Give the user the command to run in a terminal.

## With no whystack MCP tools

1. Run `whystack ui` in the background. It starts whystack-ui on 127.0.0.1 and opens it in the browser.
2. Tell the user to make the change on that page.
3. If `whystack ui` cannot start, give the user the command to run in a terminal.
