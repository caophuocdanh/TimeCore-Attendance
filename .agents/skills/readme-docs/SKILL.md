---
name: readme-docs
description: Creates or improves concise, accurate README files and developer documentation from the actual repository. Use for project setup guides, usage instructions, architecture summaries, deployment steps, or documentation cleanup.
---

# README and Documentation

## Source of truth
- Inspect the real project structure, manifests, scripts, environment examples, build files, and deployment configuration.
- Verify commands against package scripts or project tooling. Do not invent commands, versions, features, links, badges, or environment variables.
- Mark assumptions and platform-specific requirements clearly.

## README structure
Use only sections that help the intended reader:
1. Project name and one-sentence purpose
2. Key features
3. Screenshots or demo (only if real assets exist)
4. Requirements
5. Installation and setup
6. Configuration / environment variables
7. Run, build, test, and deploy commands
8. Project structure (short and selective)
9. Architecture or important implementation notes (only if useful)
10. Troubleshooting
11. License / contribution (only when known and relevant)

## Writing rules
- Optimize for a new user completing the first successful run.
- Put copy-pasteable commands in code blocks and explain required placeholders.
- Prefer concise tables for configuration and short lists for procedures.
- Remove duplicate, stale, vague, promotional, or irrelevant text.
- Do not expose secrets or real credentials. Use clearly fake placeholders.
- Do not add badges unless their source and status are real.
- Keep README focused; move deep technical details to dedicated docs only when necessary.

## Final audit
Check every command, path, filename, version, feature claim, link, and screenshot reference against the repository. Report anything that could not be verified.
