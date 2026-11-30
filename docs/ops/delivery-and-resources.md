# Delivery tracks and server resources

User policy of 2026-11-30 (America/Sao_Paulo), for the Maestro and every agent of this project. Where it differs from the agent order in the root `CLAUDE.md`, this policy wins.

Goal: deliver faster, keep the full safety where it matters, and stop overloading the server (12 cores shared by SCVC and All Win; load peaks reached 20–42).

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
- Screen texts: only the main screens go to the user; the PO approves the rest.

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
- Full suites of the two projects never run at the same time: the Maestro agrees the slot with the All Win Maestro.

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
