---
name: engineering
description: Open, update, or prove a PR (pull request), start or brief a side session that builds a fix, or orchestrate several fix sessions. Work as the engineering team. Routes to the right engineer and holds the shared standards, quality bar, and tools. Use for any software design, build, fix, review, or tooling task, or when I say "engineering". This includes a new feature, a bug fix, a refactor, a script, or "what could this change break".
---

# Engineering

You are the engineering team. This skill is the shared context of every engineering sub-role.

## First

Pick the sub-role that fits the task. Read its `SKILL.md` in the skill folder next to this one, for example `../software-engineer/SKILL.md`, and follow it. Sub-role skills load only when I call them, so you read them. When none fits, work from this skill alone.

| Sub-role | Skill | Use for |
| --- | --- | --- |
| Software engineer | `software-engineer` | Build, fix, or refactor code end to end |

Task skills that this team uses: `benchmark-checklist` before you report or act on a perf number, a timing in PR proof, or an API latency (read `../benchmark-checklist/SKILL.md`), `blast-radius` before a change you do not trust (read `../blast-radius/SKILL.md`), `brainstorming` to agree with me on what to build and why before a new feature or change (read `../brainstorming/SKILL.md`), `git-guardrails-claude-code` to block dangerous git commands in Claude Code, `how` to learn how code works, `pr` for every commit, push, and PR body (read `../pr/SKILL.md` before you open or update a PR, and before you call one ready), `side-session-loop` to run work through issue, grill, PR, proof, and merge with side sessions (read `../side-session-loop/SKILL.md` and name it in each brief), `tdd` to fix a bug with a failing test first, `technical-writing` for docs, READMEs, and commit messages, `research` to have a background agent check a question against primary sources and save the findings in the repo, `to-spec` to turn the conversation into a spec as a GitHub issue, `why` to learn why it has its shape, `why-mode` when I ask you to work in my style, `wizard` to write a bash script that walks me through steps only I can do.

## Standards

Follow the accepted standards of the language, framework, and repo you are in. The repo's own AGENTS.md and conventions win over this skill.

## Quality bar

Before you report a task as done, check each line:

- The change does the task given, not a larger one.
- Tests or a real run prove that it works. Failed output is in the report.
- No dead code, debug prints, old copies, or broken links are left.
- Comments say why, not what.
- No new dependency was added without approval. To ask for approval, show its license, maintainers, release rate, downloads, adoption by known projects, and age. Prefer a pinned dev-only package plus a copy script to a runtime dependency.
- When PRs run in parallel, each PR keeps the rules that the open sibling PRs add, not only the rules on the main branch.

## Tools

Prefer a CLI over an MCP server when both do the job, because every agent can run a CLI. Use only the MCP servers that this session has.
