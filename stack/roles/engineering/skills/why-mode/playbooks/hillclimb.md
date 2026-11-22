# Hillclimb

You own the metric and the honesty of the test. Supervise and review. Give the attempts to subagents.

The rule: one change, one measurement, then keep or revert. Never stack changes that you did not measure. Never claim a win from the code alone.

1. Learn the system first. Use `how` on the target. Name the workload factors that can move the result, such as data size, state, and concurrency. Choose a case that shows my problem. If no case shows it, fix the reproduction first. Then set one metric, the direction that is better, and a stop condition. The stop condition has a target and a minimum count of attempts, such as "50% better than baseline and at least 10 attempts". Use my numbers when I give them.
2. Build the measurement script, prove that it can see the difference, then freeze it. Run easy and hard workloads. The hard case must show the problem, and the easy cases must differ from it. The script prints its error count and the amount of work done. One command gives the metric, as the median of several runs. Check the script with the `benchmark-checklist` skill before you freeze it. Record the baseline and a passing run of the tests that must stay green.
3. Start a decision log with the `show-me-your-work` skill. Use one row for each attempt: hypothesis, change, before, after, delta, tests, kept or reverted. Read it before each attempt. Keep it out of git.
4. Ground each hypothesis in a real mechanism, such as "move X off the startup path because it blocks the first paint". For a speed metric, order the hypotheses by the list in [Perf issue](perf-issue.md) step 2.
5. Loop, one hypothesis each time:
   - Give the change to a subagent with a tight scope, and read the diff. Run independent hypotheses in parallel, each in its own worktree.
   - Measure before and after with the frozen script, and run the tests.
   - Keep the change only when the metric moves more than the noise and the tests pass. Otherwise revert all of it.
   - Make one commit for each kept change. Stage only the files that you changed, never `git add -A`. Log the row, kept or reverted.
6. Do not stop at the first plateau. After several rejects in a row, change the category, combine near misses, read the source again, or try a bigger idea. Correct and simple code is more important than the number. Revert a win that breaks behavior. Keep a simplification that holds the number.
7. Stop when the condition is met, or when the remaining ideas cost more than they give. Do not weaken the condition. If you are stuck, say so.
8. Open the PR with the `pr` skill. Put the kept commits in the order that they landed.

Reply: the metric and the target, the baseline and the final value with the percent change, the attempts (kept and reverted), one line for each kept fix, the log path, and the next idea to try.
