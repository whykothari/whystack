---
name: pr
description: "Open a PR (pull request) that a reviewer can check fast: small ordered commits, and a body with the problem, a picture of the change, proof that it works, and the merge risk, in Simplified Technical English. Use when you commit work for a PR, open a PR, or write or update a PR body."
disable-model-invocation: true
---

# PR

Adapted from mattpocock/skills pr (MIT, Matt Pocock). See LICENSE.

The approval gates in `~/.agents/AGENTS.md` apply to each commit, push, and PR.

## Steps

1. Worktree. When the change is more than a few lines, work in a git worktree off the main branch. Give each parallel subagent its own worktree.
2. Commits. Give each commit one purpose that can land alone. Put the commits in an order that tells the story. When the fix belongs in the last commit, amend that commit. When the fix can stand alone, make a new commit. Match the commit style of the repo. Do not repeat the subject in the body.
3. Size. Prefer several narrow PRs to one large PR. In a stack, the root PR targets the main branch, and each child PR targets its parent branch. After a parent PR merges, read the child's `baseRefName` and retarget the child to the main branch.
4. Scope. Before each push, compare the diff with the PR title. When the diff does more than the title says, move the extra work to its own PR, or open an issue for it.
5. Before review. Do the clean-up checks in `~/.agents/AGENTS.md`. Use the `unslop` skill on the title, the body, and each commit message.
6. Body. Write the body with the template below. The reviewer has the diff, so make the body a one-minute brief.
7. Ready. Open each PR as ready, not as a draft. Before you report a PR ready, run `gh pr view <number> --json body,headRefOid`. Check that the body has the proof images and that they show that head. An open PR does not start a watch on CI (continuous integration). Watch CI only when I ask.

## Template

```markdown
## Summary

<problem and approach, in one to three sentences>

<diagram, diff sketch, or tree>

<optional: scope and trade-offs that a reviewer would ask about>

## How to test

1. <`gh pr checkout <number> --detach`>
2. <the exact start command and port>
3. <what to look at before and after>
4. <edge cases: dark mode, phone width, failure>

## Evidence

- **Before:** <screenshot, output, or failed test run>
  **After:** <screenshot, output, or passed test run>

## Merge danger

**Door:** <one-way or two-way>

<optional: one or two sentences>

**Blast radius:** <one word>

<who or what the merge touches, and why that is safe or not>
```

Drop an optional line that has nothing to say.

## Writing rules

Write all prose in the PR body in Simplified Technical English (ASD-STE100). These rules are hard limits. Code blocks, diagrams, and trees are exempt.

- Do not write a preamble. Start each section with its main fact.
- Write a procedure sentence with 20 words or fewer.
- Write a description sentence with 25 words or fewer.
- Give a paragraph one topic and 6 sentences or fewer.
- Use noun clusters of 3 words or fewer.
- Write one instruction in each sentence. Start it with the verb or with the condition.
- Use the active voice and name the actor. Use the passive voice only when the actor is unknown.
- Use simple tenses only: infinitive, imperative, simple present, simple past, and simple future.
- Do not use an -ing form unless it is a technical noun or a modifier.
- Do not use a phrasal verb. Write "start", not "kick off".
- Do not use a semicolon. Write two sentences.
- Keep the articles and the relative pronouns.
- Use one word for one meaning. Do not change between synonyms.
- Use the plainest common word. Write "check", not "validate".
- Keep real technical names. Explain a necessary technical term in five words or fewer the first time.
- Expand each acronym the first time.
- Copy code, commands, paths, flags, names, numbers, and error text exactly.
- If the repo has a `GLOSSARY.md`, use its domain words.

## Sections

### Summary

Start with the problem and the approach, in one to three sentences. Name scope limits and trade-offs only when a reviewer would ask about them.

Use the smallest picture that makes the main point clear. Put each picture next to the short text that it supports. Show only the calls, files, props, states, and boundaries that the reviewer needs.

Use one picture or a few pictures. Do not use all of them.

- To show logic or an algorithm, use pseudocode:

```text
on(save)
  if content is unchanged
    return cached result
  write new content
  return fresh result
```

- To show the control flow at runtime, use a call tree:

```text
submitForm
  createSession
    persistPrompt
    launchAgent
  navigateToSession
```

- To show the UI (user interface) structure, use a component tree. Include the state and the module boundaries that are important:

```text
<SessionPage> (apps/example/src/routes/session.tsx)
  useSessionEvents()
  <SessionToolbar>
    <RunSkillButton> (packages/ui)
```

- To show the job of each file, or a large refactor, use a shallow file tree:

```text
src/
├── commands/       # parses user actions
├── sessions/       # owns session state
└── transport/      # sends API requests
```

- To show how components interact, or a control flow or data flow, use Mermaid:

```mermaid
sequenceDiagram
    participant User
    participant UI
    participant Daemon
    User->>UI: choose command
    UI->>Daemon: send expanded prompt
    Daemon-->>UI: stream result
```

- Use a `diff` when the point is the change and the shape around it already exists. Give the diff the same shape as the topic.

For a component change:

```diff
 <SessionPage>
   useSessionEvents()
   <SessionToolbar>
+    <RunSkillButton />
   <SessionTimeline>
+    <SkillResultCard />
```

For a change to the file layout:

```diff
 src/
 ├── commands/
+│   └── show-me.ts       # expands the slash command
 ├── sessions/
-└── transport.ts
+└── transport/
+    ├── client.ts
+    └── stream.ts
```

For a change to a call tree or a call stack:

```diff
 submitForm
   createSession
     persistPrompt
+    expandSkillMention
     launchAgent
-  navigateToSession
+  navigateToSession
+    subscribeToEvents
```

For a change to the state or the control flow:

```diff
 on(save)
-  write content
+  if content is unchanged
+    return cached result
+  write new content
+  invalidate cache
```

- Show the full block when most of it is new. Also show it when a cut hides ownership or order, or when the reviewer needs a target shape to copy:

```ts
function expandSkill(command: string): string {
  const skillName = command.slice(1);
  return `use the ${skillName} skill`;
}
```

### Evidence

Show concrete proof that the change works. Show a before and an after.

- If the change is visual and the environment can take screenshots, use screenshots. They are the best proof.
- If not, use the result of a real run, such as test results or console output. Name each command or check and its result. Show the exact test that failed before and passes now.
- If a video proves a claim better, add a video.
- Put long logs in a linked file, not in the body.
- If you have no before proof, say so. Never make up proof.
- Proof from fake data or a stand-in app is not proof that the change works. Label it as fake. If the sandbox blocks the real app, ask once for access before you build a stand-in.

Screenshots:

- Before each shot, draw a red outline on the change with a temporary style in the page. Remove the style after the shot.
- Blur private figures, such as tokens, costs, and limits, with a CSS `filter: blur()` on those elements only.
- Take light, dark, and a 375 px width, plus one before shot from the main branch. Show each state that the PR changes, at its target width.

Images:

- Attach images with `gh pr create`, `gh pr edit`, or `gh pr comment` and `--attach`. In the body file, refer to each image by its relative path, for example `./after.jpg` inside an image link. Check `gh pr <command> --help` first, not memory.
- Never commit images to the repo or to an assets branch.

### How to test

Give steps that the reviewer can copy. Use `gh pr checkout <number> --detach`, because a plain checkout fails when another worktree has the branch. Give the exact start command and port, what to look at before and after, and the edge cases.

### Merge danger

Door: write "one-way" or "two-way". You can go back through a two-way door. You cannot go back through a one-way door. A PR that is easy to revert has a lower risk. A change with a destructive action or a decision that is hard to undo is a one-way door.

Blast radius: write the possible effect of the PR in one word. Then name the users or systems that the merge touches, and say why that is safe or not. Think of all possible effects, for example layout shift, failures for code that uses this code, or the layout on mobile.
