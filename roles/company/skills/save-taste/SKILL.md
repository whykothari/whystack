---
name: save-taste
description: Save one of my preferences or lessons to my private why-me repo as a pull request. Question me visually until the rule is exact, then open the PR. Use for /save-taste or when I say "save this taste" or "remember this preference".
disable-model-invocation: true
---

# Save taste

Turn what I just said or corrected into one exact rule in why-me, and open a pull request for it.

## 1. Find the file

- The role is the role of this session. Ask if it is not clear.
- The file is the `<role>-taste` skill. Find its real path: resolve the link `~/.agents/skills/<role>-taste/SKILL.md`. The repo is the git root of that path.
- If the skill is not installed, say that why-me is not set up on this machine and stop.

## 2. Question me

Ask one round at a time, with a big picture: a visual tool if this agent has one, else short plain lines. Put your proposed answer first in each question. Stop when each field is exact:

- **Section:** the role, or one sub-role.
- **Strength:** MUST, PREFER, AVOID, or NEVER.
- **Rule:** one imperative sentence that a stranger can follow.
- **Why:** one short reason.

Then read the file. If a rule says the same thing, propose to merge. If a rule conflicts, ask me once which one stays, and remove the other.

## 3. Show and confirm

Show the final line and its section as one big picture. Change nothing until I say yes.

## 4. Open the pull request

1. In the why-me repo: `git switch -c taste/<role>-<short-slug>` from an up-to-date `main`.
2. Add the line under its section: `- <STRENGTH> <rule>. why: <reason>`.
3. If the file is over 120 lines, propose merges in the same PR.
4. Commit with the message `<role>: <rule in a few words>`. Use my git identity only. Add no AI attribution.
5. `git push -u origin HEAD`, then `gh pr create --fill`.
6. Give me the PR link. Switch back to `main`.
