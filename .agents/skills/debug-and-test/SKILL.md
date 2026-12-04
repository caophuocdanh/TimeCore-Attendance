---
name: debug-and-test
description: Diagnoses defects systematically and verifies fixes with focused tests. Use for bugs, crashes, failing tests, unexpected behavior, flaky systems, or regression investigation.
---

# Debug and Test

## Investigation
1. Capture the exact symptom, reproduction steps, expected behavior, actual behavior, and environment.
2. Reproduce the issue before changing code whenever possible.
3. Inspect the relevant logs, stack trace, recent diff, execution path, and related tests.
4. Form the smallest plausible hypothesis and identify evidence that would confirm or falsify it.
5. Change one causal factor at a time. Avoid speculative edits and unrelated refactors.

## Verification
- Add a regression test that fails before the fix when practical.
- Test the reported case plus the most important boundary and failure cases.
- Run the narrowest test first, then relevant suites, build, lint, or type checks.
- For UI issues, inspect the actual rendered result at the affected viewport/state when possible.
- For performance issues, measure before and after using the same conditions.

## Report
- Root cause (evidence-based)
- Fix applied
- Tests/checks run and exact outcome
- Remaining uncertainty or follow-up

Never label a guess as a root cause. Never claim verification that was not performed.
