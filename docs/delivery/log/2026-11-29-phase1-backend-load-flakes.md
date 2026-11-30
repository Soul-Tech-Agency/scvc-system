# 2026-11-29 Phase 1 backend load-flake fixes (agent/cif3)

- Scope: tracker 1.F-9 (sqlx test PoolTimedOut) and 1.F-11 (app timeout test 200 instead of 503). Test code, test config and docs only: backend/.cargo/config.toml sets RUST_TEST_THREADS=4 (sqlx 0.9 test harness: one 20-connection parent pool per test binary, 5 per test, 30 s acquire timeout; 4 × 5 = 20); the weighing backlog test runs its 130 setup imports 4 at a time; 4 timeout tests run on tokio's paused clock; rule in backend/docs/testing.md (run cargo from backend/, no more than 4 test threads, at most 4 concurrent database tasks in a test).
- Revision: agent/cif3 7014662b (main 6ab3a259 merged).
- Gates: Code Reviewer APPROVED b45324c8 (3 minor: 2 doc fixes applied at 7014662b, 1 trade-off noted). Light gate (tests and CI config).
- Full run (local, GitHub Actions unavailable): backend workspace on rustc 1.99.1 with the config's 4 threads, 11 108 passed, 0 failed, 3 ignored, 2 634 s (load 10–18 before, 4–8 after); fmt and clippy clean. Reproduction before the fix: 48 threads failed 314/320 router tests with PoolTimedOut; the timeout race reproduced with a blocked worker and passed on the paused clock.
- Known limitations: on the 2-vCPU GitHub runner the default goes from 2 to 4 test threads; watch CI duration and flakiness when Actions is back.
- Accepted risks: none.
- Approval: user "pode aplicar o cif3" (2026-11-29).
