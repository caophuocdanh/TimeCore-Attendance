---
name: plan-first
description: Turns complex software requests into a clear, risk-aware implementation plan with scope, steps, dependencies, and testable acceptance criteria. Use before multi-file changes, new features, migrations, or architectural work.
---

# Plan First

## Procedure
1. Restate the outcome in one sentence; identify explicit constraints and what must not change.
2. Inspect the project entry points, architecture, package/config files, relevant modules, and existing tests. Search first; do not read the whole repository by default.
3. Separate confirmed facts from assumptions. Resolve blocking ambiguity only; otherwise choose the safest conventional default and state it.
4. Break work into small ordered steps. Identify dependencies, likely files, risks, and rollback-sensitive operations.
5. Define acceptance criteria that can be verified. Include tests/build/manual checks appropriate to the change.
6. Present a concise plan. If the user asked to implement, continue after the plan unless an explicit approval or a safety-critical decision is required.
7. Update the plan only when new evidence materially changes scope or sequence.

## Plan format
- Goal
- Findings / assumptions
- Steps (numbered, usually 3–7)
- Risks / decisions
- Verification / definition of done

## Rules
- Do not create plans for trivial one-line edits.
- Avoid speculative architecture and premature abstraction.
- Prefer incremental implementation that keeps the project buildable.
- Do not promise timelines or background work.
