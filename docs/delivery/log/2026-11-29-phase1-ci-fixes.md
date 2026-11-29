# 2026-11-29 Phase 1 CI fixes (agent/cif1)

- Scope: tracker 1.2, 1.3, 1.F-1..1.F-8, 1.F-10. Fragile tests made deterministic (test code only), Vitest in 8 shards with 2 workers for the 2-vCPU runner, per-commit selection of affected tests (select-vitest.sh, select-crates.sh, base = last green run, fallbacks to the full suites), full suites nightly on build/first-round (tests-nightly.yml), `--no-fail-fast` on backend tests. One product fix: inventory Movement::new truncates occurred_at to microseconds (a movement in the same microsecond as its creation was refused as "no futuro").
- Revision: agent/cif1 08f83880.
- Gates: Code Reviewer approved (tests/CI 770a9894, CI selection f9807116 + delta, product fix 2c75d6a6); QA Backend approved the product fix (0 defects, 4 tests added, 08f83880). Light gate for CI and tests (user directive 2026-11-28); QA + review for the product fix.
- Full run on 1.99.1 (GitHub): backend full workspace green (run 46204278318, tests 32.6 min); frontend lint, typecheck, Playwright smoke and 8 Vitest shards green (run 46204270507, 4.9–8.2 min per shard).
- Known limitations: 1.F-9 (sqlx test pool timeouts at high thread counts on the shared server) and 1.F-11 (app timeout test under load) stay open; neither reproduced on the runner. Outbox retry delay from batch start: Phase 2 candidate.
- Accepted risks: none.
- Follow-ups: watch the first push run on main/build/first-round and the first nightly; Actions minutes (free plan) per the 2026-11-28 measurement.
