# Delivery tracks and server resources

User policy of 2026-11-30 (America/Sao_Paulo), for the Maestro and every agent of this project. Where it differs from the agent order in the root `CLAUDE.md`, this policy wins.

Goal: deliver faster, keep the full safety where it matters, and stop overloading the server (12 cores shared by SCVC and All West; load peaks reached 20–42).

## 1. Tracks by risk

The Maestro classifies every request before it starts and writes the track in `docs/delivery/board.md`.

| Track | When | Flow |
|---|---|---|
| **Fast** | text, style, isolated bug, tests, refactor without behaviour change | 1 dev → 1 reviewer (code review and QA together) → push with the user's GO. No PO, Architect, Designer or Security. |
| **Normal** | a new feature that does NOT touch money, orders, authentication, isolation between companies, migrations or secrets | dev → 1 reviewer (code review and QA together) → integration → the user's GO. PO/Designer only when there is a new screen or business rule. |
| **Full** | anything that touches one of the items above | the full flow of the root `CLAUDE.md`, unchanged. |

- In doubt between Fast and Normal, use Normal. In doubt with Full, use Full.
- Whoever writes never approves, on every track.

## 2. Fix rounds

- Fast and Normal: the reviewer sends the findings straight to the dev and re-checks only the delta. The Maestro records only the final verdict.
- Full: the current flow (findings through the Maestro, same instances).

## 3. Slices

- No branch carries more than 1 day of work. If it is bigger, split it before starting.

## 4. User decisions

- Reversible decision: the Maestro decides, records it in `docs/delivery/decisions.md`, and tells the user in the summary.
- Questions to the user: batched in one message, each with the Maestro's recommendation. The user answers "ok" or corrects.
- Screen texts never hold the work (user, 2026-12-25): they follow the texts guide, get their review with the code, and go in without waiting for the user, who brings improvements while using the system. List the new texts in the PR.

## 5. Measurement

- `docs/delivery/board.md` records, per item, the start and end time of each step: request, spec, implementation, review, fixes, integration, suite, GO.
- Every Friday the Maestro sends the user the average time per step and the step that blocked the most.

## 6. Tests and builds

- Devs and reviewers run ONLY the tests affected by the change:
  - Rust: `cargo test -p <crate> <filter>`
  - Vitest: `vitest run <file>` or `--changed`
- Full suites and e2e: ONCE, by DevOps (or the integration task acting as DevOps), before the GO.
- Never rerun the same suite without a code change between the runs.
- Every heavy command goes through the global queue: `heavy <command>` (e.g. `heavy cargo test -p core`, `heavy pnpm vitest run`). If the queue is full, wait; never work around it. If `heavy` is not installed, report it to the Maestro and run with `nice -n 10` and the limits below.
- Fixed limits: `vitest --maxWorkers=2`, `playwright --workers=2`, `CARGO_BUILD_JOBS=4`.
- Full suites of the two projects never run at the same time: the Maestro agrees the slot with the All West Maestro.
- Test databases run in memory (user, 2026-12-15): every Postgres container started for tests (`sqlx::test`, local verification, e2e) uses `--tmpfs /var/lib/postgresql/data:rw,size=4g` and `-c fsync=off -c synchronous_commit=off -c full_page_writes=off`. The SSD is the server's bottleneck; test data is disposable. Never for a container holding data to keep.

## 7. Cleanup when a task ends

When the branch is pushed and integrated or dropped:

1. `docker compose down -v` (or `docker rm -f -v` for containers started with `docker run`): only the task's own containers and volumes.
2. Delete the worktree's `target/` (`cargo clean` or `rm -rf target/`).
3. Remove the worktree with `agent rm scvc-system <name>` (the branch stays in the repository).
4. Close the agent's session. An agent without a task does not stay open.

## 8. Stop orders

On "PARADA", "MANUTENÇÃO" or "PARE": stop, commit the work as WIP, push, and do NOT restart any process, test included, until the user explicitly says so.

## 9. Forbidden

- `docker system prune` and `docker volume prune` (they affect the other project).
- Touching worktrees, containers, volumes or caches of the other project.

## 10. Local verification while CI is off

User decisions of 2026-12-03: no GitHub Actions spending and no self-hosted runner for now; every workflow runs only by `workflow_dispatch` (PR #2). Until the user turns CI back on: everything enters `main` through a pull request, never a direct push; a PR that changes code, configuration or dependencies merges only after this local run, complete and including end-to-end, on the PR's exact revision, by the integration or QA agent (never by the author alone), with every command, revision and pass/fail count written in the PR body. A docs-only PR (specs, ADRs, module docs, delivery records) needs no local run. Use the limits of §6 (`heavy`, `CARGO_BUILD_JOBS=4`, `--maxWorkers=2`, `--workers=2`), your own `CARGO_TARGET_DIR`, and your own Postgres container with a free port.

Backend (`backend/`), what `backend.yml` runs:
1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo build --workspace`
4. `cargo test --workspace` (Postgres up, as `.github/scripts/start-postgres.sh` does)
5. OpenAPI up to date: regenerate `backend/openapi.json` and `frontend/src/lib/api/schema.ts` and confirm no diff.
6. Migration gate when migrations change: `bash .github/scripts/migration-gate.sh <production revision>` (see `backend.yml`, job `migration-gate`).

Frontend (`frontend/`), what `frontend.yml` runs:
1. `pnpm install --frozen-lockfile`
2. `pnpm lint`
3. `pnpm typecheck`
4. `pnpm test --maxWorkers=2` (not `pnpm test -- --maxWorkers=2`: pnpm passes the literal `--` on and Vitest ignores the worker limit)
5. `NEXT_PUBLIC_API_URL=http://localhost:8080 pnpm build` (the build needs it, as in CI)
6. End-to-end (user, 2026-12-15; it builds into `.next`: one run at a time on the server; check `pgrep -f playwright` first). Build first (`NEXT_PUBLIC_API_URL=http://localhost:8080 pnpm build`), start it (`pnpm start --port <E2E_PORT>`) so Playwright reuses that server, then run with `E2E_PORT=<E2E_PORT>`, and stop the server at the end: a cold build on this server takes longer than Playwright's 240 s webServer timeout.
   - **Per PR:** `pnpm e2e --workers=2 --project=desktop`, plus every spec the PR adds or changes and every spec of the routes the PR touches, in all projects (`pnpm e2e --workers=2 <spec files>`). The PR body lists which specs ran in all projects and why.
   - **Before a production deploy:** the full matrix once on the exact `main` revision to deploy, by the integration or QA agent, recorded in the delivery log. A failure blocks the deploy, not the merges already done; the fix goes in through a PR as usual. How it runs (user, 2026-12-16):
     - **At night, with the server dedicated to it:** no other agent of this project builds or tests while it runs, and it uses 8 to 12 workers (`pnpm e2e --workers=8`, raised to 10 or 12 while the load stays under 18 and no test times out from load; user, 2026-12-16), not 2. Expected time: about 1.5–3 h.
     - **Projects:** desktop, tablet and mobile run every spec; **desktop-dark runs only the visual and accessibility specs** (colors, contrast, axe), selected by the `@visual` tag. The per-PR rule above is unchanged.
     - Each failure is rerun alone (`--workers=1 --retries=0`) before it counts as real.

License gate, what `license-gate.yml` runs:
1. `node --test .github/scripts/license-gate.test.mjs`
2. In `backend/` and `desktop/scale-app/`: `cargo deny --config ../backend/deny.toml check licenses` (path to `backend/deny.toml` from that folder), then `cargo metadata --format-version 1 --locked > /tmp/<label>-metadata.json` and `node .github/scripts/license-gate.mjs cargo /tmp/<label>-metadata.json backend/deny.toml <label>` from the repository root.
3. In `frontend/` and `desktop/scale-app/app/ui/`: `pnpm install --frozen-lockfile --ignore-scripts`, then `node <root>/.github/scripts/license-gate.mjs pnpm node_modules <root>/backend/deny.toml <label>`.

On this server, the `desktop/scale-app/` cargo steps of the license gate need `RUSTUP_TOOLCHAIN=1.99.1`.

Run only the parts the change touches during development (§6); the full list runs once, before the merge, and its results (command, revision, pass/fail counts) go in the PR body and in the delivery log entry.

The scale app's Windows jobs (`windows-build`, `windows-install-smoke`, `release` in `scale-app.yml`) have no local equivalent: when a change touches `desktop/scale-app`, tell the user that its Windows build and install were not checked.

## 11. Model per task

User request of 2026-12-26: use each model only where it is needed. An agent's `model:` is the default; the task may name another.

| Model | Tasks |
|---|---|
| Opus | writing code of money, permissions, company isolation, migrations, concurrency, or uploads; its security review; architecture decisions |
| Sonnet | screens without those subjects, tests, integration of approved branches, documents, release logs, product and design specs, QA and database reviews |
| Haiku | lookups, lists, and waiting for a run |
| Fable | nothing by default; only a problem that Opus tried and did not solve, with the reason in the task |

- A new subject gets a new agent with a self-contained task. The same agent goes on only for the defects of its own change, because every call pays again for all the context it carries.
- One review per slice. A second reviewer only where money, permissions, or a migration is involved.
- An agent doesn't poll a run: it ends its turn and is called when the run finishes.
