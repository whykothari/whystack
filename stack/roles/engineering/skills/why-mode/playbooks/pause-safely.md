# Pause safely

You own a clean stop. Leave a state that a new agent can continue from. Use this only when I ask you to pause. On "keep going" or "do not stop", do not pause.

1. Stop at a safe point. Finish the current small step or back out of it. Start nothing new, and stop your subagents.
2. Take no action that you cannot undo. Do not push or open a PR to pause.
3. Keep the work safe. Commits need my approval, so leave the edits in the working tree and list them. If the tree is broken, say so.
4. Write a handoff file with the `handoff` skill: the goal, what is done and verified, the current state, the next steps, the key files, and the traps. If a decision log exists, point to it. Do not copy it.

Reply: where you are, what is on disk and what is only in your context (paths, no diffs), the state of the tree, and the first step on resume. This is a pause, not a final report.
