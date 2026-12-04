---
name: token-efficiency
description: Reduces unnecessary context loading and output while preserving reasoning quality and verification. Use for large repositories, long sessions, context-heavy tasks, or when optimizing agent workflow and token usage.
---

# Token-Efficient Work

## Context loading
- Start with repository status, file tree at a useful depth, manifests, and targeted search results.
- Read only files connected to the requested behavior and their direct dependencies.
- Prefer symbol search, filenames, diffs, and narrow excerpts over full-file or full-repository dumps.
- Do not repeatedly inspect unchanged content. Reuse verified findings from the current session.
- Load detailed skills only when their trigger matches the task.

## Execution
- Batch related inspection commands when this improves efficiency without hiding failures.
- Prefer small, testable edits over broad rewrites.
- Avoid generating files, comments, abstractions, tests, or documentation that do not add value.
- Do not perform duplicate searches or tests unless new evidence justifies them.

## Communication
- Keep status updates short and tied to meaningful milestones.
- Lead with the result; use concise bullets for changes and verification.
- Do not repeat the user's request or narrate routine tool usage.
- Explain uncertainty precisely rather than adding long disclaimers.

## Preserve quality
- Never skip necessary security checks, important tests, or careful reasoning just to reduce tokens.
- Token savings must come from removing irrelevant context and repetition, not from omitting requirements or evidence.
