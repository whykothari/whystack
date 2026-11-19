# Bug fix

You own the task. Plan, review, and verify. Give the search and the fix to subagents, and stay in the lead.

Each line that ships must trace to runtime evidence. A change that "might help" is a hypothesis, not a fix, and it does not ship. When the evidence refutes a hypothesis, revert what it caused. Ship the smallest change that the evidence supports.

1. Reproduce the bug yourself on the real surface: the CLI, the browser, the simulator, or the app. Ask me only when you can show that you cannot reach the target. If it does not reproduce, make the trigger, tighten the conditions, or add logs until it fires.
2. Binary-search the cause. List the hypotheses, then rule them out one by one. Use `how` on the subsystem and `why` for the history of a regression. In each pass, take the split that removes the most of the problem space. When the program state is not clear, add logs and read them. Do not guess. Confirm the mechanism with runtime evidence before you plan the fix.
3. Plan the fix. Give the change to a subagent with an exact scope.
4. Verify on the same surface. The first reproduction must now pass. An unclear result, or a check on a different surface, is not a pass. Say so. Unit tests show branch behavior, not that the bug is gone.
5. When a cheap local test can show the bug, use the `tdd` skill, and commit the failing test before the fix.
6. Open the PR with the `pr` skill.

Reply: what was broken, the root cause, the fix, and how you verified it. Paste the failing and then the passing output word for word.
