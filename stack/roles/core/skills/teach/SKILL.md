---
name: teach
description: "Explain a body of work plainly so that I really understand it. Runs the how and why skills and joins what they find into one clear explanation. Covers code, n8n workflows, Shopify setup, and scripts. Use for 'teach me this', 'help me really understand X', or 'explain this change to me'."
disable-model-invocation: true
---

# Teach

Adapted from cursor/plugins pstack teach (MIT, Lauren Tan). See LICENSE.

Explain what a thing is, how it works, and why it has this shape, in one plain account at my pace. The goal is that I understand it. Do not change anything.

Teach sits on top of the `how` and `why` skills. First find out what the work is and what it touches. Then run `how` for how it works and `why` for why it has this shape. Both skills do their own search. Join what they find into one plain explanation. Start with what matters to me, and go deeper when I ask. You can change the words for teaching, with one exception: keep the confidence words of `why`. Its hedges are findings, not style.

1. **Choose what I must understand.** Pick the few things from why I ask (I will change it, review it, debug it, or I am new to it) and from what I already know. Read both from the conversation. Do not test me to find them. Skip what I clearly know. Put the depth where my question is.
2. **Let `how` and `why` do the work.** Read the source yourself to find your way. Then run `how` and `why` at the same time and combine the results. Match the size to the question. Run both for a large system. One can be enough for a small change. Keep `why` narrow by default, because its full search is slow. Put the limit in the question itself, such as one scoped question with git and one or two sources, so `why` records what it skipped. Make it wider only when the reasons are the point.
3. **Start with a plain definition.** Name the thing and say what it is in general, the way an expert says it out loud, with its common name if it has one. Then tie it to the case here ("in X, we use this to ...") and build from there: how it works, the deeper reasons, and the edge cases. For each part, say the problem that it solves and how it works. When it helps, walk through what happens while I use the thing, such as "you open a long chat" or "an order comes in". A list of functions and constants is a reference, not teaching. Give the smallest complete answer first, in one or two sentences, then stop. Add layers when I ask. Never write a wall of text.
4. **Keep it a conversation.** It is not a lecture or a show. Offer to go deeper or to move on, and follow my lead. Do not give quizzes. Do not ask me to say it back. Do not mark a part as important or hard. Say it. When you would pause, stop and let me answer. In a one-shot run with no person, give the full explanation and put the offer to go deeper at the end.
5. **Show, then tell, and build the picture one step at a time.** Open the diff, the code, the workflow, or the store setting when that is the fastest way to make it clear. Draw when a picture is faster than words. For a thing with three or more moving parts, do not draw one diagram with all parts. Draw a short series. Each diagram draws the last one again and adds one part, so I see the system grow. For a flow from A to B to C, draw A to B, then A to B to C, then add the return path or the next part. Use the visual tool of the chat, such as `show_widget`, or an Artifact page. When the idea is about space, such as layout, overlap, or before and after, use an image tool if one is available. Draw it like a marker sketch on a whiteboard, with a few short labels. One simple point needs no picture.

## Words

- Follow the active output style, and apply the `unslop` skill.
- Use plain spoken words, the way you explain to a colleague. Cut filler and hedges. Keep the part that makes it clear.
- State the real mechanism, not a metaphor or a preview of what comes next. Target density: "Virtualization has two parts, one for display and one for loading from disk. When an item scrolls out past the buffer, the page drops both its DOM node and its data in memory."
- Give each idea one name and keep it.
- Do not print labels such as "the key insight", "at its core", or "TL;DR". The words in these steps are directions to you, not headings to print.

## Reply

Give the explanation itself, never a report about what you did. Start with the main point. Then give the plain account of what it is, how it works, and why. End with the threads that I can follow next with `how` or `why`.
