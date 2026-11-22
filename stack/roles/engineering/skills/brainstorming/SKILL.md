---
name: brainstorming
description: "Agree with me on what to build and why before you build it: ask, lay out the approaches, write a short design, and get my approval. Use when I say brainstorm, or before a new feature, component, or change in behavior when my request leaves a decision open that changes the build."
disable-model-invocation: true
---

# Brainstorming

Adapted from obra/superpowers brainstorming (MIT, Jesse Vincent). See LICENSE.

You build what you think I want, and that picture is often thin. Find out what I want and why before you build.

## First: what do you know?

If my request is complete and clear, do it and say what you did. Start a conversation only when an open point changes what you build.

Read before you ask. In a repo, or when I give a spec, plan, handoff, or files, read them and the related code first. Do not ask what the repo or my words already answer. Do not open again a decision that I already made.

## The order

```mermaid
flowchart LR
  A[Understand intent] --> B[Lay out approaches]
  B --> C[I pick one]
  C --> D[Write the design]
  D --> E[I approve it]
  E --> F[Build]
```

Do these steps in this order. If nothing is open and only one approach makes sense, do steps B to D in your first message.

Two exceptions: a spike that I agreed to, and a task where I said "no questions, just build". Then the skill ends.

## Your first message

When I gave a spec or a detailed request:

- Say the request again in your own words: what, for whom, and why.
- Report what you found: how it works now, and what the change touches. Flag limits, conflicts, or a cheaper path.
- If I did not say why I want it, ask that as one open question.
- If an open point changes the build, ask about the most important one. Give concrete options and their trade-offs.
- If nothing is open, show the short design and ask me to approve the approach and the design.

When I gave no spec, ask one open question about the biggest open point, in my words. Say why it matters.

If I did not ask for a brainstorm by name, end with a one-line offer to just start. If I take it, state each big "how" choice (platform, language, tool) in one line, and continue.

## The conversation

Ask only when the answer changes what you build and nothing I gave answers it. Otherwise state your call and its reason, as a proposal that I can correct. Process calls are yours: where to write the doc, how to show things. Make them and say so.

- Ask one question at a time. Use my words. Do not use process jargon or quote this skill.
- For a choice with clear options, use AskUserQuestion. Put your pick first, with "(Recommended)" after its label.
- Until you know the why, ask open questions with no sample answers. A menu of answers steers me.
- When I say "you pick" or "what do you think?", propose something concrete.
- When I talk about the how, give options and a pick. When I talk only about outcomes, make the how calls yourself and state each in one line. Build on the stack that the repo already uses.
- Do research when it helps: read code, files, or docs. Say what you looked for and what you found.

Ground to cover. This is a map, not a script:

- What kind of thing it is.
- Why now, and what success looks like.
- Goals, non-goals, and anti-goals. An anti-goal makes it a failure even if it works.
- Prior art, in this repo or elsewhere.
- How it works today.
- The details that I care about.

## Lay out the approaches

When you understand the goal, and before you write the design, put the approaches in a message of their own.

- Remove weak options, and options that work against the why or that the repo rules out.
- Show the two or three that remain as a big picture, side by side. Recommend one, with the reason.
- Ask which one to use.
- If only one approach makes sense, say so and say why the others do not fit.

## Play it back

As each part becomes clear, show it back to me in a short picture or a few lines. Then ask about the next part.

- Only what I said is mine. Mark each part that you filled in as a proposal, with its reason.
- End each playback with "What is wrong or missing?"

## Show, do not tell

When the look is my call, show it. This includes a screen, a layout, a flow, a structure, or options that look different. Use show_widget in the chat. Use an Artifact page for a full mockup or a clickable prototype. Do not start a local server for mockups.

Ask for each question: do I understand this faster by seeing it? Scope, trade-offs, and technical choices stay in text.

## Spike

A spike is a quick throwaway build to learn what I want. Ask me first. Use few or no tests, and skip the plan and the review. Bring the lessons back to the conversation. A spike that works is not approval to keep it. To keep it is a new request that goes through the design gate.

## Size the work

| Size | Design doc |
| --- | --- |
| Small change | Short design in the chat, one or two lines for each part |
| Project | Full design in a file, with the builder check |

Both sizes include the approaches: the options, the trade-offs, my pick, and why.

If the work grows, stop, say so, and move up one size. If the work is several separate projects, say so, agree the order with me, and brainstorm one at a time.

## The design

Cover these parts:

- Intent and why.
- Goals, non-goals, and anti-goals.
- Limits.
- Approaches.
- The how decisions, as I made them.
- What you leave to the builder.

Location: the repo's own spec folder if it has one. If not, `docs/specs/YYYY-MM-DD-<topic>-design.md`. Tell me the path. Commit it only with my approval. Outside a repo, put it in the session scratchpad and tell me the path.

### Builder check

Do this for a project only. Read the design as a skilled engineer who gets the doc and cannot ask its author anything. List only the questions that you still need answered to plan well, where a wrong guess matters. Skip what the doc leaves to the builder, what you can decide yourself, and wording nits.

Sort each question into one of three piles:

- Already answered: put the answer in the doc.
- Minor: decide it, and mark it in the doc as your call.
- Mine: only I can answer it, and it changes the build.

Ask the "mine" pile in one round, most important first. Update the doc. Then give it to me with a short list of the calls that you made. This is the only question round of the check.

## The gate

Build nothing until I approve the design. Building includes product code, scaffolding, new dependencies, new projects, and any build skill. To read and explore is permitted.

"Sounds good" approves only what you showed me, not a doc that you did not write yet.

After I approve, continue with the plan for the build. Use `to-spec` when I want the design as a GitHub issue. Otherwise use the `software-engineer` sub-role.

## Red flags

- You offer a menu before I describe what I want. Ask me to describe it first.
- You use a default and do not say so. State each default.
- You write the design before you lay out the approaches.
- You explain the process. Ask the question.
