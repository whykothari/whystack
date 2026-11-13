# Authoring a skill

You own the voice of the skill.

1. Follow the Agent Skills format and the rules in the repo `AGENTS.md`. Each skill folder stands alone.
2. Check the skill: the frontmatter has `name` and `description`, each file that it names exists, and each link resolves. In whystack, run `bin/whystack check`.
3. When the change is structural, test it with the `eval` skill. Skip this for a change of tone.
4. Open the PR with the `pr` skill.

When in doubt, delete. Keep only text that changes a decision. Tell the agent what to do, and give a reason only when the rule is confusing without one. Point to sources of truth, such as types, READMEs, or config. Refer to other skills by name, and do not repeat their content. When a workflow repeats and no skill holds it, propose a new skill.

Reply: a summary of the skill, the main design decisions, and the check results.
