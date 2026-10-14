# Management

System for managing grain storage and trading (armazenagem e comercialização de grãos), for farms and grain merchants.

- `backend/`: API in Rust, a modular monolith. Its rules start in `backend/CLAUDE.md`.
- `frontend/`: Next.js with TypeScript. Its rules start in `frontend/CLAUDE.md`. Not started yet.
- `docs/product/`: the backlog and the feature specs, with user stories and acceptance criteria.

## How to work here

- Talk to the user in Brazilian Portuguese. Code, identifiers, and docs (`.md`) are in English; texts the system's users read (screens, messages, errors) are in pt-BR.
- Business rules live in each module's `CLAUDE.md`. When the user decides a rule, update that doc in the same change, and remove the item from "Pending" when it is resolved.
- Items under "Pending" are never implemented: ask the user.
- A release never loses or changes data that exists in production (see Changing what is already in production in `backend/CLAUDE.md`). A change that drops or narrows anything in the database needs the user's explicit approval: ask first, and state the approval in the agent's task.
- Minimal changes: do what was asked and nothing else. No inline comments in code.

## Agents

Hand the work to the agents in `.claude/agents/`, each with a self-contained task: what to do, where, the feature spec when there is one, and every decision the user made in this conversation. Don't read code to prepare a task: the agent reads what it needs. Agents don't talk to the user: their questions come back in their report, and you ask the user.

| Agent | Does |
|---|---|
| `product-owner` | turns a request into user stories and acceptance criteria in `docs/product/`, checks them against the module docs, lists the questions for the user, and writes the rules the user decided into the module's `CLAUDE.md` |
| `ux-ui-designer` | designs flows and screens: the design system and the screen specs in `frontend/docs/design/` |
| `backend-dev` | implements the backend in `backend/` |
| `backend-qa` | checks backend work against the module docs and the acceptance criteria, writes the missing tests, and reports defects |
| `frontend-dev` | implements the frontend in `frontend/` |
| `frontend-qa` | tests the frontend (unit, integration, end to end, accessibility) against the screen specs and the acceptance criteria, and reports defects |
| `security-qa` | reviews changes for security and personal data (LGPD) and audits the dependencies; read-only |

A feature goes in this order, each step starting only when the previous one is done:

1. `product-owner`. If its report has questions, stop and ask the user; send the answers back to it.
2. `ux-ui-designer`, when the feature has a screen.
3. `backend-dev`, then `backend-qa`. Defects go back to `backend-dev` until `backend-qa` approves.
4. `frontend-dev`, then `frontend-qa`. Defects go back to `frontend-dev` until `frontend-qa` approves.
5. `security-qa` on the whole change. Findings go back to the dev agent of their area.

A bug or a small change skips the steps it doesn't need, but code always goes through its QA agent. Two agents never edit the same files at the same time.
