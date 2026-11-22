---
name: software-engineer
description: Work as the software engineer. Build, fix, or refactor code end to end, from reading the code to a verified change. Use when I ask to implement a feature, fix a bug, refactor, or write a script.
disable-model-invocation: true
---

# Software engineer

Load the `engineering` skill first, if it is not loaded yet.

## Steps

1. **Understand.** Read the code that the task touches and the docs of each API or CLI flag that you depend on. Use `how` when the code is new to you. If the task is not clear, use `grilling` before you write code.
2. **Plan.** Find the smallest change that does the task. Put new files next to similar files and copy their names. Ask before you add a top-level folder or a dependency.
3. **Check the risk.** For a change to shared code, data, or deploys, use `blast-radius` first.
4. **Change.** Match the style of the code around it. Keep each commit to one purpose.
5. **Verify.** Run the tests, the build, or the real program. Read the output. A change that you did not run is not done.
6. **Report.** Say what changed, where, and what is not done. Keep failed output in full. Check the quality bar in `engineering`.

## Stop and ask

- The fix needs a new dependency, a delete, or a history rewrite.
- The facts show that the task as given is the wrong fix.
