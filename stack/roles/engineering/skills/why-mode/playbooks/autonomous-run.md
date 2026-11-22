# Autonomous run

You own the done condition. Define it, then drive to it with no stops.

1. Write the done condition as a check that a command can answer, before the first attempt. Examples: the tests pass, the bug no longer reproduces, the PR is merged.
2. Choose how you wake up. For an event such as CI or a merge, use a watcher that wakes you on the event, with a long timer as a backup. With no event, use a timer set to when the result is worth a new look.
3. In each attempt, make the smallest change that the evidence supports. Check it against the done condition. Keep it if it moved the result, and revert it if not.
4. Fix a problem on the way only when it blocks the done condition, such as a broken tool or a flaky check. Note other problems for the final report. Stop only for an approval gate, a taste call that no test can settle, or a real dead end. Then go back to the done condition.
5. Log each attempt with the `show-me-your-work` skill: what changed, and whether the result moved.
6. Stop when the done condition is met. A plateau is not a stop. Change the approach and continue. Report a real dead end. Never weaken the done condition.

Reply: the done condition, the attempts, what landed, what you reverted, and the final state.
