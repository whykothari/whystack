# Refactoring

You own the contract. The structure changes. The behavior does not.

If the cleanup finds a missing feature or a real bug, split it out. Ship the structure change first. A redesign is permitted, but name it and route it to [Feature](feature.md).

1. Pin the behavior first. Use `how` to learn the contract. Then write a test, a snapshot, or a script that records the current behavior. If the area has no tests, write the pin before you move code. A type check or a lint is not a pin.
2. Name the structure that the code is missing, per Model the domain. Keep plain code when its shape is already clear. The new shape must remove branches or invalid states, not add layers.
3. Name the target shape: the module layout, types, and call graph that you would build today.
4. Subtract before you add. Delete dead code, wrappers with one caller, extra checks, and stale references before you add the new shape. Revert a cleanup that only "might help".
5. Move in small steps. Keep the pin green after each step. For an API change, move every caller and delete the old API in the same change, with no shims. Check each rename against the files, because renames miss strings, docs, and back-references. Give the mechanical edits to a subagent with an exact scope.
6. Prove that the behavior did not change, on the real artifact. For a large change, run a script that compares old and new output.
7. Keep the change only if it makes the code easier to read. If it does not, revert it.
8. Make small, ordered commits: the deletions, then the new shape, then any cleanup. Open the PR with the `pr` skill.

Reply: the structure that changed, the pin, the proof that behavior is the same, what is easier to read now, and what you reverted.
