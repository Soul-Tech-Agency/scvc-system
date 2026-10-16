---
name: feature
description: Run a feature, a change, or a bug fix through the project's agents (product-owner, ux-ui-designer, backend-dev, backend-qa, frontend-dev, frontend-qa, security-qa) with complete task briefs. Use whenever work is handed to an agent in this repository, or when the user types /feature.
---

# Feature

The order of the agents, the module ownership, and the parallel-work limits are in the root `CLAUDE.md`. This skill is how to brief each agent so it does the work on the first pass and reads only what it needs.

## Before the first agent

1. Name the feature and its spec, `docs/product/features/<feature>.md`, or say it doesn't exist yet.
2. List the modules it touches and, for each, whether it has a backend part, a screen, or both.
3. Plan the shared changes (a new event in `shared_kernel`, a port, wiring in `app`, a menu entry) and run them first in one `Integration` task, so module work isn't blocked.
4. Keep a decision log in this conversation: every rule or choice the user made, word for word in substance. Each brief carries the decisions that concern it.

## The brief

Every task to an agent has these parts, in this order, and nothing else:

```
Task: <one sentence: what to deliver>
Owns: <module>            (or "Integration", or "no owner" for a full check)
Spec: docs/product/features/<feature>.md, criteria AC-x..AC-y   (or "none")
Docs to read: <the module's CLAUDE.md index, then only these topic files: docs/<topic>.md, ...>
Screens: frontend/docs/design/screens/<module>/<screen>.md     (frontend only)
User decisions:
- <decision>, one per line
Data in production: <"no migration", or "additive only", or the user's explicit approval of a drop or narrowing, quoted>
Previous step: <the report of the agent before, trimmed to what this agent needs: files changed, shared changes, defects>
Done when: <the acceptance criteria covered and the validation of the agent's area passing>
```

- Name the topic files the task needs, from the module index, so the agent doesn't read the whole module. When unsure, name the index only and let the agent pick.
- Never paste business rules into the brief: point to the topic file. Paste only the user's decisions that aren't in a doc yet.
- Don't read code to write the brief.

## Per agent

- `product-owner`: the request in the user's words, the modules, and the decisions so far. Its questions come back to the user before anything else runs.
- `ux-ui-designer`: the spec, the screens to design, and the design-system topic files that apply (from the index in `frontend/docs/design/design-system.md`).
- `backend-dev`: the spec, the criteria for this module, the topic files, the data-in-production line, and its `CARGO_TARGET_DIR` when other backend-devs run at once.
- `backend-qa` and `frontend-qa`: the same brief as the dev, plus the dev's report (files changed and validation).
- `frontend-dev`: the spec, the screen specs, the design-system topic files, and the endpoints it consumes.
- `security-qa`: the change (branch or modules) and the personal data it touches.

## Rounds

- Defects go back to the dev instance that built the change, with SendMessage: only the defects, each with its `file:line` and the expected behavior.
- The fix goes back to the QA instance that found the defects, with SendMessage: "Check only these defects and the code the fix touched, then rerun your validation."
- Start a new instance only when the old one is gone, and then give it the full brief again.

## After each agent

- Questions in the report: stop and ask the user; add the answers to the decision log and send them to `product-owner` to write into the docs.
- Shared changes needed: collect them for the next `Integration` task.
- QA approved: commit that module, staging only its folders.
