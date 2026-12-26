# CI (GitHub Actions)

> **CI parked (user, 2026-12-03).** GitHub refuses hosted jobs for billing and no self-hosted runner is used for now (draft PR #1 holds the investigation). Since PR #2 every workflow runs only by `workflow_dispatch`; the triggers below are the ones to restore when the user turns CI back on (PR #2's body lists them verbatim). Meanwhile every merge into `main` goes through a PR with the full local verification of `docs/ops/delivery-and-resources.md` §10. Before a GitHub Deploy, Backend, Frontend and Tests nightly must be started by hand on `build/first-round`.

Workflows in `.github/workflows/`. All run on GitHub-hosted `ubuntu-24.04` runners (public repository: 4 vCPU, 16 GB RAM), pin every action by commit SHA, and cache Cargo (`Swatinem/rust-cache`), pnpm (`actions/setup-node`), Playwright browsers, the Next.js build cache, the Vitest transform cache and sqlx-cli.

| Workflow | Triggers | Jobs |
|---|---|---|
| `backend.yml` | push to `build/first-round` and `main`, `workflow_call`, `workflow_dispatch` | `fmt`, `clippy`, `test-part` (4 parts), `test`, `migration-gate` |
| `frontend.yml` | push to `build/first-round` and `main`, `workflow_call`, `workflow_dispatch` | `lint-typecheck`, `vitest-select`, `vitest` (the tests related to the change; 8 shards on a fallback), `e2e-smoke` |
| `tests-nightly.yml` | **schedule, every day 05:00 UTC (02:00 Brasília)**, `workflow_call`, `workflow_dispatch` | `vitest` (full, 8 shards), `backend-test-part` (whole workspace, 4 parts), `backend-test` |
| `e2e-nightly.yml` | **schedule, every day 06:00 UTC (03:00 Brasília)**, `workflow_call`, `workflow_dispatch` | `playwright` (8 shards), `webkit`, `credit-cards` |
| `deploy.yml` | `workflow_dispatch` only, on `build/first-round`; environment `production` | `deploy`: the green checks below, then the EasyPanel deploy webhook |
| `scale-app.yml` | unchanged (desktop scale app) | |
| `license-gate.yml` | arrives with the cameras branch (push to `build/first-round` and `main`, `workflow_call`); not duplicated here | |

## Backend (`backend.yml`)

| Job | Runs | Notes |
|---|---|---|
| `fmt` | `cargo fmt --all --check` | |
| `clippy` | `cargo clippy --workspace --all-targets --locked -- -D warnings` with `SQLX_OFFLINE=true` and no `DATABASE_URL` | This is the "sqlx offline check" (below). |
| `test-part` | In 4 parts that start together (see "Backend test parts"). On push, `cargo test -p <crate>... --locked --no-fail-fast` for the crates the push changed and the crates that depend on them, or `--workspace` on a fallback (see "Per-commit test selection"), against Postgres 16.16 (`postgres:16-bookworm`, the production image, pinned by digest in `backend.yml`; `DATABASE_URL`, each `#[sqlx::test]` creates its own database) | Postgres runs with `fsync=off` (data lives only for the job). |
| `test` | Nothing of its own | Green only when the 4 parts are. |
| `migration-gate` | `.github/scripts/migration-gate.sh` | Below. |

Rust toolchain: `1.99.1`, what the production image's `rust:1.99-bookworm` (`backend/Dockerfile`) resolves to. The agents' server has 1.100, whose clippy and rustfmt can differ: until the user decides the toolchain (moving `backend/Dockerfile` and CI to 1.100 together is the user's decision), run `cargo +1.99.1 fmt --all` and `cargo +1.99.1 clippy --workspace --all-targets -- -D warnings` before pushing. Debug info is reduced to line tables in CI (`CARGO_PROFILE_*_DEBUG`) to keep the target folder within the runner's disk.

### Backend test parts

`backend.yml` (`test-part`) and `tests-nightly.yml` (`backend-test-part`) run the backend tests in 4 jobs, each with its own build and Postgres. The step "Choose this part's crates and test names" is written in both files: change them together.

| Part | Runs |
|---|---|
| `app-1` | the tests of `app` whose names contain one of `split_names` |
| `app-2` | the other tests of `app` (`--skip` with the same `split_names`) |
| `finance` | `finance` and `party` |
| `others` | every other crate, so a new crate is tested without a change here |

- Each test runs in exactly one part, and doc tests run with their crate.
- The step fails when the crate list is empty (in the nightly, when the part has no crate). On a partial selection, a part without a selected crate passes without running tests.
- The disk is cleaned only when less than 40 GB is free.
- Only `app-1` saves the Cargo cache.

### sqlx offline check

The backend has no compile-time query macros (`sqlx::query!` and family) and no `backend/.sqlx`: every query is a runtime string, checked by the tests against a real Postgres. So the offline check is:

- `clippy` compiles the whole workspace with `SQLX_OFFLINE=true` and no database. It fails if a query macro appears without `backend/.sqlx`, and a step before it names the offending lines.
- When `backend/.sqlx` exists, `migration-gate` also runs `cargo sqlx prepare --workspace --check` against the migrated database.
- The migrations themselves are checked on a fresh Postgres by the tests and by the migration gate.

### Migration gate

The gate answers one question: does this revision's migrations upgrade a database shaped like production without losing or changing data?

1. **Base revision**: the input `migration-base-ref`, else the repository variable `PRODUCTION_REF` (the revision running in production), else the previous push to the branch (with a warning), else `HEAD~1`.
2. **Static rules** for the migrations added since the base (`backend/docs/production-data.md`). These fail the job: a committed migration edited or deleted; a file in a migrations folder that is not `*.up.sql`, `*.down.sql` or `.gitkeep`; a new up without its down; a new migration whose version is not greater than the base's latest version of that crate; a new up that does not start with `SET LOCAL lock_timeout`, unless it is a `-- no-transaction` file with one `CONCURRENTLY` statement and no `SET`; and a folder of migrations under `backend/app/` or `backend/crates/*/` that `app/src/main.rs` `migrate()` does not run. Possibly destructive or narrowing statements (`DROP TABLE/COLUMN/SCHEMA/TYPE`, `RENAME TO/COLUMN`, `ALTER COLUMN ... TYPE`, `SET NOT NULL`, `UNIQUE` constraints and indexes, `DELETE`, `UPDATE`, `TRUNCATE`) are reported as warnings with their line numbers, one per file; they do not fail the job (the data check below does).
3. **Upgrade with a seed**: a fresh Postgres 16 gets the base revision's migrations with sqlx-cli 0.9.0 built with `sqlx-toml` (the same sqlx version and the same per-crate `sqlx.toml` as the app's `migrate!()`), crate by crate in the order `app/src/main.rs` `migrate()` runs them. Then the seed, then this revision's migrations (sqlx refuses an applied migration that changed or disappeared, as the app does at startup). Every seeded row must still exist (matched by primary key) with the same value in every column that still exists; dropped tables and columns and changed column types are reported too. Any finding fails the job unless its object is in `.github/migration-gate/allow.txt` (an exact object or a prefix ending at a dot). A **widened** column type (`varchar(n)` to a longer `varchar` or `text`, `smallint` to `integer`/`bigint`, `integer` to `bigint`, `numeric` with more integer digits and no fewer decimals, or unbounded) is only a warning, because `production-data.md` asks for approval only for narrowing; every other type change blocks.
4. **Down/up**: on another fresh database without seed, base then new migrations, schema dump, revert the new migrations with their down files (per crate, back to the base's last version), apply them again, schema dump: the two dumps must be identical.
5. **Seed coverage**: a third fresh database gets this revision's migrations and the seed. The job fails when `party.companies` is not seeded (on the base or on this revision), when a table seeded on the base schema is no longer seeded on this revision's (its data would stop being checked), or when fewer tables are seeded than the committed floor in `.github/migration-gate/seed-floor` (140 today; the seed fills 149 of 188 tables on the schema of 2026-11-27).

The job uploads `migration-gate-out/` (seed reports for both schemas, findings, schema dumps and diff).

The script was exercised locally against Postgres 16 with a psql stand-in for sqlx-cli (upgrade from `1dcb6a30^`, 14 new migrations: passed; a migration dropping a column and rewriting a value: failed with both findings; an edited and a deleted migration, a stray file, an old version, a missing down and a folder outside `migrate()`: each failed; the seed-coverage step passed with 149 of 188 tables). Its first run with the real sqlx-cli is the first CI run.

**The seed** (`.github/migration-gate/autoseed.sql`) is generated from the catalog of the base schema, so it follows the schema without upkeep. Each application table gets up to two rows: row 1 fills every column without a default (nullable ones too), row 2 only the `NOT NULL` ones (nullables stay `NULL`). All `company_id` columns hold one company. Values come from the column types, the literals in the table's `CHECK` constraints (filtered through the single-column checks), and common Brazilian formats (CPF, CNPJ, UF, CEP, NCM, CFOP, e-mail, phone). Foreign keys take a row of the parent table, so children are seeded after their parents; a nullable key to a table that can't be seeded stays `NULL`. Range-partitioned tables get an October 2026 partition named like the app's (`<table>_2026_10`). On the schema of 2026-11-27 it seeds 149 of 188 tables with 281 rows.

**Gaps** (known, not hidden):

- The seed is synthetic. It is not production data and not a production schema dump. Tables it cannot satisfy (cross-column checks such as `finance.contracts` pricing, `payroll.allocations` totals, storage keys built from other columns) and their children stay empty; the list is in `seed-report.tsv` in the artifact and the count in the job summary. A migration that only touches those tables is checked for schema and down/up, not for data.
- One or two rows per table: a migration whose problem shows only with volume (duplicates for a new unique index, slow backfills, lock time) is not caught.
- Production may have drifted from its migrations (manual changes, invalid indexes, runtime partitions). To close this, the user can provide a schema-only dump of production (`pg_dump --schema-only`, no data, no personal data) to compare against the base revision's migrated schema; nothing in CI reads production.
- Until `PRODUCTION_REF` is set, the base is the previous push, which may be newer than production: migrations pushed earlier but not yet deployed are then treated as already applied.

## Frontend (`frontend.yml`)

| Job | Runs |
|---|---|
| `lint-typecheck` | `pnpm lint`, `pnpm typecheck` (`next typegen && tsc --noEmit`) |
| `vitest-select` | `.github/scripts/select-vitest.sh`: chooses `full`, `changed` or `none` (see "Per-commit test selection") |
| `vitest` | `changed`: one job, `vitest related --run --passWithNoTests <changed module files> <tests that read from disk>`. `full`: `pnpm test --shard=<i>/8`, 8 jobs. `none`: skipped. 45 min job timeout |
| `e2e-smoke` | `pnpm build`, then Playwright with `playwright.qa.config.ts`, project `desktop`, only the `*-screens.spec.ts` specs (10 files, about 110 tests) |

Vitest in CI:

- **Sharded when full.** The full suite (about 675 files) is split by file into 8 jobs (`--shard=1/8` to `8/8`) that run in parallel: every night in `tests-nightly.yml`, and on a push that falls back to full. `fail-fast: false` lets each shard finish, so every failure shows. A run is green only when all 8 shards are green: no shard has `continue-on-error`, and a failed or cancelled shard fails the run.
- **Workers.** `vitest.config.mts` switches on `CI` (GitHub sets `CI=true`): `pool: "forks"`, `maxWorkers: 2` (one per vCPU of the 2 vCPU runner), `isolate: true`. Locally, without `CI`, Vitest keeps its defaults (one worker per CPU).
- **Caches.** The pnpm store (`actions/setup-node`, keyed by `pnpm-lock.yaml`), and per shard the Vitest transform cache (`node_modules/.vitest-cache`, the `fsModuleCache`) and results cache (`node_modules/.vite`). The Vitest key is `pnpm-lock.yaml` hash + shard + SHA, restored from the newest entry with the same lockfile hash and shard (then any shard), so each run saves a fresh cache and a lockfile change starts cold. Most of a cold file's 20 to 45 s is transform; a warm cache skips it.
- **Timeout.** `testTimeout` is 30 s in CI and 15 s locally. The 30 s is a safety net for slow, shared runners, not a fix: a test that needs more than 15 s locally is a defect to fix in the test.

The credit card specs (`finance-credit-cards.spec.ts`, and the credit card test of `real-backend-cards.spec.ts`) skip themselves while `CREDIT_CARDS_OFFERED` is false. `pnpm exec playwright test --config playwright.credit-cards.config.ts` builds the app with it on (`E2E_CREDIT_CARDS=on`, read by `next.config.ts`; never set in a deploy) and runs them at 360 px and on a computer. The job `credit-cards` of `e2e-nightly.yml` runs it, without the shared build cache. `finance-screens.spec.ts` checks, in the normal production build, that they are off.

The e2e specs mock the API in the browser (`e2e/support/mock-api.ts`), so no backend runs.

## Per-commit test selection

On push, `frontend.yml` and `backend.yml` run only the tests the change can affect. Lint, typecheck, `fmt`, `clippy`, the migration gate and the Playwright smoke run in full on every push, as before.

- **Base.** The `dedupe` job of each workflow reads, from the Actions API, the head SHA of the last successful run of the same workflow file on the same branch (the last 30 successful runs are searched). The selection compares this commit with that SHA, so a push after a red run still tests everything changed since the last green one. There is no base, and every test runs, when no such run exists, the API cannot be read, the base is not an ancestor of this commit (force push), or the run is not a push: `workflow_dispatch`, or a `workflow_call` (in a called run `github.event_name` is the caller's event, so both workflows declare a `called-run` input, `true` by default, that turns the selection off). The checkout fetches the full history to read the base.
- **Logs.** Each selection prints, in its job log and in the job summary, the files changed since the base (with their git status), the mode, the reason and what it selected: nothing is skipped without saying so. Paths are printed unquoted (`core.quotePath=false`).
- **Vitest** (`.github/scripts/select-vitest.sh`, job `vitest-select`):
  - `full` (8 shards) when there is no base, or a change touches `frontend/vitest.config.*`, `frontend/tsconfig*.json`, `frontend/package.json`, `frontend/pnpm-lock.yaml`, `frontend/pnpm-workspace.yaml`, `frontend/src/test/**`, `frontend/src/lib/**` or `frontend/src/components/**` (except their own test files), `.github/workflows/frontend.yml` or the selection script; or a file under `frontend/src/` is deleted or renamed (`git diff --name-status` `D` or `R`), which `vitest related` cannot follow; or a non-module file under `frontend/src/` changed (anything but `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs`, `.cjs`, `.mts`, `.cts`, `.json`, such as `globals.css` or `icon.svg`), which the import graph does not follow.
  - `changed` when module files under `frontend/src/`, files under `frontend/public/`, or `frontend/next.config.*` changed: one job runs `vitest related --run` on the added or modified module files plus every test file that reads from disk (found at run time with `git grep -l -E` over `frontend/src/**/*.test.ts(x)` for `node:fs`, `readFileSync`, `readdirSync`, an import from `fs`, `node:fs`, `fs/promises` or `node:fs/promises`, `import.meta.glob`, a `?raw` import, or `new URL(..., import.meta.url)`; 6 files today, among them `conventions.test.ts` and the theme tests). `vitest related` runs every test file that imports one of these files, directly or not, and each test file is a match for itself. The job log lists the files passed and every test run (`--reporter=verbose`, plus `github-actions` for annotations).
  - `none` when nothing under `frontend/src/`, `frontend/public/` or `frontend/next.config.*` changed (a backend-only or e2e-only push): the `vitest` job is skipped and `vitest-select` says why.
  - **No count limit.** Counting the selected tests before choosing one job or 8 shards means loading the module graph (`vitest list`, about 3 min locally) plus an install in the selection job on every push. Instead, the widely imported folders (`src/lib`, `src/components`, `src/test`) fall back to the full 8 shards, and a feature-level change selects far fewer files. If a selection still outgrows one job, the 45 min job timeout fails it visibly; nothing is skipped.
- **Backend tests** (`.github/scripts/select-crates.sh`, a step of each `test-part` job):
  - `full` (`cargo test --workspace`) when there is no base, the backend workflow or its scripts changed, or a change touches `backend/Cargo.toml`, `backend/Cargo.lock`, `backend/crates/shared_kernel/**`, `backend/app/**`, or any other file under `backend/` outside a crate (`.cargo/`, `rust-toolchain.toml`, `clippy.toml`, `.sqlx/`, `assistant-operations.txt`, ...).
  - `crates` when only crates changed (`backend/crates/<crate>/**`, `backend/mcp/**`; `backend/openapi.json` counts as `app`): the changed crates plus every workspace crate that depends on them, directly or not, read from `cargo metadata`. Today `app` depends on every crate, so a change to one crate tests that crate and `app`.
  - `none` when the only backend changes are `backend/docs/**`, `backend/*.md`, `backend/Dockerfile`, `backend/.dockerignore` or `backend/deny.toml`, or nothing under `backend/` changed: Postgres, the build and the tests are skipped, and the selection step says why.
  - The test step uses `--no-fail-fast`, so a failing crate never hides the others.
- **Gaps the nightly closes.** A selection can miss a test that depends on a changed file without importing it and without reading it through `node:fs` (for example, a crate that reads another crate's migrations at runtime). The full suites run every night (below); a failure there points to the push that caused it.

## Nightly, full suites (`tests-nightly.yml`)

- **The full Vitest suite** in 8 shards and **the whole backend workspace** (every crate, in the 4 parts of "Backend test parts", Postgres 16), every day at 05:00 UTC. The part `others` then runs the worst cases of the printed documents in release (`cargo test -p printable_forms --lib --release worst_case`), because their 3 s limit holds only in release builds. A scheduled run tests the production lineage, `build/first-round`, like `e2e-nightly.yml`: the `dedupe` job reads the branch's current SHA from the API and every job checks out that SHA. `workflow_dispatch` (any branch) and `workflow_call` test their own SHA. GitHub starts `schedule` only from the default branch, so the schedule works once this file is on `main`.
- A scheduled run is skipped when that `build/first-round` SHA already went green: the last job, `Full suites green at <sha>`, runs only when every shard and the backend tests passed, and `dedupe` (`actions: read`) looks for a job with that name and conclusion `success` in the last 30 successful runs of `tests-nightly.yml`. It skips with a notice when one exists. A failed, cancelled or missing run, or an API error, does not count: the suites run. `workflow_dispatch` always runs.
- Directive row 1.3 ("do not skip the full suites silently") is met by this nightly run plus the selection logs above.

## Nightly only (`e2e-nightly.yml`)

- **The full Playwright suite**: every spec in `frontend/e2e`, the four projects (`desktop`, `desktop-dark`, `tablet`, `mobile`), in 8 shards, on `build/first-round`. On push, only the smoke subset above runs.
- **WebKit, at a phone's size**: only the long lists (`long-lists.spec.ts`) and the public forms while the page loads (`auth-screens.spec.ts`), in one job beside the shards, with `frontend/playwright.webkit.config.ts`.
- GitHub runs `schedule` only from the default branch: the nightly starts once this file is on `main`. It can be started by hand (`workflow_dispatch`) on any branch.

## By hand only (`e2e-real-backend.yml`)

- **The real-backend specs** (`frontend/e2e/real-backend*.spec.ts`, `desktop` project) in 4 shards, each with its own Postgres 16, the API built from the same commit (it runs the migrations when it starts) and the production build of the web. `workflow_dispatch` only: `gh workflow run e2e-real-backend.yml --ref <branch>`, once the file is on `main`.
- One worker per shard: the API allows 20 authentication requests a minute per address, and `waitForAuthLimit` (`frontend/e2e/support/real-backend.ts`) reads the API's log and waits when a test would pass it.
- `real-backend-employee-salary.spec.ts` is dated for November 2026: its job runs with the runner's clock set to 2026-11-05.
- No secret: the API's keys are made in the job, and the people and companies are invented. When a shard fails, the Playwright report and the API's log are kept for 14 days, after a step checks that the API's keys are in neither. The log has the one-time codes of the invented people of a database that no longer exists.

## Not run in CI

- **Docs-only pushes.** `backend.yml` and `frontend.yml` ignore a push whose changed files are all under `docs/**` (`paths-ignore`). The code of that commit equals the code of the previous push, which already ran. `backend/docs/**` and `frontend/docs/**` are not under `docs/**` and still run. `e2e-nightly.yml` and `tests-nightly.yml` keep their schedules.
- **The same commit on `main` after a green `build/first-round` run.** Each run starts with a `dedupe` job (the only job with `actions: read`). On a push to `main`, it asks the Actions API for a `push` run of the same workflow file (`backend.yml` or `frontend.yml`) on `build/first-round` for that exact SHA that completed with conclusion `success`; when one exists, it skips every other job. A `build/first-round` run that failed, was cancelled, is still running, or never ran does not count, and any API error counts as no run: the `main` run then goes ahead (running twice is accepted, a false green is not). Pushes to `build/first-round` and `workflow_dispatch` always run everything. No workflow calls these with `workflow_call` today; in a called run `github.event_name` and `github.ref` are the caller's, so the same rule applies to the caller's event and branch. Push `build/first-round` first and wait for its run to go green before pushing the same commit to `main`, so the commit runs once. The triggers stay as ADR 0033 D14 sets them: `push` on `build/first-round` and `main`, plus `workflow_call`.
- `frontend/e2e/real-backend*.spec.ts` skip themselves without `E2E_BACKEND_LOG` (they need a running API with its log). They run in neither the push nor the nightly workflows, only by hand in `e2e-real-backend.yml` (below).
- `real_authorized_notes_verify_against_the_bundled_icp_brasil_chain` (`backend/crates/shared_kernel/src/nfe/signature_tests.rs`, line 2020) returns early with `SKIPPED` unless `NFE_REAL_FIXTURES_DIR` points at real authorized NF-e files, which stay outside the repository. It passes without checking anything in CI.
- Three `#[ignore]` tests (measurements, run by hand with `-- --ignored`): `backend/app/src/router/tests/negative_manual.rs` line 992, `backend/crates/data_export/src/application/usecases/company_export/archive.rs` line 501, and `backend/crates/finance/src/infra/database/tests.rs` line 8519.
- Backend end-to-end tests (`backend/tests/`) do not exist yet.

## Runtime estimate (2 vCPU runners, not yet measured)

| Workflow | Cold cache | Warm cache |
|---|---|---|
| `backend.yml` (jobs in parallel; `test` is the longest) | 35 to 50 min | 12 to 20 min |
| `frontend.yml` (`e2e-smoke` is the longest) | 10 to 15 min | 8 to 12 min |
| `e2e-nightly.yml` (per shard, 8 in parallel) | 20 to 35 min | 15 to 30 min |

Measured on GitHub (2026-11-28, before the per-commit selection): the full Vitest suite took 4.9 to 7.6 min per shard (8 shards), the whole `frontend.yml` about 52 billed minutes, `clippy` 5.7 min, and the full backend `test` stopped after 21.8 min at the `inventory` crate. That is why the full suites moved to the nightly run.

If `test` stays above about 20 minutes with a warm cache, split it: build the tests once (`cargo nextest archive`) and run partitions on several runners, or a matrix by crate.

## Deploy and change rules

- Deploy only a commit whose `Backend` and `Frontend` runs are green (on the Actions page, for that exact SHA, on `build/first-round`). A `main` run whose jobs were skipped by `dedupe` is not a result: read the result on `build/first-round`.
- A docs-only SHA has no run. It is deployable when the closest earlier SHA on `build/first-round` that has a run is green for both workflows and `git diff --quiet <ran-sha> <sha> -- . ':!docs'` exits 0 (identical code).
- The full suites must also be green for that code before a deploy (the user's rule of 2026-11-29: "the full workspace suite once before any merge to main or deploy"): a push run of `Backend`/`Frontend` tests only the affected crates and files. That is a `Tests nightly` run whose job `Full suites green at <sha>` succeeded, for the SHA or a commit with the same code outside `docs/`.
- **Deploy with the "Deploy" button:** Actions > Deploy > Run workflow, "Use workflow from" `build/first-round`. `deploy.yml` applies the two rules above and calls the EasyPanel deploy webhook only when they pass; the manual preconditions in `docs/deploy/easypanel.md` ("Atualizar para uma nova versão": License gate, R2, the read-only queries a release asks for) are still done by hand **before** pressing it.
- After each deploy, set the repository variable `PRODUCTION_REF` to the deployed SHA, so the next migration gate upgrades from what production really runs.

### The Deploy workflow (`deploy.yml`)

One job on GitHub-hosted `ubuntu-24.04` (the self-hosted runner on the production server is not used), `permissions: contents: read, actions: read`, environment `production` (its branch rule, its optional reviewer and its secret, below), concurrency group `deploy-production` with `cancel-in-progress: false`: a second Deploy waits for the first, and a third one replaces the waiting second (a concurrency group keeps only one pending run; the replaced one is cancelled). Every step fails closed: nothing is deployed and the error says why.

1. **Ref.** Any ref but `refs/heads/build/first-round` fails with an error.
2. **Green check.** It walks `git rev-list --first-parent` from the run's SHA (at most 50 commits). For each commit it asks `GET /repos/{repo}/actions/workflows/{backend.yml|frontend.yml}/runs?branch=build/first-round&head_sha=<sha>` and keeps the runs of that workflow file (`path`), branch and SHA; when there are several (a push run and a `workflow_dispatch` run), the newest by `created_at` counts, and a re-run is the same run with its latest attempt. A commit with neither run is skipped (docs-only); one with only one of the two fails. The first commit with both must have both `completed` with conclusion `success` (running, queued, failed or cancelled: no deploy), and, when it is not the run's SHA, `git diff --quiet <ran-sha> <sha> -- . ':!docs'` must exit 0. Any API error, or more than 100 runs for one SHA, fails.
3. **Full suites.** The commits among those 50 whose code equals the run's SHA outside `docs/` (`git diff --quiet <c> <sha> -- . ':!docs'`, the SHA itself included) are the accepted SHAs. The job lists the successful `tests-nightly.yml` runs created since the oldest accepted commit (`GET /repos/{repo}/actions/workflows/tests-nightly.yml/runs?status=success&created=>=<date>&per_page=100`), keeps the `schedule` runs and the `workflow_dispatch` runs on `build/first-round`, and reads their jobs (`GET /repos/{repo}/actions/runs/{id}/jobs`) for a job named `Full suites green at <accepted sha>` with conclusion `success`. The run's own `head_sha` is not used: a scheduled run starts from `main` and tests the `build/first-round` SHA its `dedupe` chose, which only the job name carries. None found, or an API error: no deploy, and the error tells the user to run it by hand (Actions > Tests nightly > Run workflow on `build/first-round`, wait for green, then Deploy again).
4. **Branch head.** The EasyPanel webhook deploys the head of `build/first-round`, not a given SHA, so the job reads the branch head (`GET /repos/{repo}/git/ref/heads/build/first-round`) and fails if it moved since the run started. A push between this check and EasyPanel's checkout is still possible: do not push to `build/first-round` while a Deploy runs, and confirm the deployed SHA in EasyPanel before setting `PRODUCTION_REF`.
5. **Webhook.** `curl -fsS --max-time 60 -o /dev/null -X POST "$EASYPANEL_WEBHOOK"`, the secret passed through `env` (never inline in the script, masked in the log); curl's own messages and the response body are discarded, and a failure prints a fixed message with curl's exit code, so neither the host nor the body reaches the log. No retry. A missing secret or an HTTP error fails the job. EasyPanel auto-deploy stays off: the webhook is only called by this workflow.

The job summary names the checked SHA, why it passed (exact SHA, or docs-only with the ran SHA) and the links of the `Backend`, `Frontend` and `Tests nightly` runs.
- Any change to `.github/**`, including an entry in `.github/migration-gate/allow.txt`, needs a matching entry of the user's approval in `docs/delivery/decisions.md`: these files decide what the gates check.

## Settings the user owns

- Repository variable `PRODUCTION_REF`: the commit (or tag) running in production, updated after each deploy. Without it the gate warns and uses the previous push.
- Environment `production` (GitHub → Settings → Environments → New environment), created **before** the first Deploy (a workflow that names a missing environment creates it with no protection):
  - Deployment branches and tags: "Selected branches and tags", only `build/first-round`.
  - Optional: Required reviewers, the user; each Deploy then waits for the user's approval.
  - Environment secret `EASYPANEL_WEBHOOK`: the EasyPanel deploy webhook URL of the Compose service. An environment secret, **not** a repository secret: a repository secret can be read by any workflow on any branch, this one only by a job of the `production` environment on `build/first-round`. Delete any repository secret of the same name.
- The other workflows need no secrets.
- Branch protection on `build/first-round` and `main` can require `Backend` and `Frontend` once they have passed once.
