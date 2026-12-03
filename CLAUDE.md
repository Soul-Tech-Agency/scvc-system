# Management

System for managing grain storage and trading (armazenagem e comercialização de grãos), for farms and grain merchants.

- `backend/`: API in Rust, a modular monolith. Its rules start in `backend/CLAUDE.md`.
- `frontend/`: Next.js with TypeScript. Its rules start in `frontend/CLAUDE.md`.
- `docs/product/`: the backlog and the feature specs, with user stories and acceptance criteria.

## How to work here

- Talk to the user in Brazilian Portuguese. Code, identifiers, and docs (`.md`) are in English; texts the system's users read (screens, messages, errors) are in pt-BR.
- Business rules live in each module's docs: its `CLAUDE.md` and the topic files it links in its `docs/` folder. When the user decides a rule, update the topic file in the same change, and remove the item from "Pending" when it is resolved.
- Items under "Pending" are never implemented: ask the user.
- A release never loses or changes data that exists in production (see `backend/docs/production-data.md`). A change that drops or narrows anything in the database needs the user's explicit approval: ask first, and state the approval in the agent's task.
- Minimal changes: do what was asked and nothing else. No inline comments in code.

## Docs layout

Claude Code loads a folder's whole `CLAUDE.md` whenever a file in that folder is read, so every `CLAUDE.md` is a short index (at most about 8 KB): what the area is, the rules every task in it needs, "Pending", and a table of its topic files saying when to read each one. The detailed rules live in those topic files (`backend/docs/`, `backend/crates/<module>/docs/`, `backend/app/docs/`, `frontend/docs/design/system/`), one subject each, read only when the task touches that subject. A new rule goes into its topic file; the index changes only when a topic file is added or renamed.

## Delivery tracks and server resources

User policy of 2026-11-30; full text in [docs/ops/delivery-and-resources.md](docs/ops/delivery-and-resources.md), read it before any task. It wins over the agent order below.

- Tracks: **Fast** (text, style, isolated bug, tests, no-behaviour refactor: 1 dev → 1 reviewer → GO), **Normal** (feature without money, orders, auth, company isolation, migrations or secrets: dev → 1 reviewer → integration → GO), **Full** (everything else: the flow below). In doubt, the safer track. Whoever writes never approves.
- Branches carry at most 1 day of work.
- Run only the affected tests (`cargo test -p <crate> <filter>`, `vitest run <file>`). Full suites and e2e run once, before the GO. Heavy commands go through `heavy <command>`; limits `--maxWorkers=2`, `--workers=2`, `CARGO_BUILD_JOBS=4`.
- When a task ends: remove its containers and volumes, delete `target/`, `agent rm` the worktree, close the session.
- On "PARADA", "MANUTENÇÃO" or "PARE": commit WIP, push, and restart nothing until the user says so.
- Never `docker system prune` or `docker volume prune`; never touch the other project's worktrees, containers, volumes or caches.
- **CI is manual only (user, 2026-12-03), until the user turns it back on.** Everything enters `main` through a PR, never a direct push. A PR with code, configuration or dependencies merges only after the full local verification (backend fmt, clippy, build, tests; frontend lint, typecheck, tests, build; end-to-end; license gate), run on the PR's revision by the integration or QA agent and recorded in the PR body. Docs-only PRs need no verification. Commands: [docs/ops/delivery-and-resources.md](docs/ops/delivery-and-resources.md) §10. Windows jobs of the scale app have no check: say so to the user when a change touches `desktop/scale-app`.

## Agents

Hand the work to the agents in `.claude/agents/`, each with a self-contained task built with the `feature` skill (`.claude/skills/feature/`): what to do, where, the feature spec when there is one, and every decision the user made in this conversation. Don't read code to prepare a task: the agent reads what it needs. Agents don't talk to the user: their questions come back in their report, and you ask the user.

| Agent | Does |
|---|---|
| `product-owner` | turns a request into user stories and acceptance criteria in `docs/product/`, checks them against the module docs, lists the questions for the user, and writes the rules the user decided into the module's docs |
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

Rounds of defects reuse the same instances: send the defects to the dev agent that built the change, and the fix back to the QA agent that found them, with SendMessage, so they keep their context instead of reading the docs again. The QA's new round checks only the reported defects and the code the fix touched, then reruns its validation. Start a new instance only when the old one is gone.
5. `security-qa` on the whole change. Findings go back to the dev agent of their area.

A bug or a small change skips the steps it doesn't need, but code always goes through its QA agent. Two agents never edit the same files at the same time.

### Parallel work

The order above is per module, not for the whole project. Different modules run at the same time: while `backend-qa` checks module A, a `backend-dev` builds module B, and a `frontend-dev` builds the screens of a module whose backend was approved. Several instances of the same agent can run at once, one per module.

- **One owner per module.** Each dev or QA instance gets one module, named in its task as `Owns: <module>`. It edits only that module's folder: `backend/crates/<module>/` or `frontend/src/features/<module>/` and the module's routes in `frontend/src/app/`. Never two instances on the same module.
- **Shared files.** Only one integration task at a time edits them, and only when no other instance of that area needs them:
  - backend: `crates/shared_kernel/`, `app/`, `Cargo.toml`, `Cargo.lock`, and `openapi.json`;
  - frontend: `src/lib/`, `src/components/`, `src/app/` outside the module's routes (layouts, shell, navigation), `src/lib/api/schema.ts`, `package.json`, and `pnpm-lock.yaml`.

  A module instance that needs one of them doesn't edit it: it lists the exact change under **Shared changes needed** in its report. You then send those changes to one integration task (`backend-dev` or `frontend-dev` with `Integration` in its task), which applies them, regenerates `openapi.json` and `schema.ts`, and runs the full validation of its area. Plan the shared changes first when a module clearly needs them (a new event in `shared_kernel`, a new menu entry), so the module work isn't blocked.
- **Validation per module.** Module instances validate only their package; the whole-area validation (workspace tests, `pnpm build`, OpenAPI up to date) runs in the integration task, after every module of the batch is approved by its QA. Then a `backend-qa` or `frontend-qa` with no owner runs the full checks once, including `pnpm e2e`, which can't run in parallel because it builds into the shared `.next` folder.
- **Limits.** At most 3 `backend-dev` and 3 `frontend-dev` at once, plus their QA. Each `backend-dev` building a module uses its own `CARGO_TARGET_DIR`, so builds don't wait for each other. Each instance costs a full context: when the usage limit is close, or the machine's load makes tests flaky, run fewer.
- Commit each module when its QA approves, staging only its folders, so one module's half-done work never goes into another's commit.
