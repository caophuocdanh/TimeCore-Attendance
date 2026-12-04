---
name: implementation
description: Implements software features and changes using the repository's existing architecture, conventions, and dependencies. Use when writing or modifying application code, APIs, data models, or configuration.
---

# Implementation

## Before editing
- Trace the existing flow from entry point to relevant UI, service, state, and data layers.
- Read nearby code and tests to learn conventions; do not introduce a parallel architecture.
- Identify compatibility constraints, public interfaces, persistence formats, and migration needs.

## While editing
- Make the smallest complete change that satisfies the request.
- Keep responsibilities clear; avoid oversized files, needless abstractions, duplicated logic, and speculative features.
- Reuse existing libraries and utilities. Add a dependency only when the benefit is clear and alternatives are insufficient.
- Validate inputs at boundaries and handle expected failures explicitly.
- Preserve backward compatibility unless a breaking change is requested.
- Keep secrets, credentials, and environment-specific values out of source control.
- Add or update tests alongside behavior changes.

## Before finishing
- Inspect the final diff for unrelated edits, dead code, accidental formatting churn, and leaked secrets.
- Run targeted tests and the relevant build/lint/type checks available in the project.
- Fix regressions introduced by the change. Report pre-existing failures separately.
- State any checks that could not be run and why.
