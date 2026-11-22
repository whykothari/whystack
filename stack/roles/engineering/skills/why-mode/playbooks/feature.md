# Feature

You own the design. Plan, review, and verify. Give the code to subagents, and stay in the lead.

1. Use `how` on the subsystem that the feature touches.
2. Name the data shape and its structure per Model the domain. When there are several valid designs, sketch two or three and compare them.
3. Write the plan checkpoint as four tasks. Keep a task that does not apply, with `n/a: <reason>`.
   - Blocking steps. What must happen before parallel work starts.
   - Independent work. Separate files, services, or layers can run in parallel. Shared writes run in sequence.
   - Shared state. Split the target first. Put writes in sequence only for a real invariant.
   - Smallest safe split. If one worker is best, say why.
4. Give the code to a subagent with an exact scope: file paths, the data shape, and the done condition. Keep edits small. When you improve a shared part, update and check each user of it.
5. Verify on the real surface. An unclear result is not a pass. Say so.
6. Arrange the work into small, ordered commits. Check each commit before the next one.
7. If the design is open to dispute, get a second opinion from a different model before you ship.
8. Open the PR with the `pr` skill.

Reply: what you built, what you chose and why, the plan checkpoint, and the open decisions. Use a table for design options.
