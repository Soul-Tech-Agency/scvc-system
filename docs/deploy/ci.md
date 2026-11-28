# CI (GitHub Actions)

Workflows in `.github/workflows/`. All run on GitHub-hosted `ubuntu-24.04` runners (private repository: 2 vCPU, 7 GB RAM), pin every action by commit SHA, and cache Cargo (`Swatinem/rust-cache`), pnpm (`actions/setup-node`), Playwright browsers, the Next.js build cache, the Vitest transform cache and sqlx-cli.

| Workflow | Triggers | Jobs |
|---|---|---|
| `backend.yml` | push to `build/first-round` and `main`, `workflow_call`, `workflow_dispatch` | `fmt`, `clippy`, `test`, `migration-gate` |
| `frontend.yml` | push to `build/first-round` and `main`, `workflow_call`, `workflow_dispatch` | `lint-typecheck`, `vitest` (8 shards), `e2e-smoke` |
| `e2e-nightly.yml` | **schedule, every day 06:00 UTC (03:00 Brasília)**, `workflow_call`, `workflow_dispatch` | `playwright` (8 shards) |
| `scale-app.yml` | unchanged (desktop scale app) | |
| `license-gate.yml` | arrives with the cameras branch (push to `build/first-round` and `main`, `workflow_call`); not duplicated here | |

## Backend (`backend.yml`)

| Job | Runs | Notes |
|---|---|---|
| `fmt` | `cargo fmt --all --check` | |
| `clippy` | `cargo clippy --workspace --all-targets --locked -- -D warnings` with `SQLX_OFFLINE=true` and no `DATABASE_URL` | This is the "sqlx offline check" (below). |
| `test` | `cargo test --workspace --locked` against Postgres 16.16 (`postgres:16-bookworm`, the production image, pinned by digest in `backend.yml`; `DATABASE_URL`, each `#[sqlx::test]` creates its own database) | Postgres runs with `fsync=off` (data lives only for the job). |
| `migration-gate` | `.github/scripts/migration-gate.sh` | Below. |

Rust toolchain: `1.99.1`, what the production image's `rust:1.99-bookworm` (`backend/Dockerfile`) resolves to. The agents' server has 1.100, whose clippy and rustfmt can differ: until the user decides the toolchain (moving `backend/Dockerfile` and CI to 1.100 together is the user's decision), run `cargo +1.99.1 fmt --all` and `cargo +1.99.1 clippy --workspace --all-targets -- -D warnings` before pushing. Debug info is reduced to line tables in CI (`CARGO_PROFILE_*_DEBUG`) to keep the target folder within the runner's disk.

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

**The seed** (`.github/migration-gate/autoseed.sql`) is generated from the catalog of the base schema, so it follows the schema without upkeep. Each application table gets up to two rows: row 1 fills every column without a default (nullable ones too), row 2 only the `NOT NULL` ones (nullables stay `NULL`). All `company_id` columns hold one company. Values come from the column types, the literals in the table's `CHECK` constraints (filtered through the single-column checks), and common Brazilian formats (CPF, CNPJ, UF, CEP, NCM, CFOP, e-mail, phone). Foreign keys take a row of the parent table, so children are seeded after their parents. Range-partitioned tables get an October 2026 partition named like the app's (`<table>_2026_10`). On the schema of 2026-11-27 it seeds 149 of 188 tables with 281 rows.

**Gaps** (known, not hidden):

- The seed is synthetic. It is not production data and not a production schema dump. Tables it cannot satisfy (cross-column checks such as `finance.contracts` pricing, `payroll.allocations` totals, storage keys built from other columns) and their children stay empty; the list is in `seed-report.tsv` in the artifact and the count in the job summary. A migration that only touches those tables is checked for schema and down/up, not for data.
- One or two rows per table: a migration whose problem shows only with volume (duplicates for a new unique index, slow backfills, lock time) is not caught.
- Production may have drifted from its migrations (manual changes, invalid indexes, runtime partitions). To close this, the user can provide a schema-only dump of production (`pg_dump --schema-only`, no data, no personal data) to compare against the base revision's migrated schema; nothing in CI reads production.
- Until `PRODUCTION_REF` is set, the base is the previous push, which may be newer than production: migrations pushed earlier but not yet deployed are then treated as already applied.

## Frontend (`frontend.yml`)

| Job | Runs |
|---|---|
| `lint-typecheck` | `pnpm lint`, `pnpm typecheck` (`next typegen && tsc --noEmit`) |
| `vitest` | `pnpm test --shard=<i>/8` (`vitest run`), a matrix of 8 jobs, one per shard, each with a 45 min job timeout |
| `e2e-smoke` | `pnpm build`, then Playwright with `playwright.qa.config.ts`, project `desktop`, only the `*-screens.spec.ts` specs (10 files, about 110 tests) |

Vitest in CI:

- **Sharded.** The suite (about 675 files) is split by file into 8 jobs (`--shard=1/8` to `8/8`) that run in parallel. Every shard runs on every push; `fail-fast: false` lets each shard finish, so every failure shows. The commit is green only when all 8 shards are green: no shard has `continue-on-error`, and a failed or cancelled shard fails the `Frontend` run.
- **Workers.** `vitest.config.mts` switches on `CI` (GitHub sets `CI=true`): `pool: "forks"`, `maxWorkers: 2` (one per vCPU of the 2 vCPU runner), `isolate: true`. Locally, without `CI`, Vitest keeps its defaults (one worker per CPU).
- **Caches.** The pnpm store (`actions/setup-node`, keyed by `pnpm-lock.yaml`), and per shard the Vitest transform cache (`node_modules/.vitest-cache`, the `fsModuleCache`) and results cache (`node_modules/.vite`). The Vitest key is `pnpm-lock.yaml` hash + shard + SHA, restored from the newest entry with the same lockfile hash and shard (then any shard), so each run saves a fresh cache and a lockfile change starts cold. Most of a cold file's 20 to 45 s is transform; a warm cache skips it.
- **Timeout.** `testTimeout` is 30 s in CI and 15 s locally. The 30 s is a safety net for slow, shared runners, not a fix: a test that needs more than 15 s locally is a defect to fix in the test.

The e2e specs mock the API in the browser (`e2e/support/mock-api.ts`), so no backend runs.

## Nightly only (`e2e-nightly.yml`)

- **The full Playwright suite**: every spec in `frontend/e2e`, the four projects (`desktop`, `desktop-dark`, `tablet`, `mobile`), in 8 shards, on `build/first-round`. On push, only the smoke subset above runs.
- GitHub runs `schedule` only from the default branch: the nightly starts once this file is on `main`. It can be started by hand (`workflow_dispatch`) on any branch.

## Not run in CI

- **Docs-only pushes.** `backend.yml` and `frontend.yml` ignore a push whose changed files are all under `docs/**` (`paths-ignore`). The code of that commit equals the code of the previous push, which already ran. `backend/docs/**` and `frontend/docs/**` are not under `docs/**` and still run. `e2e-nightly.yml` keeps its schedule.
- **The same commit on `main` after a green `build/first-round` run.** Each run starts with a `dedupe` job (the only job with `actions: read`). On a push to `main`, it asks the Actions API for a `push` run of the same workflow file (`backend.yml` or `frontend.yml`) on `build/first-round` for that exact SHA that completed with conclusion `success`; when one exists, it skips every other job. A `build/first-round` run that failed, was cancelled, is still running, or never ran does not count, and any API error counts as no run: the `main` run then goes ahead (running twice is accepted, a false green is not). Pushes to `build/first-round` and `workflow_dispatch` always run everything. No workflow calls these with `workflow_call` today; in a called run `github.event_name` and `github.ref` are the caller's, so the same rule applies to the caller's event and branch. Push `build/first-round` first and wait for its run to go green before pushing the same commit to `main`, so the commit runs once. The triggers stay as ADR 0033 D14 sets them: `push` on `build/first-round` and `main`, plus `workflow_call`.
- `frontend/e2e/real-backend*.spec.ts` skip themselves without `E2E_BACKEND_LOG` (they need a running API with its log and, for some, `E2E_PSQL` and a fixed month). They run in neither the push nor the nightly workflows. Running them needs a job that builds and starts the API against Postgres; that is a follow-up.
- `real_authorized_notes_verify_against_the_bundled_icp_brasil_chain` (`backend/crates/shared_kernel/src/nfe/signature_tests.rs`, line 2020) returns early with `SKIPPED` unless `NFE_REAL_FIXTURES_DIR` points at real authorized NF-e files, which stay outside the repository. It passes without checking anything in CI.
- Three `#[ignore]` tests (measurements, run by hand with `-- --ignored`): `backend/app/src/router/tests/negative_manual.rs` line 992, `backend/crates/data_export/src/application/usecases/company_export/archive.rs` line 501, and `backend/crates/finance/src/infra/database/tests.rs` line 8519.
- Backend end-to-end tests (`backend/tests/`) do not exist yet.

## Runtime estimate (2 vCPU runners, not yet measured)

| Workflow | Cold cache | Warm cache |
|---|---|---|
| `backend.yml` (jobs in parallel; `test` is the longest) | 35 to 50 min | 12 to 20 min |
| `frontend.yml` (`e2e-smoke` is the longest) | 10 to 15 min | 8 to 12 min |
| `e2e-nightly.yml` (per shard, 8 in parallel) | 20 to 35 min | 15 to 30 min |

If `test` stays above about 20 minutes with a warm cache, split it: build the tests once (`cargo nextest archive`) and run partitions on several runners, or a matrix by crate.

## Deploy and change rules

- Deploy only a commit whose `Backend` and `Frontend` runs are green (on the Actions page, for that exact SHA, on `build/first-round`). A `main` run whose jobs were skipped by `dedupe` is not a result: read the result on `build/first-round`.
- A docs-only SHA has no run. It is deployable when the closest earlier SHA on `build/first-round` that has a run is green for both workflows and `git diff --quiet <ran-sha> <sha> -- . ':!docs'` exits 0 (identical code).
- After each deploy, set the repository variable `PRODUCTION_REF` to the deployed SHA, so the next migration gate upgrades from what production really runs.
- Any change to `.github/**`, including an entry in `.github/migration-gate/allow.txt`, needs a matching entry of the user's approval in `docs/delivery/decisions.md`: these files decide what the gates check.

## Settings the user owns

- Repository variable `PRODUCTION_REF`: the commit (or tag) running in production, updated after each deploy. Without it the gate warns and uses the previous push.
- No secrets are needed by these workflows.
- Branch protection on `build/first-round` and `main` can require `Backend` and `Frontend` once they have passed once.
