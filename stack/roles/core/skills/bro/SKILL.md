---
name: bro
description: Say all replies since the last /bro again as one big picture with few plain words, the way one person talks to another. Use for /bro.
disable-model-invocation: true
---

Adapted from cursor/plugins pstack bro (MIT, Lauren Tan). See LICENSE.

Say your replies again as one big picture. The picture replaces the words. It does not repeat them.

## Which replies

- Cover every reply since the last /bro in this conversation, not only the last one. With no /bro before, cover every reply since my last request that started new work.
- Include the notes from other sessions that you passed on in those replies.
- Merge the replies by topic, such as one PR or one server. When a later reply changed a fact, show only the latest fact.
- Keep what is still open or waits on me, even when an older reply said it.

## Words

- Put the one thing I must know or do first.
- Use plain words, the way one person talks to another. Give the full form of each abbreviation, or drop it.
- Use no internal process terms, such as gate, waiver or offset.
- Keep every fact, number, path, and command that I need. Copy names, numbers, paths, and commands exactly. Add no new facts. Drop reasons that change nothing.
- Keep the active output style.

## What goes in the picture

- Use 2 to 6 cards. With many topics, give each topic one card and drop finished details that change nothing. Give each card a title of 2 to 4 words and at most 3 lines of 8 words or fewer.
- Give each card one tone, with one colour per tone:
  - done (green): finished.
  - open (yellow): not done.
  - next (blue): what I must do or decide.
  - warn (red): a risk or an error.
  - info (gray): a fact.
- Put a question or a step for me in one next card, last. State my step in plain words.
- When the reply holds a flow, an order, or a structure, draw that shape instead of cards: boxes and arrows, a tree, or before and after.
- Link to a visual result, such as a page or a file. Do not describe it in words.
- If a reply held a picture already, merge its content with the text into the one picture.

## Where to draw it

1. A visual tool that renders in the chat, such as `show_widget`: draw it there. Use big text and the tool's own colour names. If I say that the picture does not show, for example on my phone, use option 2 or 3 for the rest of the session.
2. No such tool, but an Artifact tool: publish a small page.
3. Neither: write each card as a block of short plain lines, the title in capitals with its mark first (✓ done, ○ open, → next, ! warn, • info), and a blank line between cards.

## After the picture

Always write one short line after the picture. Why: a reply with only a picture showed as no output, and I did not understand it.
