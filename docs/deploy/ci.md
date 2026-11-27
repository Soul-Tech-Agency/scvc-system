# CI (GitHub Actions)

Workflows in `.github/workflows/`. All run on GitHub-hosted `ubuntu-24.04` runners (private repository: 2 vCPU, 7 GB RAM), pin every action by commit SHA, and cache Cargo (`Swatinem/rust-cache`), pnpm (`actions/setup-node`), Playwright browsers, the Next.js build cache and sqlx-cli.

| Workflow | Triggers | Jobs |
|---|---|---|
| `backend.yml` | push to `build/first-round` and `main`, `workflow_call`, `workflow_dispatch` | `fmt`, `clippy`, `test`, `migration-gate` |
| `frontend.yml` | push to `build/first-round` and `main`, `workflow_call`, `workflow_dispatch` | `lint-typecheck`, `vitest`, `e2e-smoke` |
| `e2e-nightly.yml` | **schedule, every day 06:00 UTC (03:00 Brasília)**, `workflow_call`, `workflow_dispatch` | `playwright` (8 shards) |
| `scale-app.yml` | unchanged (desktop scale app) | |
| `license-gate.yml` | arrives with the cameras branch (push to `build/first-round` and `main`, `workflow_call`); not duplicated here | |

## Backend (`backend.yml`)

| Job | Runs | Notes |
|---|---|---|
| `fmt` | `cargo fmt --all --check` | |
| `clippy` | `cargo clippy --workspace --all-targets --locked -- -D warnings` with `SQLX_OFFLINE=true` and no `DATABASE_URL` | This is the "sqlx offline check" (below). |
| `test` | `cargo test --workspace --locked` against Postgres 16 (`DATABASE_URL`, each `#[sqlx::test]` creates its own database) | Postgres runs with `fsync=off` (data lives only for the job). |
| `migration-gate` | `.github/scripts/migration-gate.sh` | Below. |

Rust toolchain: `1.99.0`, the one the production image builds with (`backend/Dockerfile`, `rust:1.99-bookworm`). Debug info is reduced to line tables in CI (`CARGO_PROFILE_*_DEBUG`) to keep the target folder within the runner's disk.

### sqlx offline check

The backend has no compile-time query macros (`sqlx::query!` and family) and no `backend/.sqlx`: every query is a runtime string, checked by the tests against a real Postgres. So the offline check is:

- `clippy` compiles the whole workspace with `SQLX_OFFLINE=true` and no database. It fails if a query macro appears without `backend/.sqlx`, and a step before it names the offending lines.
- When `backend/.sqlx` exists, `migration-gate` also runs `cargo sqlx prepare --workspace --check` against the migrated database.
- The migrations themselves are checked on a fresh Postgres by the tests and by the migration gate.

### Migration gate

The gate answers one question: does this revision's migrations upgrade a database shaped like production without losing or changing data?

1. **Base revision**: the input `migration-base-ref`, else the repository variable `PRODUCTION_REF` (the revision running in production), else the previous push to the branch (with a warning), else `HEAD~1`.
2. **Static rules** for the migrations added since the base (`backend/docs/production-data.md`): a committed migration edited or deleted fails; a new up without its down fails; a new up that does not start with `SET LOCAL lock_timeout` fails, unless it is a `-- no-transaction` file with one `CONCURRENTLY` statement and no `SET`. Possibly destructive or narrowing statements (`DROP TABLE/COLUMN/SCHEMA/TYPE`, `RENAME TO/COLUMN`, `ALTER COLUMN ... TYPE`, `SET NOT NULL`, `UNIQUE` constraints and indexes, `DELETE`, `UPDATE`, `TRUNCATE`) are reported as warnings with their line numbers, one per file; they do not fail the job (the data check below does).
3. **Upgrade with a seed**: a fresh Postgres 16 gets the base revision's migrations with sqlx-cli 0.9.0 built with `sqlx-toml` (the same sqlx version and the same per-crate `sqlx.toml` as the app's `migrate!()`), crate by crate in the order `app/src/main.rs` `migrate()` runs them. Then the seed, then this revision's migrations (sqlx refuses an applied migration that changed or disappeared, as the app does at startup). Every seeded row must still exist (matched by primary key) with the same value in every column that still exists; dropped tables and columns and changed column types are reported too. Any finding fails the job unless its object is in `.github/migration-gate/allow.txt`.
4. **Down/up**: on another fresh database without seed, base then new migrations, schema dump, revert the new migrations with their down files (per crate, back to the base's last version), apply them again, schema dump: the two dumps must be identical.

The job uploads `migration-gate-out/` (seed report, findings, schema dumps and diff).

The script was exercised locally against Postgres 16 with a psql stand-in for sqlx-cli (upgrade from `1dcb6a30^`, 14 new migrations: passed; a migration dropping a column and rewriting a value: failed with both findings). Its first run with the real sqlx-cli is the first CI run.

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
| `vitest` | `pnpm test` (`vitest run`) |
| `e2e-smoke` | `pnpm build`, then Playwright with `playwright.qa.config.ts`, project `desktop`, only the `*-screens.spec.ts` specs (10 files, about 110 tests) |

The e2e specs mock the API in the browser (`e2e/support/mock-api.ts`), so no backend runs.

## Nightly only (`e2e-nightly.yml`)

- **The full Playwright suite**: every spec in `frontend/e2e`, the four projects (`desktop`, `desktop-dark`, `tablet`, `mobile`), in 8 shards, on `build/first-round`. On push, only the smoke subset above runs.
- GitHub runs `schedule` only from the default branch: the nightly starts once this file is on `main`. It can be started by hand (`workflow_dispatch`) on any branch.

## Not run in CI

- `frontend/e2e/real-backend*.spec.ts` skip themselves without `E2E_BACKEND_LOG` (they need a running API with its log and, for some, `E2E_PSQL` and a fixed month). They run in neither the push nor the nightly workflows. Running them needs a job that builds and starts the API against Postgres; that is a follow-up.
- Backend end-to-end tests (`backend/tests/`) do not exist yet.

## Runtime estimate (2 vCPU runners, not yet measured)

| Workflow | Cold cache | Warm cache |
|---|---|---|
| `backend.yml` (jobs in parallel; `test` is the longest) | 35 to 50 min | 12 to 20 min |
| `frontend.yml` (`e2e-smoke` is the longest) | 10 to 15 min | 8 to 12 min |
| `e2e-nightly.yml` (per shard, 8 in parallel) | 20 to 35 min | 15 to 30 min |

If `test` stays above about 20 minutes with a warm cache, split it: build the tests once (`cargo nextest archive`) and run partitions on several runners, or a matrix by crate.

## Settings the user owns

- Repository variable `PRODUCTION_REF`: the commit (or tag) running in production, updated after each deploy. Without it the gate warns and uses the previous push.
- No secrets are needed by these workflows.
- Branch protection on `build/first-round` and `main` can require `Backend` and `Frontend` once they have passed once.
