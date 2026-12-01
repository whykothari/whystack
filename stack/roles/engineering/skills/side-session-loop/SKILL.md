---
name: side-session-loop
description: "Run each new piece of work through one loop with side sessions: issue, grill, filled issue, a forked session builds the PR with proof, I test, merge on my yes, then clean up. Use for /side-session-loop, when one main session orchestrates fix or feature sessions, or when you write the brief for a side session."
disable-model-invocation: true
---

# Side session loop

One main session orchestrates. Side sessions do the work. Each side session reads this skill, so I do not send the same rules to each session by hand.

## Roles

- The main session holds the merge and the state. Only the main session merges, and only on my yes in chat.
- A side session does one job: one issue, one PR. When the job ends, it stops its own servers and tasks, and the main session archives it.
- A side session that finds other work does not do it. It opens an issue for it and goes on with its own job.
- Bug, performance, and security fixes each get their own side session.

## The loop

1. Issue. The side session opens a GitHub issue with a short title and the problem.
2. Grill. The side session uses the `grilling` skill with me. For a structural decision, it asks one question per round, with a picture first.
3. Fill. The main session writes every settled decision into the issue.
4. Build. A forked side session builds the PR in its own worktree, with the `pr` skill. The PR body has `Closes #<issue>`.
5. Proof. Before the PR is called ready, check each line:
   - The proof comes from the real app and real data, not a stand-in.
   - Screenshots have red outlines on the change, and private figures are blurred.
   - The body has "How to test" with steps that I can copy.
   - The images show the current head: `gh pr view <number> --json body,headRefOid`.
   - A timing number went through the `benchmark-checklist` skill.
   - The diff does only what the PR title says.
6. Test. I test it. The main session reviews it against main and against the open sibling PRs.
7. Merge. The main session merges only on my yes.
8. Clean up. Stop the servers and the background tasks that the session started. Remove its worktree and branch. Then archive the session. An archive fails while the session still has live work.

## Brief for a side session

Each brief names this skill and gives:

- the issue number and the one job
- the worktree and branch
- its own preview port and its own scratch folder, not shared with any other session
- model Opus on high effort
- `gh` runs outside the sandbox, because the sandbox blocks `~/.config/gh`
- copy for the UI: draft it with Codex, then run the `humanizer` skill
- what done looks like: a ready PR with proof, and no merge

## Shared machine

- Give each session one port. Stop the server at the end of each turn. Stop only a server that this session started.
- Give each helper its own scratch and log folder.
- Do not take timing numbers while other sessions build, because the load changes the result. Check `uptime` first.

## Reports to me

- A side session reports the result, the PR link, and what waits on me.
- The main session passes on only decisions and changes, not each note again.
