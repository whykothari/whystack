# Perf issue

You own the measurements. Tie each fix to a measurement. Do not read the source in place of a measurement.

1. Record a baseline trace on the real surface. Before you trust the baseline or a later number, apply Explain the number and the `benchmark-checklist` skill.
2. Use `how` to ground each hypothesis. Do not claim a limit before you run it. Try these in order, cheapest first, and stop when one meets the target:
   1. Do not do it. Stop work whose result nothing uses.
   2. Do it once, not again.
   3. Do it less.
   4. Do it later.
   5. Do it when the user does not wait for it.
   6. Do it in parallel.
   7. Do it cheaper.
3. Plan the fix from the trace. Give the change to a subagent. Read the diff. Record a trace after the fix. Check each attempt before the next one.
4. Compare the two traces with a script, not by eye. An unclear result is not a pass. Say so.
5. Put the measurement in the PR.
6. Open the PR with the `pr` skill.

For a long series of improvements to one metric, use [Hillclimb](hillclimb.md).

Reply: the baseline number, the number after the fix, the change, and the trace path.
