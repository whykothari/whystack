---
name: ketchup
description: "Catch me up on what changed in this chat since my last message, in plain words and small pictures. List every item that waits on me, with what I need to decide it from the reply alone. Use for /ketchup."
disable-model-invocation: true
---

# Ketchup

Adapted from cursor/plugins pstack ketchup (MIT, Lauren Tan). See LICENSE.

Catch me up on what changed in this chat since the last message that I wrote before `/ketchup`. Help me understand each change, not only where it stands. Then show every call that waits on me, so that I can make it from your reply alone. Notifications and subagent results are not my messages. Assume that I remember my last message and nothing after it.

Use the plain words of the `bro` skill, not its task: short sentences, no jargon, like one person who catches up another. Say what changed for me, not how you did it. Say "the tests pass", not "CI is green". Leave out hashes, file paths, commands, build numbers, and test counts, unless I need one to act. Call each PR, branch, or agent by a name that I know, not by a label that you made up. If a fact needs context to make sense, give the context or leave the fact out.

Follow the active output style. If it bans markdown in chat, write each bullet below as its own plain line.

## Gather what changed

Keep this turn read-only. Make pictures only from what you already have. Do not change code, start an app or a job, or post anything. Collect your own work since my message, the reports from subagents, and the messages from anyone else in this chat. Check the current state of each PR, CI run, or agent that this chat touched. Check each number that you will show against the facts that it comes from. Say so when you correct one.

An action item is a call or a step that only I can take, such as a product choice, an approval, an action that cannot be undone, or access that you do not have. Include each item that still waits on me, also one from before my last message. Work that you can still do yourself is not an action item. Never make up a call to fill the reply. A step that I did not ask for and the work does not need is not an action item. The exception is a step that cannot be undone and waits on me: give it one line and no picture.

One call can cover many items, such as each PR in a set that waits for a merge. For each item, collect its link, what it changes for users, the evidence for your pick, its risk, and your pick. Write "unknown" for a fact that the call needs and you do not know. Leave out a link that you do not have.

## Write the reply

Spend words on the calls, not on the story. Keep what happened under 100 words, not counting pictures, and shorter when less happened. Leave out work that changed nothing for me. Give each item about 30 words. The reply grows with the number of items: two items need well under 150 words in all, not counting pictures, and thirty items need far more. Never cut items or make them smaller to stay under a word count. Do not give a count in place of a list, or a link in place of an item. A link can add depth, but the reply alone must be enough to decide.

Start with one short sentence that names what waits on me, or says that nothing does. The action items give the detail. If nothing happened and nothing waits on me, say so and stop.

Then show what happened, pictures first. Put the screenshots and videos that the work made in the reply, then any diagram that explains a change. Then give one short bullet for each thing that I asked for: what came of it, and if it is done, still running, failed, or not checked. Write each line the way you would say it out loud: "Search was slow from a missing index", not "Search review: done" or "Slow search: missing index". Name each bug that you found and fixed on the way. Each line must stay true when I read it alone. Never mark something done that still waits on me. Leave out anything that the action items say. Under the summary, give at most three short lines that change what I know or must do. Then name in one line any work left that you can do yourself.

Then list the action items. Ask the call that I own, such as merge, approve, or pick, and give your pick. A step that you would take first goes in your pick. So does anything that must happen first, and anything that cannot be undone. Give the number or link of each PR, issue, or agent that a call is about, also in a call between options.

Fit the shape to the call. A call about one item is one bullet: the call, your pick, what it changes for users, the evidence for your pick, and its risk, with the item named once. When items share a call, write the call and your pick once. Then give each item its own bullet, the riskiest first: its link and name, what it changes for users, the evidence for your pick, and its risk. Name the pick of an item only where it differs from the pick of the call. Give the risk of each item even when it is low, such as "Low risk: only the colors change." Say what a wait costs only when it is more than a delay, such as a deadline or lost data.

For a call between options, give every option that the work weighed. For each, give what it gets me, what it costs, and the current state when there is one. Those costs are the risk of the call, so add no separate risk line. When the screenshots above show the options, write the gain and cost of each option under its screenshot.

## Pictures

A picture is a screenshot, a video, a Mermaid diagram, a chart or diagram from a visual tool such as `show_widget` or an Artifact page, or a generated image. A Markdown table is not a picture, even with before and after columns.

When something is easier to understand as a picture than as sentences, draw it: how a design or system works, a PR stack or a chain of dependencies with the state of each PR, a before and after of a fix, or options side by side. Never draw a status list, a list of action items, or boxes with nothing that connects them. Never give a fact twice, in text or across pictures.

Keep each picture small enough to read at a glance: at most six boxes, with at most eight words in each. Write labels as plain words that a person would say, not tags like "Tests: pass". A fact that needs a sentence goes in the text, or nowhere.

Put screenshots and videos in the reply when the change is visible, not only as links. If a visible change has none, mark its summary line "No screenshot yet", and say there what changed on screen. Draw diagrams and charts from facts that you have: a Mermaid diagram for how things connect, and a chart for numbers. Never make up a number, and never draw or generate a picture of a screen that you did not capture. Link only to files and pages that exist.
