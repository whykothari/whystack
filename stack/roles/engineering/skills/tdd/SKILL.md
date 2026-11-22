---
name: tdd
description: "Fix a bug with a failing test first: write a small regression test, see it fail for the right reason, fix the bug, and see it pass. Use when I ask for TDD (test-driven development), a failing test, or a regression test, or when the bug has an obvious cheap local test. Skip it when the test path is unclear, expensive, or needs a large integration setup."
disable-model-invocation: true
---

# TDD bug fix

Adapted from cursor/plugins pstack tdd (MIT, Lauren Tan). See LICENSE.

When a bug has a clear, cheap test path, make the broken behavior run as a test before you change the code. The goal is one small regression test that fails before the fix and passes after it.

Do not force a test that is not practical. Skip a new test when it needs a large test setup, fragile mocks, slow end-to-end infrastructure, production-only state, vague steps to reproduce, or many unrelated fixture changes. Use the closest useful check instead.

## Steps

1. **Understand the bug.** Find the intended behavior, the current behavior, the code path, and the smallest way to see the bug.
2. **Choose the smallest check that can run.** Prefer the nearest unit, component, integration, or regression test that the code path already has. If no practical test path is obvious, do not build one from zero only to follow these steps.
3. **Write the failing test first.** Add the smallest test that would have caught the bug. The test checks the intended behavior. It does not copy the current code.
4. **Run the new test before the fix.** Make sure that it fails for the right reason. If it passes, or fails for a different reason, fix the test or the steps to reproduce before you change the code.
5. **Fix the bug.** Make the smallest code change that gives the intended behavior and keeps the nearby contracts.
6. **Run the test again.** Make sure that it passes now.

## If a failing test is not practical

Use the closest regression check that can run: a small script, a command that reproduces the bug, a browser check, a snapshot comparison, a check on a log line, or a small integration check.

No new test is better than a bad test. A bad test mostly tests mocks, copies the current code, depends on timing or unrelated global state, needs expensive infrastructure for a small fix, or gets deleted right after it proves the fix.

## Rules

- Do not change a test only to match wrong code.
- Do not make an existing assertion weaker, unless the expected behavior really changed and the reason is clear.
- Keep the regression test on the bug. Do not add large fixture changes or unrelated coverage.
- If the bug is flaky, make the test give the same result each time where you can. Write down which signal the test locks.
- If the bug shows a larger class of failures, land the small regression test first. Then think about tests for the related cases.

## Reply

Report the evidence, not only the result:

- Name the test or check that failed before the fix, and the failure it gave.
- Name the passing run after the fix, and any nearby checks that you ran.
- If you could not show a failure before the fix, say why, and name the closest regression check that you used instead.
