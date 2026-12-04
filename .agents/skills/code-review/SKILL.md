---
name: code-review
description: Reviews code changes for correctness, regressions, security, maintainability, performance, and test coverage. Use after implementation or when asked to audit a diff or pull request.
---

# Code Review

Review the diff, not personal style preferences. Prioritize findings by impact.

## Checklist
1. **Correctness:** Does behavior match requirements? Are edge cases and failure paths handled?
2. **Regression risk:** Are existing contracts, state transitions, data formats, and platform behavior preserved?
3. **Security/privacy:** Are inputs validated, permissions appropriate, secrets protected, and sensitive data minimized?
4. **Reliability:** Are errors observable and handled without hiding failures?
5. **Performance:** Is there unnecessary work, I/O, rendering, allocation, or network activity?
6. **Maintainability:** Is the change consistent with architecture and naming? Is abstraction justified?
7. **Accessibility/UI:** Are semantics, keyboard/focus, contrast, and responsive states correct where applicable?
8. **Tests:** Do tests cover the change and important regressions?

## Finding format
For each actionable issue provide:
- Severity: Critical / High / Medium / Low
- Exact file and line (when available)
- Concrete failure scenario
- Why it matters
- Minimal recommended fix

Do not manufacture findings. If no material issue is found, say so and mention review limits. Separate blockers from optional improvements. Do not rewrite the entire implementation unless asked.
