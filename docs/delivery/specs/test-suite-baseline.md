# Rust test suite: baseline (Step 1)

Measured 2026-11-28/29 (America/Sao_Paulo) on branch `agent/tsuite` from `main` 96382aca. Toolchain `rustc 1.99.1 (58cf8f9c3 2026-10-13)` everywhere (CI and local). No code, config, CI or test was changed to produce these numbers.

Sources:

- **CI, complete run**: GitHub Actions run 46017848975 (`build/first-round` e40844bd, 2026-11-27, green, every crate ran). This is the per-crate CI baseline used below.
- **CI, partial run**: run 46156382522 (`agent/cif1` 770a9894, 2026-11-28, workflow_dispatch). It stopped at `inventory` (11 failures, no `--no-fail-fast` yet), so crates after it did not run. Kept as a second sample to show runner variance.
- **Local, full workspace**: the `agent/int84` run on 1.99.1 (2026-11-28, about 5 h including build and queue; same server, default per-agent Postgres). Not re-run.
- **Local, this task**: per-crate runs of `finance` and `app` with cargo-nextest, and direct `psql` micro-benchmarks, on two test Postgres containers (below). Load average is given next to each number.

## 1. Wall-clock and test counts

### CI (GitHub `ubuntu-24.04`, 2 vCPU, 7 GB, private repo)

Run 46017848975, job `Tests (cargo test, Postgres 16)`: **39.5 min** in total.

| Step | Time |
|---|---|
| Runner setup, checkout, free disk, Postgres, rustup, cache restore | 1.5 min |
| `cargo test --workspace --locked --no-run` (build) | 9 min 16 s |
| `cargo test --workspace --locked` (all test binaries, one after the other) | 28.4 min |
| Doc tests (15 crates, 0 doc tests in total) | about 11 s |

Other jobs of the same run, in parallel: `clippy` 5.3 min, `migration-gate` 0.5 min, `fmt` 0.4 min, `dedupe` 0.1 min. Billed (each job rounded up to the minute): about **49 min** per full backend run.

Per test binary, in execution order (`finished in`, the test bodies only):

| Binary | Tests | `#[sqlx::test]` | Plain (`#[test]` + `#[tokio::test]`) | CI 11-27 (s) | CI 11-28 (s) | Local int84 (s) | Local/CI per test |
|---|---:|---:|---:|---:|---:|---:|---:|
| app | 983 | 541 | 443 | **761.2** | 420.7 | 4554.9 (1059 tests) | 5.6x |
| audit | 268 | 88 | 180 | 27.5 | 14.7 | 70.3 | 2.6x |
| auth | 673 | 185 | 488 | 55.0 | 29.1 | 319.0 (682) | 5.7x |
| data_export | 236 | 44 | 193 | 15.1 | 8.6 | 44.0 | 2.9x |
| drying | 118 | 26 | 92 | 7.9 | 3.4 | 38.8 | 4.9x |
| farming | 141 | 34 | 107 | 9.3 | 4.9 | 56.7 | 6.1x |
| finance | 2042 | 599 | 1388 | **346.1** | 198.6 | 4164.3 (2312) | 10.6x |
| fiscal | 684 | 153 | 547 | 56.7 | 31.7 | 726.9 (688) | 12.7x |
| fiscal `invoice_import_migration_qa` | 16 | (in fiscal) | | 5.9 | 2.3 | 52.6 | 8.9x |
| inventory | 559 | 168 | 391 | 57.3 | (failed) | 860.3 | 15.0x |
| mcp | 360 | 0 | 360 | 19.0 | n/a | 51.3 (387) | 2.5x |
| notification | 284 | 20 | 264 | 5.2 | n/a | 77.3 | 14.9x |
| party | 1200 | 324 | 876 | **101.0** | n/a | 1755.4 | 17.4x |
| payroll | 300 | 115 | 178 | 46.5 | n/a | 512.3 | 11.0x |
| procurement | 357 | 64 | 293 | 18.9 | n/a | 140.0 | 7.4x |
| shared_kernel | 602 | 52 | 532 | 17.0 | n/a | 68.4 (610) | 4.0x |
| staff | 600 | 134 | 477 | 36.9 | n/a | 153.8 | 4.2x |
| staff `employee_people_qa` | 11 | (in staff) | | 2.6 | n/a | 16.3 | 6.2x |
| tasks | 453 | 101 | 357 | 48.8 | n/a | 247.2 | 5.1x |
| tasks `sector_caretakers_migration_qa` | 5 | (in tasks) | | 1.3 | n/a | 17.9 | 13.6x |
| weighing | 583 | 140 | 443 | 52.2 | n/a | 394.5 (598) | 7.4x |
| monitoring | (not on main) | | | | | 120.7 (209) | |
| **Total** | **10 475** | **2 788** | | **1 691 s = 28.2 min** | | **14 441 s = 4.0 h** | **8.5x** |

Notes:

- Test counts are from the CI log (main's code). `#[sqlx::test]` and plain counts are static (`grep` of `#[sqlx::test`, `#[test]`, `#[tokio::test` per crate on 96382aca); the int84 local run has more tests (in brackets) because it carries newer work; the last column compares time per test.
- `app` alone is **45 %** of CI test time and `finance` **20 %**; with `party` they are 71 %.
- The two CI runs of the same tests differ by 1.7 to 1.9x per crate (11-27 vs 11-28): GitHub runner speed varies from run to run. Treat any single CI number as ±50 %.
- Crates with few database tests (`mcp`, `audit`, `data_export`, `shared_kernel`) are 2.5 to 4x slower locally (CPU contention). Crates dominated by database tests (`party`, `inventory`, `notification`, `fiscal`, `payroll`, `finance`) are 10 to 17x slower. The gap follows the database, not the CPU: see section 5.

### Local: this task's per-crate runs (cargo-nextest, `-j 4`)

Built once with `cargo +1.99.1 test -p finance -p app --no-run --locked` (about 45 min including the queue; then each run selects one package with `-E 'package(...)'` so the build is reused: building `-p finance` alone recompiles dependencies because features unify differently).

| Run | Postgres | Tests | Wall | Load average (start → end) | Per test | Same crate, int84 default run, per test |
|---|---|---:|---:|---|---:|---:|
| `finance` | fast (tmpfs, `fsync=off` ...) | 2 042 (1 skipped: the `#[ignore]`d measurement) | **1 076 s** (17.9 min) | 11.9 → 13.8 | 0.53 s | 1.80 s (4 164 s / 2 312) → **3.4x** |
| `app` | fast | 983 | **2 099 s** (35.0 min) | 13.9 → 28.2 | 2.13 s | 4.30 s (4 555 s / 1 059) → **2.0x** |
| `finance`, subset `infra::http::tests` | fast | 106 | **179 s** | 25.3 → 26.9 | 1.69 s | |
| `finance`, subset `infra::http::tests` | default (fsync on, volume) | 106 | **660 s** | 26.9 → 17.5 | 6.23 s | same subset: fast is **3.7x** faster, at equal or higher load |

- `finance`: all 2 042 passed. The 599 tests that took 1 s or more are exactly its 599 `#[sqlx::test]` tests; they average 6.8 s each at 4 in parallel, against 0.83 s per database (3.3 s latency at 4 in parallel) measured for the finance migration set alone (§5): about half of a finance DB test is setup.
- `app`: 982 passed, 1 failed: `router::tests::qa_negative_manual_s2::qa_s2_the_deadline_answers_409_and_the_dropped_transaction_writes_nothing` (32.7 s; a lock-timeout/deadline test, load rose to 28 during the run). Not investigated here (out of scope); it passed in the CI runs. `app`'s gain is smaller than `finance`'s because two tests take 465 s and 367 s (below) and set the floor of the run's wall time.
- During the finance run the fast Postgres used about 2.7 cores, busy with the migrations' `CREATE INDEX` statements: with durability off, setup becomes CPU-bound.

## 2. cargo-nextest and the 30 slowest tests

cargo-nextest 0.9.152 installed with `cargo +1.99.1 install --locked cargo-nextest --root <worktree>/.tools` (no sudo; about 43 min to build under load; `.tools/` excluded in `.git/info/exclude`). It ran the `finance` and `app` binaries unchanged: no test needed a change to run under nextest (one process per test).

The 30 slowest of the 3 025 tests run (finance + app, fast Postgres, `-j 4`, load 12 to 28; times include waiting for CPU and Postgres on a loaded host, so the ranking matters more than the seconds). Measuring every crate with nextest was out of scope (no whole-workspace run locally); `app` and `finance` are 65 % of CI test time.

| # | Seconds | Test |
|---:|---:|---|
| 1 | 464.7 | app `router::tests::every_purge_and_closed_route_refuses_a_full_owner_token_with_or_without_a_confirmation` |
| 2 | 366.9 | app `router::tests::a_purge_or_closed_operation_is_never_registered_in_a_confirmation` |
| 3 | 210.9 | finance `infra::database::document_explain_tests::the_documents_filters_use_the_partial_indexes_under_a_generic_plan` |
| 4 | 93.1 | app `router::tests::qa_negstock::qa_a_partners_non_grain_ticket_beyond_a_valued_balance_posts_negative` |
| 5 | 85.1 | app `router::tests::qa_negstock::qa_a_purchase_needs_the_confirmation_only_when_it_would_leave_the_producer_below_zero` |
| 6 | 76.8 | app `router::tests::qa_negstock::qa_a_sale_cover_of_a_negative_producer_cannot_be_reversed_back_below_zero` |
| 7 | 74.8 | app `router::tests::qa_negstock::qa_grain_reversals_crossing_zero_restore_the_quantity_and_keep_value_zero` |
| 8 | 74.6 | app `router::tests::qa_payroll_pa1::qa_pa1_the_permission_matrix_of_the_45_operations_through_the_app` |
| 9 | 57.7 | app `router::tests::partner_incomplete::the_issue_preview_refuses_a_buyer_without_a_document_and_writes_nothing` |
| 10 | 55.6 | app `router::tests::partner_incomplete::the_issue_preview_refuses_a_carrier_without_a_document_and_writes_nothing` |
| 11 | 51.5 | finance `infra::http::qa_intercompany_tests::qa_ac28_neighbours_of_the_null_side_every_read_of_the_survivor_answers_without_a_500` |
| 12 | 48.1 | app `router::tests::partner_incomplete::a_partner_without_a_document_reads_in_invoice_labels_the_employee_gate_and_the_export` |
| 13 | 42.5 | app `router::tests::qa_negative_manual_s2::qa_s2_a_held_balance_or_product_lock_gives_409_after_the_lock_timeout` |
| 14 | 39.9 | app `router::tests::qa_partner_incomplete::the_issue_refuses_the_buyer_then_the_carrier_and_issues_once_both_are_filled` |
| 15 | 38.4 | app `router::tests::qa_manual_reversal::qa_mr_ac16_ac5_isolation_permission_and_a_member_who_does_not_see_balances` |
| 16 | 37.3 | app `router::tests::qa_negstock::qa_two_companies_never_see_each_others_negatives_and_the_rollout_keeps_each_ticket_in_its_company` |
| 17 | 37.2 | app `router::tests::qa_documents_app::the_same_file_makes_no_second_document_and_the_eleventh_is_refused` |
| 18 | 36.9 | app `router::tests::qa_74_s3_join::qa_s3_join_a_raise_reaches_the_unpaid_months_and_lists_the_paid_one` |
| 19 | 36.6 | finance `infra::http::intercompany_tests::a_title_is_loaded_as_one_snapshot_whatever_commits_while_it_is_read` |
| 20 | 36.5 | app `router::tests::qa_fix_invoice_detail::qa_a_receivable_made_from_the_note_is_told_as_receivable_and_a_removed_one_is_gone` |
| 21 | 35.6 | app `router::tests::qa_manual_reversal::qa_mr_ac19_a_field_application_after_the_reversal_costs_the_planting_and_the_harvest_once` |
| 22 | 35.3 | app `router::tests::qa_fix_invoice_detail::qa_another_companys_note_is_not_found_and_its_title_is_never_returned` |
| 23 | 35.2 | app `router::tests::qa_74_s3_join::qa_s3_join_answers_in_the_other_order_also_end_at_the_newer_amount` |
| 24 | 35.0 | app `router::tests::a_company_purge_goes_from_the_request_to_the_zip_and_every_module_forgets_the_company` |
| 25 | 34.8 | app `router::tests::qa_manual_reversal::qa_mr_ac2_ac3_ac4_a_loss_a_decrease_and_a_grain_exit_come_back_in_their_own_harvest` |
| 26 | 34.6 | app `router::tests::qa_negstock::qa_parallel_purchases_exits_and_tickets_on_one_producer_add_up` |
| 27 | 34.4 | app `router::tests::qa_78_s1a::ac9_ac1_ac21_ac22_offers_and_removal_across_the_real_app` |
| 28 | 34.1 | app `router::tests::qa_74_s3_join::qa_s3_join_a_late_older_change_is_healed_back_to_the_newer_amount` |
| 29 | 34.1 | app `router::tests::qa_78_s1a::ac32_ac29_only_an_owner_grants_shared_account_use_and_keys_never_have_it` |
| 30 | 33.8 | app `router::tests::qa_fix_invoice_detail::qa_another_companys_title_made_from_the_note_id_is_never_shown` |

Observations:

- #1 and #2 (`app/src/router.rs` lines 7078 and 7130) each loop over the 60+ purge/closed/internal assistant routes, one HTTP call after another, about 3.8 s per call. Together they are 832 s of test time, and #1 alone (465 s) is 22 % of the whole `app` run's wall time: with any number of threads `app` cannot finish faster than its slowest test. Worth profiling (where each call waits); not changed here.
- #3 seeds companies and runs `ANALYZE` to check query plans: its cost is the seeding, by design.
- Most of the rest are `app` router tests through the full harness (105 migrations each) with several companies or a lock timeout; 27 of the 30 are in `app`.

## 3. Test Postgres: configuration and parallelism

### Where each test database comes from

- `#[sqlx::test]` (sqlx 0.9) connects to `DATABASE_URL`, creates one new database per test (`CREATE DATABASE _sqlx_test_<n>`), hands the test a pool on it, and drops it after a passing test. Test pools share a parent pool of **20 connections per test binary, 5 per test** (`sqlx-postgres` `testing/mod.rs`, lines 101 and 176). More than about 4 concurrent tests per binary wait on that parent pool; 16 threads end in `PoolTimedOut`.
- **Module crates** (2 247 tests, `#[sqlx::test(migrations = false)]`): each test calls its crate's helper (`infra/database/mod.rs`, `migrate(pool)`), which runs `sqlx::migrate!("../../app/migrations")` (the outbox, 1 file, into `outbox._sqlx_migrations`) and then the crate's own `sqlx::migrate!()` (finance: 26 files; party: 19; weighing: 14; others 1 to 7). So a finance test applies 27 migrations, each in its own transaction, before its first line.
- **app** (541 tests, plain `#[sqlx::test]`): sqlx applies `app/migrations` (outbox), then the router harness (`app/src/router.rs` `start_with_gateways`, line 1163) calls `migrate` of all 15 modules in the order `main.rs` uses: **104 migrations per test** (about 200 tables). Adapter tests in `app/src/adapters/` migrate only the 1 to 3 modules they need.
- Doc tests: none (every `Doc-tests` binary reports 0 tests).

### Postgres settings

| | CI (`.github/scripts/start-postgres.sh`) | Agents' local test Postgres (what this server runs today) | Production (`deploy/docker-compose.yml`, for reference only, never to change) |
|---|---|---|---|
| Image | `postgres:16-bookworm` pinned by digest (16.16) | `postgres:16-alpine` (each agent starts its own) | `postgres:16-bookworm` |
| Data directory | container overlay filesystem on the runner's disk | a named Docker volume on `/dev/sda1` (slow SSD, ~25 MB/s) | volume |
| `fsync` | **off** | on (default) | on |
| `synchronous_commit` | **off** | on (default) | on |
| `full_page_writes` | **off** | on (default) | on |
| `max_connections` | 300 | 500 (`-c max_connections=500`) or the default 100 | 100 |
| `shared_buffers` | 128 MB (default) | 128 MB (default) | |
| CPU and memory | shares the runner's 2 vCPU with the tests | runs under the Docker daemon, outside the agent's 4-core cgroup | |

Checked with `docker inspect` on the running agents' containers (`scvc-system-cif1-postgres`, `-int84-`, `-c84aqa-`): none sets `fsync`, `synchronous_commit` or tmpfs. 11 such containers were running on this server during the measurements, all on the same disk. No repository doc tells agents how to start the test Postgres (`.claude/agents/backend-dev.md` only says "`docker` (the local Postgres)"), so each agent improvises.

### Threads

- `cargo test` runs the test binaries of a workspace **one after another**; inside a binary it runs `available_parallelism()` tests at once, which respects the cgroup quota.
- CI: **2 threads** (2 vCPU).
- Agents on this server: **4 threads** (each agent runs in a systemd scope with `CPUQuota=400%`, `MemoryMax=6G`; checked in `/sys/fs/cgroup/.../cpu.max` = `400000 100000`). 4 is also the most sqlx's 20-connection parent pool supports.
- A shell without the quota (as this task's) sees 12 CPUs and would run 12 threads, which starves the sqlx parent pool: pass `--test-threads 4` / `-j 4` there.

## 4. CI for Rust tests and the deploy gate

- **On `main` today** (`.github/workflows/backend.yml`): on every push to `build/first-round` and `main` (except `docs/**`-only pushes, and a `main` push of a SHA already green on `build/first-round`): `fmt`, `clippy` (offline), `test` = `cargo test --workspace --locked` (build, then run; stops at the first failing binary), `migration-gate`. Plus `workflow_call` and `workflow_dispatch`.
- **On `agent/cif1`, approved and not yet merged** (`docs/deploy/ci.md` there): per-push selection by `.github/scripts/select-crates.sh` (`full`, `crates` = changed crates and their dependents, or `none`), `--no-fail-fast`; a nightly `tests-nightly.yml` runs the whole workspace at 05:00 UTC on `build/first-round` (skipped when that SHA is already green). The full suite before a merge is a `workflow_dispatch` run (decisions.md, 2026-11-28, "order and proof of the full run").
- **Deploy**: manual on EasyPanel. `docs/deploy/easypanel.md` and `ci.md` ("Deploy and change rules") require the `Backend` and `Frontend` runs green for the exact SHA on `build/first-round`. It is a written rule, not an enforced gate: no branch protection and no required check exist yet (ci.md, "Settings the user owns"). With the per-push selection, "green" means the selected tests passed, not the whole workspace.
- **Actions minutes**: free plan, 2 000 min/month. Measured billed time: backend full ≈ 49 min (complete run 11-27); the cif1 run billed 28 min and was incomplete; frontend full ≈ 52 min. CI started on 2026-11-27, with 8 backend push runs on `build/first-round` that day.

## 5. Why 5+ hours here and about 28 minutes on CI

Test bodies took 4.0 h locally against 28 min on CI (8.5x). The build and the 2-slot cargo queue account for the rest of the "5+ h". Load alone does not explain it: the DB-free crates are only 2.5 to 4x slower; the DB-heavy ones are 10 to 17x slower.

### Direct measurement: what one test database costs

`psql` inside each container creates a database and applies the same migrations the tests apply, each migration in its own transaction as sqlx does (finance set: outbox + 27 = the per-test setup of a finance test; app set: outbox + 104 = the per-test setup of an app router test). "p" is how many run at once; times are seconds per database (throughput), 1 s timer resolution.

| Per test database | Default (fsync on, volume on SSD) | Fast (fsync, synchronous_commit, full_page_writes off; data on tmpfs) | Gain |
|---|---:|---:|---:|
| `CREATE` + `DROP` only, p=1 | 1.70 | 0.90 | 1.9x |
| `CREATE` + `DROP` only, p=4 | 0.35 | 0.10 | 3.5x |
| finance setup (27 migrations), p=1 | 14.6 | 3.2 | 4.6x |
| finance setup, p=4 | 4.17 | 0.83 | 5.0x |
| app setup (104 migrations), p=1 | 36.7 | 6.7 | 5.5x |
| app setup, p=4 | 17.0 | 1.88 | **9.0x** |
| clone of a migrated template (`CREATE DATABASE ... TEMPLATE`, `WAL_LOG`), p=1 / p=4 | 1.00 / 0.65 | 0.20 / 0.15 | |
| clone of a migrated template (`FILE_COPY`), p=1 / p=4 | 1.80 / 1.30 | 0.20 / 0.10 | |

Load average during these runs: 29.8 falling to 19.1 (default), 19.1 to 18.5 (fast), 12.7 to 12.9 (clones).

### Breakdown

1. **Disk I/O from per-test migrations (the largest cause).** Every test commits 28 to 105 migration transactions and creates and drops a database. With `fsync` on, each commit and each `CREATE DATABASE` waits for the slow SSD (~25 MB/s), shared by 11 agents' Postgres containers and all builds. I/O pressure was `some avg300 = 21.8 %` (`/proc/pressure/io`) and `wa` 3 to 9 % during the measurements. One app test spends about 17 s (4 in parallel) to 37 s (alone) on setup locally before its body runs. CI runs `fsync=off`, so CI never pays this.
2. **Migrations themselves (CPU), on both sides.** Even with fast settings, setup is 0.8 s (finance) and 1.9 s (app) per test at p=4. With 541 app router tests that is about 17 min of app setup at 4 threads locally on the fast container, and it is most of app's 761 s on CI (2 threads). Cloning a migrated template takes 0.1 to 0.2 s.
3. **CPU contention.** The server ran at load 12 to 30 on 12 vCPU. DB-free crates show this alone costs 2.5 to 4x.
4. **Parallelism.** 4 threads locally vs 2 on CI: locally more tests run at once, but they queue on the same disk, so it does not help. Raising threads above 4 is blocked by the sqlx parent pool (20 connections per binary).
5. **Serial binaries.** `cargo test` runs one binary at a time, so the 4 threads idle during a binary's tail (the slowest tests). nextest runs tests from all binaries in one pool.
6. **Build and queue.** The workspace test build takes 9 min on CI (warm cache) and much longer here, and waits for one of the 2 server-wide build slots (this task waited and built about 50 min for `finance` + `app` and 43 min for nextest).

Ranking by measured gain locally: (1) test Postgres with CI's settings plus tmpfs, 5 to 9x on database setup; (2) no migrations per test (template clone), another 4 to 10x on setup; (3) nextest across binaries; (4) CPU (load) is outside the project's control.

## Commands used

- CI: `gh run view 46017848975 --log`, `gh run view 46156382522 --log`, `gh run list --workflow backend.yml`.
- Counts: `grep -rE '^\s*#\[sqlx::test'` (and `#[test]`, `#[tokio::test`) per crate.
- Containers: `scvc-system-tsuite-postgres` (`postgres:16-alpine -c max_connections=500`, named volume: the agents' current config) and `scvc-system-tsuite-postgres-fast` (`--tmpfs /var/lib/postgresql/data:size=4g`, `-c fsync=off -c synchronous_commit=off -c full_page_writes=off -c max_connections=300`), both removed after the measurements.
