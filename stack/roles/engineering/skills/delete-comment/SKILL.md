---
name: delete-comment
description: "Sort every code comment in a codebase or a folder into Tautology, Stale, Excuse, or Decision Record, then delete it, and file an issue for each hack that a comment hid. Then tighten the comment ratchet. Use for /delete-comment, 'delete the comments', or 'clean the comments'."
disable-model-invocation: true
---

# Delete comments

Code says what it does. A comment either repeats the code, goes stale, hides a hack, or records a decision. The code, its names, and its tests carry the decision. A hack gets an issue.

## Scope

Use the folder that the user names. With no folder, use all source files that git tracks, and skip generated and vendored files. Tool directives are not comments, so leave them: a shebang, `# shellcheck`, `#[...]`, `// eslint`, a license header, and a config line that justifies a dependency feature.

## Sort each comment

Read each comment with the code under it. Doc comments (`///`, `//!`, JSDoc, docstrings), CSS comments, HTML comments, and `#` comments all count.

| Kind | Sign | Action |
| --- | --- | --- |
| Tautology | It says what the code already shows, or repeats a name. | Delete it. |
| Stale | It names code, a flag, or a behavior that no longer exists or no longer matches. | Delete it. |
| Excuse | It defends a hack, a workaround, a magic value, or a known gap: "for now", "until", "cannot", a fallback that hides a fault. | Delete it, and file an issue to fix the hack. |
| Decision Record | It records a non-obvious choice: why this design, a security rule, a hidden order, a trade-off. | Delete it. If the rule is not clear from the code, make it clear with a name or a test. |

If you cannot sort a comment with confidence, leave it in the code and list it in the report. The ratchet lets it stay.

Work in groups of files. Give each subagent its own files, and have it log each Excuse with the file, the line, the text, and a short note. Subagents never commit.

## Excuses become issues

File one issue for each hack, not one for each comment. Put the comments that defend the same hack in one issue. Each issue names the file and line at the base commit, quotes the comment, and says what a fix looks like. Label it `bug` or `enhancement`. Check the open issues first, so you do not file a duplicate.

## Tighten the ratchet

The repo bans new comments with a ratchet: a baseline file holds the comment count of each file, and the check fails when a file has more. In whystack, run:

```bash
app/tests/comments.sh --update
```

Then run `app/tests/comments.sh` and the repo's other checks and tests. Commit the new baseline with the deletions. A repo without a ratchet gets one in the same PR: a script that counts the comment lines of each file, a baseline file, and a CI step.

## Report

Give the comment lines before and after, the count per kind, the issue links, and the comments that stayed, with the reason for each.
