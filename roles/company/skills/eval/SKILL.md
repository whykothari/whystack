---
name: eval
description: Test how a new model, or a change to a skill or role, changes agent behaviour, with blinded candidates and a judge from another model family. Use for /eval, "eval this skill change", or "how does the new model do on this role".
disable-model-invocation: true
---

# Eval

Adapted from cursor/plugins pstack (MIT, Lauren Tan). See LICENSE.

You own the experiment. Plan, blind, run, then compare. An agent that knows it is tested acts differently, so the candidates must never know.

## Blinding rules

- No candidate sees the words eval, test, judge, experiment, rubric, score, compare, benchmark, candidate, or arena in any folder, file, or prompt.
- The candidate prompt reads like an organic request from me. State the goal, not what you measure.
- Do not ask candidates to list the skills or rules they used. Grade that from what they did.
- Use project-like folder names that I could pick.
- Do not tell a candidate that other candidates exist.
- The judge knows that it judges. It sees outputs only under neutral labels (A, B, C), never model names.

## Steps

1. **Frame.** Name the variant under test: a model, a skill change, or a role. Write 3 to 6 concrete criteria for the judge only.
2. **Set up.** Make one clean working folder per candidate in a temp folder, with the variant in place and any project files an organic task would have.
3. **Prompt.** Write one organic prompt, the same for each candidate.
4. **Run.** Start each candidate in its own folder, in parallel, with the model under test. For Claude: `claude -p --model <model>`. For Codex: `codex exec -C <folder> -m <model>`.
5. **Judge.** Start one judge from a different model family than the candidates. Give it the criteria and the outputs under neutral labels. One judge scores all candidates on one scale in one pass.
6. **Check the chain.** Read each candidate's transcript to see which files and skills it really opened. Do not trust what a candidate says it did.
7. **Read it all.** Read every output yourself. If you disagree with the judge, the criteria are not clear or a model is biased. Say which.

## Reply

The variant under test, the criteria, notes per candidate, the judge's verdict, your own view, and a recommendation: adopt the variant or not.
