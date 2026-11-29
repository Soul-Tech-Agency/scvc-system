# Rust test suite: proposal (Step 2)

Status: **proposal, nothing applied.** Implementation waits for the user's "pode aplicar". Numbers come from [`test-suite-baseline.md`](test-suite-baseline.md) (same folder, `docs/delivery/specs/`). Rules kept throughout: no test is deleted, skipped, `#[ignore]`d or weakened; integration tests stay; production and staging database settings are never touched (everything below applies only to throwaway test Postgres instances: CI's and the agents' local ones); repo conventions win (English docs, `shared_kernel`, one schema per module).

## Summary, ranked by gain

| # | Change | Where it pays | Estimated gain | Risk |
|---|---|---|---|---|
| 1 | **Local test Postgres with CI's settings + tmpfs (B)**, one documented command for every agent | local runs | database setup 5 to 9x faster; DB-heavy crates about 3.5x faster end to end (finance measured: 3.4x per test) | none for coverage (only throwaway test data loses durability) |
| 2 | **No migrations per test: clone a migrated template (D, report only)** | CI and local | setup 0.1 to 0.2 s instead of 0.8 to 1.9 s (fast DB) or 4 to 17 s (default DB) per test; app and finance about 2x faster on CI; full CI test step from 28 to about 14 min | medium: touches the test harness of 2 788 tests (mechanical), template must follow migration changes |
| 3 | **cargo-nextest (C)**, per-process tests, profiles for local and CI | CI and local | no idle tail between binaries; lifts sqlx's 20-connection cap per binary; about 10 to 20 % on the workspace; more with more threads where CPU allows | low |
| 4 | **Tiered policy (A)** and fixes to "affected tests" detection | agents' time, CI minutes | agents stop running whole crates on each edit; CI per-push selection saves about 30 % of minutes (app is selected on every crate change) | low after the detection fixes |
| 5 | **Redundancy audit (E, report only)** | small | one exact duplicate found; a few layered pairs; no large redundant block | n/a, nothing deleted |

Why local runs take 5+ hours and CI 28 minutes is in the baseline, section 5: the agents' Postgres runs with `fsync` on, on the shared slow SSD, while each test applies 28 to 105 migrations. Item 1 fixes the disk part, item 2 the migration part.

---

## A. Tiered policy

The user's corrected policy, evaluated:

| When | What runs | Who |
|---|---|---|
| While working (each edit) | the crate's pure tests plus the integration tests of the area being changed | the agent, locally |
| Before commit / hand-back | the full suite of every touched crate, plus `app` when a route, a port adapter or an event changed | the agent, locally |
| Every push (CI) | affected tests only (`select-crates.sh`, fixed as in A.1) | CI |
| Before merging to `main` and before any deploy | the full workspace, once, as a fixed rule | CI (`workflow_dispatch` on the commit) |
| Nightly | the full workspace | CI (`tests-nightly.yml`) |

### A.1 How "affected tests" is determined today, and its gaps

`.github/scripts/select-crates.sh` on `origin/agent/cif1` compares the pushed commit with the head SHA of the last green `backend.yml` run on the branch and picks:

- **full** (`--workspace`) when there is no usable base (first run, force push, `workflow_dispatch`, `workflow_call`), when the backend workflow or its scripts changed, or when any changed file under `backend/` is outside `backend/crates/<crate>/` and `backend/mcp/`: this covers `Cargo.toml`, `Cargo.lock`, `crates/shared_kernel/**`, `app/**` (which includes **`app/migrations`, the outbox migrations every crate's tests apply** through `sqlx::migrate!("../../app/migrations")`), `.cargo/`, `rust-toolchain.toml`, `assistant-operations.txt`, `.env.example`;
- **crates** when only crate folders changed: the changed crates plus every workspace crate that depends on them (from `cargo metadata`, dev-dependencies included). Today every module depends only on `shared_kernel`, and `app` depends on every module, so a change in one module tests **that module + `app`**. `openapi.json` counts as `app`;
- **none** when only `backend/docs/**`, `backend/*.md`, `Dockerfile`, `.dockerignore` or `deny.toml` changed (or nothing under `backend/`).

Migrations: a module's own migrations are applied by that module's tests and by every `app` router test, so "module + app" covers them; `app/migrations` triggers full. The migration gate runs on every push regardless. This part is correct.

It is more than "which crate changed" (it follows the dependency graph), but **it only follows Cargo dependencies**, and some tests read files across crates without a Cargo dependency. Found by grepping `include_str!`, `CARGO_MANIFEST_DIR`, `read_to_string` and `read_dir` with paths that leave the crate:

| Gap | Test that would be missed | Today's selection |
|---|---|---|
| G1 | `mcp/src/http.rs:151` `include_str!("../../crates/auth/src/enterprise/value_objects/assistant_scope.rs")`; `mcp` has no dependency on `auth` | a change to `auth` selects `auth` + `app`, **not `mcp`** |
| G2 | `crates/shared_kernel/src/nfe/signature_tests.rs:1911` reads `../fiscal/certs/icp-brasil` | a change to `fiscal/certs` selects `fiscal` + `app`, **not `shared_kernel`** |
| G3 | `app/src/env_contract_tests.rs` (lines 47, 123, 136, 282) reads `../../deploy/docker-compose.yml` | a change only in `deploy/` is outside `backend/`: selection **none** |
| G4 | `app/src/router/tests/qa_partner_incomplete.rs:293` reads `crates/party/migrations`; `app/src/router.rs:10950` reads finance migration files | covered (any module change selects `app`), listed for completeness |

The nightly full run closes these within 24 hours, but a push can go green while one of these tests is broken.

**Proposed fix** (CI change, needs the user's `.github/**` approval):

1. A committed table of extra edges, `.github/test-deps.txt`, one line per file-level dependency the Cargo graph does not show: `backend/crates/auth/src/ -> mcp`, `backend/crates/fiscal/certs/ -> shared_kernel`, `deploy/docker-compose.yml -> app`. `select-crates.sh` adds the target crate when a changed path starts with the left side.
2. A guard test (in `app`, or a step in the `select` job) that greps the workspace for `include_str!`/`include_bytes!`/`CARGO_MANIFEST_DIR` paths leaving their crate and fails when one is not in the table, so new cross-crate reads cannot silently escape the selection.
3. Keep the rule "anything in `shared_kernel`, `app`, `app/migrations`, the workspace manifests, the lockfile or the toolchain = full suite", which is exactly the user's requirement for code used by more than one crate (today only `shared_kernel` and `app` are shared code).

### A.2 Monthly Actions minutes per option

Inputs: full backend run ≈ **49 billed min** (baseline §1: tests job 40 incl. a 9-min build, clippy 6, fmt, gate and dedupe 1 each); a module-only push ≈ **35** (build is nearly the same because `app` links every crate; `app` tests 12.7 min + the module ≈ 1 to 6 min; plus the 9 min of fmt, clippy, gate, dedupe); a backend push with no test-relevant change ≈ **9**. Push mix assumed 40 % module-only, 40 % full (integration pushes usually touch `app`, `openapi.json` or `shared_kernel`), 20 % none: average **≈ 35 min per push**. Pushes to `build/first-round`: 8 on the first CI day (2026-11-27), only one day of data, so two scenarios. 20 merges to `main` a month, about 22 nightly runs (nights with no new SHA are skipped). Frontend minutes (≈ 52 per full run) come on top and are not in this table. Free plan: **2 000 min/month**.

| Option (backend only) | 4 pushes/day | 8 pushes/day | With D applied (template DB), 8 pushes/day |
|---|---:|---:|---:|
| X. Full workspace on every push | 5 880 | 11 760 | ≈ 7 900 |
| Y. User's policy: affected per push + full before merge/deploy + nightly | 4 200 + 980 + 1 080 = **6 260** | 8 400 + 980 + 1 080 = **10 460** | ≈ 6 000 + 650 + 720 = **7 370** |
| Y without the pre-merge full when the last push run was already full (about half the merges) | 5 770 | 9 970 | ≈ 7 050 |

Readings:

- Every option exceeds the free 2 000 minutes at 4 or more pushes a day. Per-push selection saves much less than expected (about 10 to 30 %) because any module change also runs `app`, which is 45 % of the test time, and the 9-minute build is paid every time.
- What actually moves minutes: (1) fewer CI-triggering pushes (CI only runs on pushes to `build/first-round` and `main`; batching integration pushes multiplies everything), (2) a faster suite (D), (3) a cheaper `none`/`crates` path (skip the build when nothing compiles differently is already done for `none`).
- Prices are not quoted here; the user's billing page has the current per-minute rate for Linux 2-core runners.

Recommendation: **keep the user's policy (Y)**, which was decided for minutes and also gives faster feedback, add the detection fixes (A.1), and treat D as the main minute saver. Count real pushes for two weeks after cif1 merges before deciding on paid minutes.

### A.3 Wording to add (proposed text, not applied)

The current texts that conflict with the tiers are `backend/docs/testing.md` ("Validation"), `.claude/agents/backend-dev.md` ("Feedback", lines 66–72) and `.claude/agents/backend-qa.md` (validation, lines 48–52). `backend/CLAUDE.md` links `docs/testing.md` and needs no change beyond it. Note: in this codebase every `#[sqlx::test]` lives in the `lib` target next to the code, so `--lib` does **not** separate unit from database tests; the database tests live under `infra::` in the module crates (2 101 of 2 247; the other 146 are in `shared_kernel` (outbox, inbox), `fiscal`'s import usecase tests, the `tests/` migration binaries and some `lib.rs` files, so tier 1 also runs those few), and under `router`, `adapters`, `middleware`, `dispatcher` and `jobs` in `app`.

**`backend/docs/testing.md`, replace the "Validation" section with:**

```markdown
## Validation

Tests run in three tiers. Never skip a tier to save time; run the smallest tier that answers the question.

1. **While working** (after each change): the crate's pure tests and the integration tests of the area you are changing.
   - `cargo nextest run -p <crate> -E 'not test(/^infra::/)'` (domain and usecases with fakes, seconds).
   - `cargo nextest run -p <crate> -E 'test(/<area>/)'`, where `<area>` is the entity, usecase or route you touch (for example `withdrawal`).
   - Without nextest: `cargo test -p <crate> --lib -- --skip infra::` and `cargo test -p <crate> --lib <area>`.
2. **Before commit or hand-back** (once): the full suite of every crate you touched, plus `app` when a route, a port adapter, an event or a migration changed: `cargo nextest run -p <crate> [-p app]`.
3. **Full workspace**: CI runs it before every merge to `main`, before every deploy, and nightly. Locally, run `cargo nextest run --workspace` only in an `Integration` task, and only when the task asks for it.

Database tests need the local test Postgres from `backend/docs/test-database.md`, never a production or staging database.
```

**`.claude/agents/backend-dev.md`, "Feedback", replace the three bullets with:**

```markdown
- While working: `cargo check -p <crate>`, then the crate's pure tests and the area's integration tests (`backend/docs/testing.md`, tier 1). Never the whole crate or the workspace on each edit.
- At the end, once, from `backend/`:
  - with `Owns: <module>`: `cargo fmt -p <crate>`, `cargo clippy -p <crate> --all-targets -- -D warnings`, and `cargo nextest run -p <crate>` (plus `-p app` when a route, adapter, event or migration changed);
  - `Integration`: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run -p <every touched crate> -p app`, and `cargo run -p app -- export-openapi`. The full workspace runs in CI (`workflow_dispatch` on the branch) before the merge; report its run link.
- Database tests use the local test Postgres of `backend/docs/test-database.md` (tmpfs, `fsync=off`), on your own container and port.
```

**`.claude/agents/backend-qa.md`**, the same split: owned module = `cargo nextest run -p <crate>` (+ `-p app` when routes changed); no owner = touched crates + `app` locally, and the full workspace through a CI `workflow_dispatch` run whose link goes in the report.

These replace `cargo test --workspace` as a local step. That follows the Maestro decision of 2026-11-28 ("GitHub CI as full-run proof"), but it changes the agents' written rule, so it is listed as a user decision below.

---

## B. Faster test database (test Postgres only)

CI already starts Postgres with `fsync=off`, `synchronous_commit=off`, `full_page_writes=off`, `max_connections=300` (`.github/scripts/start-postgres.sh`); the agents' local containers have none of it and keep data on a volume on the shared SSD.

Proposal:

- **New topic file `backend/docs/test-database.md`** (linked from `backend/CLAUDE.md`'s topics table) with the one command every agent uses:

  ```bash
  docker run -d --name scvc-system-<agent>-postgres \
    -e POSTGRES_PASSWORD=test-only -p 127.0.0.1:<free port>:5432 \
    --tmpfs /var/lib/postgresql/data:rw,size=4g \
    postgres:16-bookworm \
    -c fsync=off -c synchronous_commit=off -c full_page_writes=off \
    -c max_connections=300 -c shared_buffers=256MB
  ```

  plus `DATABASE_URL=postgres://postgres:test-only@127.0.0.1:<port>/postgres`, and "remove the container at the end of the task". Same image as CI and production (16-bookworm) instead of today's ad hoc `16-alpine`. The doc says plainly: test instances only; never these settings on production or staging (`deploy/docker-compose.yml` is not touched).
- **CI**: add `--tmpfs /var/lib/postgresql/data` to `start-postgres.sh`. With `fsync` already off, the gain on the runner is small (estimated 0 to 10 %, the runner disk is not shared); the change aligns local and CI.
- `max_connections`: 300 is enough for nextest at up to 16 concurrent tests × (5 per test + 1 parent) plus cleanup. 500 (used by some agents today) only costs memory.
- tmpfs size: one migrated database of the full schema is 17 MB (measured); 4 GB holds about 200 leftover failed-test databases (sqlx keeps the database of a failed test). Memory comes from the host (47 GB; 11 such containers would be 44 GB only if all were full; in practice tens of MB each).

Estimated gain, from the baseline: database setup 4.6 to 9x faster (§5 table); the same 106 finance HTTP tests 3.7x faster (660 s → 179 s, like for like); `finance` end to end 3.4x per test (1 076 s for 2 042 tests at load 12 to 15, against 4 164 s for 2 312 tests on the default container). Applied to int84's local per-crate times, the 4.0 h of test bodies would drop to roughly **1 to 1.3 h** at similar load; with D on top, to roughly 30 to 40 min.

---

## C. Runner: cargo-nextest

- Add `backend/.config/nextest.toml`:

  ```toml
  [profile.default]
  test-threads = 4            # the agents' 4-core cgroup; one process per test
  slow-timeout = { period = "60s", terminate-after = 5 }
  fail-fast = false
  retries = 0                 # a retry would hide a flaky test; flakes are defects

  [profile.ci]
  test-threads = "num-cpus"   # 2 on GitHub's runner; try 3 once D lands (Postgres waits overlap)
  failure-output = "immediate-final"
  junit = { path = "junit.xml" }
  ```

- Why it helps here: nextest runs each test in its own process, so sqlx's static parent pool (20 connections per process) no longer caps a whole binary; the limit becomes Postgres' `max_connections` and CPU. It also schedules tests from all binaries in one pool, so threads do not idle during a binary's slow tail (`cargo test` runs binaries one after another: 21 of them). Cost: one process start per test (about 5 to 20 ms here; noise next to the database setup).
- Thread limit: locally 4 (cgroup `CPUQuota=400%`, `MemoryMax=6G`; a test process uses 30 to 40 MB, so memory is not the limit). Above 4, Postgres (outside the cgroup) and the loaded host become the bottleneck.
- Doc tests: there are **none** (every `Doc-tests` binary reports 0). nextest does not run doc tests, so CI keeps one cheap `cargo test --workspace --doc --locked` step (about 11 s) so a future doc test is not silently skipped.
- CI install: `taiki-e/install-action` pinned by SHA, or `cargo install --locked cargo-nextest` cached with `actions/cache` (43 min to build here under load; about 3 min on the runner). Pinned version 0.9.152 (the one measured).
- Partitioning (`cargo nextest archive` + `--partition hash:k/n` on several runners) shortens wall time but adds minutes (each runner pays setup); not proposed now.

Estimated gain on CI: 10 to 20 % of the 28-min test step from removing the serial tails; nightly and pre-merge runs benefit, per-push runs less.

---

## D. Avoid migrations per test (report only)

**Today**: every `#[sqlx::test]` creates an empty database and applies migrations: 28 for a module test (outbox + module), 105 for an `app` router test (about 315 tests). Measured cost per test database (baseline §5): fast DB 0.8 s (finance) and 1.9 s (app) at 4 in parallel; default DB 4.2 s and 17 s. Cloning a migrated template: 0.10 to 0.20 s (fast), 0.65 to 1.8 s (default). On the fast container, Postgres spent its CPU on the migrations' `CREATE INDEX` statements during the finance run (2.7 cores busy).

**Fit with `#[sqlx::test]`**: sqlx 0.9 always issues a plain `CREATE DATABASE "<name>"` (`sqlx-postgres-0.9.0/src/testing/mod.rs`, line 166); it has no template option or hook. So D needs our own harness:

- A helper in `shared_kernel` behind a test feature (it already has `nfe-testing`): `test_database(&[Migrator]) -> PgPool`. On first use per migration set it builds `tpl_<hash of the migrations' checksums>` under a Postgres advisory lock (one test process builds it, the others wait), marks it `IS_TEMPLATE`, and then each test runs `CREATE DATABASE <unique> TEMPLATE tpl_<hash>` and drops it at the end (like sqlx). A changed migration gives a new hash, hence a new template; old templates are dropped by the same lock holder.
- Tests change mechanically from `#[sqlx::test(migrations = false)] async fn x(pool: PgPool) { <crate>::migrate(&pool) ...` to `#[tokio::test] async fn x() { let pool = test_db::finance().await; ...`, or, less churn, a small attribute macro `#[db_test(finance)]` that expands to that. No assertion changes.
- **Keep `#[sqlx::test]` as is** for every migration test (those that `run_to` a version, apply a subset, insert old-shape rows or test down files: at least the 81 tests in `*migration*` files plus the tests calling `run_to` (19 calls) or reading `.down.sql`, in party, finance, fiscal, staff, tasks, payroll, weighing). They need the step-by-step path.
- Concurrent clones from one template work (measured at 4 in parallel), as long as no session is connected to the template, which the helper guarantees.

**Estimated gain**:

- CI (2 threads, `fsync=off`): finance's 599 DB tests spend about half their time in setup (local fast run: 6.8 s per DB test, of which about 3.3 s is the measured setup at the same concurrency), app router tests about two thirds (105 migrations). Estimate: `app` 761 → about 250 to 350 s, `finance` 346 → about 170 to 200 s, other DB-heavy crates −30 to −50 %. Full CI test step **28 → about 13 to 16 min**; full backend run ≈ 33 billed min instead of 49.
- Local (fast DB): app setup 1.9 s → 0.15 s per test; finance 0.8 → 0.15 s.

**Risks**:

- The template could drift from what a migrated database looks like if built differently: build it with the same `migrate()` functions the app uses, and keep the existing migration tests and the CI migration gate (they still apply migrations step by step).
- `CREATE DATABASE ... TEMPLATE` fails if any session is connected to the template: the helper never hands the template out.
- Leftover template databases on shared local Postgres: named by hash, cleaned by the lock holder.
- Diff size: about 2 700 test signatures change (mechanical, reviewable with a script); best done crate by crate, one PR each, with the test count per crate checked before and after (must be equal).

---

## E. Redundancy audit, finance and app (report only, nothing deleted)

Method: all 2 974 test functions of `finance` (1 987) and `app` (987) were listed with their kind (`#[sqlx::test]` or pure); names were compared by word overlap (stop words removed) between database tests and pure tests, and between database tests in different files; candidates were then read. Name overlap misses tests named differently; this is a starting list, not an exhaustive proof.

### Exact duplicate

| File:line | Test | Duplicate of | Note |
|---|---|---|---|
| `app/src/router/tests/qa_s5.rs:415` | `qa_a_small_xml_under_4096_bytes_is_accepted_by_the_real_router` | `app/src/router/tests/qa_s2_small_upload.rs:163`, same name | Same body line for line; only the comments differ. Removing one saves one 105-migration app test (≈ 1.5 s on CI). |

### Same behavior through two layers (database test + usecase test with fakes)

These are **layered, not redundant**: the usecase test checks the rule with fakes, the database or HTTP test checks the SQL or the wiring. Kept; listed so the user can decide whether the DB-side copy should assert only what the DB adds (SQL, locking, wiring).

| Database / HTTP test (file:line) | Usecase or entity test |
|---|---|
| `crates/finance/src/infra/database/tests.rs:458` `fixations_racing_on_one_contract_never_pass_its_quantity` | `application/usecases/fixation/register.rs:322` `fixations_never_pass_the_contract_quantity` (the DB test is the only one that covers the race: keep) |
| `crates/finance/src/infra/http/tests.rs:1318` `a_fixation_prices_the_delivered_sales_and_a_later_delivery_raises_its_receivable` | `application/usecases/fixation/register.rs:212` |
| `crates/finance/src/infra/http/tests.rs:974` `a_purchase_fixation_takes_the_lousa_of_its_moment_and_keeps_it` | `application/usecases/purchase/register.rs:344` |
| `crates/finance/src/infra/http/tests.rs:5022` `a_sale_contract_starts_with_the_product_standard_and_changes_its_own_copy` | `application/usecases/contract/register.rs:1007` |
| `crates/finance/src/infra/http/tests.rs:5588` `the_harvest_position_needs_a_harvest_of_the_company_and_the_report_permission` | `application/usecases/harvest_position.rs:883` |
| `crates/finance/src/infra/http/tests.rs:7388` `removing_the_contract_removes_its_files_and_deletes_their_objects` | `application/usecases/contract_attachment/usecase_tests.rs:660` |
| `crates/finance/src/infra/http/intercompany_tests.rs:946` `the_refusals_come_in_the_bound_order` | `application/usecases/intercompany/tests.rs:225` |
| `crates/finance/src/infra/http/qa_intercompany_tests.rs:1826` `qa_delta10_a_paying_company_without_a_name_is_a_500_internal_and_writes_nothing` | `application/usecases/intercompany/tests.rs:384` |
| `crates/finance/src/infra/database/expense_report_tests.rs:425` `another_companys_rows_never_count` | `application/usecases/expense_report/tests.rs:906` (company isolation in SQL: keep) |
| `crates/finance/src/infra/database/expense_report_tests.rs:277` `the_category_report_agrees_on_every_category_not_moved_ac_15` | `application/usecases/expense_report/tests.rs:319` |
| `crates/finance/src/infra/database/scheduled_salary_settled_tests.rs:230` `a_reversal_enqueues_nothing_and_a_settlement_after_it_enqueues_again` | `application/usecases/employee_payment/salary_settled.rs:407` |
| `crates/finance/src/infra/database/tests.rs:5519` `after_a_payment_a_new_broker_ends_the_brokerage_and_starts_another` | `application/usecases/contract/update.rs:2007` |
| `app/src/router.rs:7768` `the_assistant_never_switches_the_fiscal_environment_to_production` | `app/src/assistant_gate.rs:522` (unit: the rule's edge cases; router: HTTP status and the pt-BR message; keep both) |

### Same behavior in two database tests

| Test A | Test B | Note |
|---|---|---|
| `app/src/router.rs:2340` `a_user_who_is_not_a_member_of_the_header_company_gets_403` | `app/src/middleware/mod.rs:1620` `a_user_who_is_not_a_member_of_the_company_gets_403` | router variant runs 105 migrations, middleware variant only `auth`; check whether the router one adds anything beyond the header path |
| `app/src/router.rs:5465` `every_route_that_takes_only_the_caller_is_recorded_without_the_company` | `app/src/middleware/mod.rs:1827` `a_route_that_takes_only_the_caller_is_recorded_without_the_company` | "every route" vs one route: the router one is broader, the middleware one may be a subset |
| `crates/finance/src/infra/database/partner_contract_tests.rs:1537` `a_link_racing_a_reversal_never_leaves_a_reversed_load_on_a_contract` | `crates/finance/src/infra/http/tests.rs:3738` `a_link_racing_a_reversal_never_leaves_a_reversed_load_linked` | two race tests on the same lock, repository vs route |
| `crates/finance/src/infra/database/document_tests.rs:946` `a_reversed_settlement_refuses_a_new_receipt` | `app/src/router/tests/qa_documents_app.rs:231` `a_receipt_goes_to_a_settlement_and_a_reversed_one_refuses_a_new_receipt` | app version also covers the receipt flow |

### Pure rules tested against the database (could move to unit tests)

| Test | Note |
|---|---|
| `crates/finance/src/infra/database/tests.rs:4379` `the_year_of_a_suggested_number_is_the_registration_year_in_brasilia` | the Brasília-year rule already has `enterprise/entities/contract.rs:843` `the_registration_year_is_the_year_in_brasilia`; the DB test should keep only what the SQL numbering adds |

### What the audit did not find

- No block of HTTP tests that repeats the repository tests one for one: finance's `infra/http/tests.rs` (84 DB tests) and `infra/database/tests.rs` (98) mostly test different things (HTTP status, permission, pt-BR messages vs SQL, locking, isolation).
- `app` adapters' "hands only the company asked for" tests (`app/src/adapters/*_company_data.rs`) look alike by name but each tests a different adapter: not duplicates.
- The biggest cost in `app` is not redundancy but setup: about 315 router tests each apply 105 migrations. D addresses that.

---

## Open decisions for the user

1. **Approve item B now?** (docs only: `backend/docs/test-database.md` + one line in `backend/CLAUDE.md`'s topics, and `--tmpfs` in `start-postgres.sh`). Recommended: yes, it is the largest local win, has no effect on coverage, and the CI side is a one-line `.github/**` change that needs the user's approval.
2. **Agents' local full-workspace run**: replace `cargo test --workspace` in the agents' instructions with "touched crates + app locally, full workspace via a CI `workflow_dispatch`". Recommended: yes (local full runs take 5+ h and fail on load; matches the 2026-11-28 decision for int84).
3. **Adopt nextest (C)** in the agents' instructions and in CI, with a `cargo test --doc` step kept. Recommended: yes.
4. **Build D** (template database helper, about 2 700 mechanical test-signature changes, crate by crate). Recommended: yes, after B and C, starting with `app` and `finance` (65 % of CI time); it is the main CI-minute saver.
5. **Detection fixes (A.1)**: extra-edges table plus the guard. Recommended: yes, before cif1's selection is relied on for deploys.
6. **CI minutes**: every option exceeds the free 2 000 min/month at 4+ pushes a day. Options: batch pushes to `build/first-round`; buy minutes; accept the full suite only nightly + pre-merge (already the policy). Recommended: keep the policy, apply D, and measure two weeks of real pushes before buying minutes.
7. **The exact duplicate** in `app` (`qa_s5.rs:415` vs `qa_s2_small_upload.rs:163`): remove one? Recommended: yes, the user decides; this plan deletes nothing.
