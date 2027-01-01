# Server setup (Linux dev server)

Layout under `/srv/www/scvc-sistemas/`:

| Path | What |
|---|---|
| `repo/` | main checkout, branch `build/first-round` (integration) |
| `wt/<name>/` | one worktree per task (`harvest-fe`, `phone-fe`, `fe-text-align`) |
| `env.sh` | shell env for cargo/sccache/Postgres; `. /srv/www/scvc-sistemas/env.sh <name>` |
| `pg.sh` | `start`, `stop`, `status` for the local Postgres 16 |
| `write-backend-env.sh` | creates a worktree's `backend/.env` |
| `logs/` | baseline logs |

## Git

The repo-local identity is the repo owner (`user.name` and `user.email` set with `git config` in the main checkout) (shared by every worktree). Commits stay local until the Maestro authorizes a push.

## Cargo

`/opt/rust/cargo/registry` is owned by group `devs`, and agents run as `dev5` (no write access). Use a per-user cargo home; the toolchain stays in `/opt/rust`. `env.sh` exports:

```bash
export CARGO_HOME=$HOME/.cargo-scvc
export RUSTUP_HOME=/opt/rust/rustup
export RUSTC_WRAPPER=sccache SCCACHE_DIR=/srv/www/scvc-sistemas/sccache SCCACHE_CACHE_SIZE=20G
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=6
export CARGO_TARGET_DIR=/srv/www/scvc-sistemas/target/<worktree-name>   # one per worktree
export DATABASE_URL=postgres://postgres@127.0.0.1:<port of the worktree>/scvc_<name>   # set by env.sh
```

`CARGO_HOME` must be set in every shell that runs cargo (the `/opt/rust/cargo/bin` proxies stay on `PATH`). Cargo builds on this machine are shared with other projects: keep `CARGO_BUILD_JOBS` at 6 or less per run.

## Postgres

Docker is not available. Postgres 16 (extracted from the Ubuntu package, no root) runs as **one cluster per worktree**, so parallel `cargo test` runs never delete each other's `_sqlx_test_*` databases. Superuser `postgres`, trust auth on loopback only, data in `/srv/www/scvc-sistemas/pg/<name>`. Clusters are not started by systemd: after a reboot run `/srv/www/scvc-sistemas/pgw.sh <name> start`.

| Worktree | Port | Database |
|---|---|---|
| `repo` (main, `pg.sh`) | 57432 | `scvc_dev` |
| `harvest-fe` | 57433 | `scvc_harvest_fe` |
| `phone-fe` | 57434 | `scvc_phone_fe` |
| `fe-text-align` | 57435 | `scvc_fe_text_align` |

`. /srv/www/scvc-sistemas/env.sh <name>` |
| `pg.sh` | `start`, `stop`, `status` for the local Postgres 16 |
| `write-backend-env.sh` | creates a worktree's `backend/.env` |
| `logs/` | baseline logs |

## Git

The repo-local identity is the repo owner (`user.name` and `user.email` set with `git config` in the main checkout) (shared by every worktree). Commits stay local until the Maestro authorizes a push.

## Cargo

`/opt/rust/cargo/registry` is owned by group `devs`, and agents run as `dev5` (no write access). Use a per-user cargo home; the toolchain stays in `/opt/rust`. `env.sh` exports:

```bash
export CARGO_HOME=$HOME/.cargo-scvc
export RUSTUP_HOME=/opt/rust/rustup
export RUSTC_WRAPPER=sccache SCCACHE_DIR=/srv/www/scvc-sistemas/sccache SCCACHE_CACHE_SIZE=20G
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=6
export CARGO_TARGET_DIR=/srv/www/scvc-sistemas/target/<worktree-name>   # one per worktree
export DATABASE_URL=postgres://postgres@127.0.0.1:<port of the worktree>/scvc_<name>   # set by env.sh
```

`CARGO_HOME` must be set in every shell that runs cargo (the `/opt/rust/cargo/bin` proxies stay on `PATH`). Cargo builds on this machine are shared with other projects: keep `CARGO_BUILD_JOBS` at 6 or less per run.

## Postgres

Docker is not available. Postgres 16 (extracted from the Ubuntu package, no root) runs as **one cluster per worktree**, so parallel `cargo test` runs never delete each other's `_sqlx_test_*` databases. Superuser `postgres`, trust auth on loopback only, data in `/srv/www/scvc-sistemas/pg/<name>`. Clusters are not started by systemd: after a reboot run `/srv/www/scvc-sistemas/pgw.sh <name> start`.

| Worktree | Port | Database |
|---|---|---|
| `repo` (main, `pg.sh`) | 57432 | `scvc_dev` |
| `barter-fe` | 57433 | `scvc_barter_fe` |
| `harvest-records` | 57434 | `scvc_harvest_records` |
| `brand-name` | 57435 | `scvc_brand_name` |
| `unproven-phone` | 57436 | `scvc_unproven_phone` |

`. /srv/www/scvc-sistemas/env.sh <name>` exports the right `DATABASE_URL`; never point a worktree at another one's port. A new worktree needs a new port: add it to `pgw.sh` and `env.sh`, then `pgw.sh <name> init`. Ports 55432 and 55433 belong to other projects: do not use them.

`sqlx::test` creates and drops its own databases, so `postgres` (superuser, CREATEDB) is the right user.

## Preparing a worktree

```bash
W=/srv/www/scvc-sistemas/wt/<name>
/srv/www/scvc-sistemas/pgw.sh <name> init   # its own cluster, see Postgres
psql -h 127.0.0.1 -p <its port> -U postgres -c 'create database scvc_<name_with_underscores>'
PGPORT_W=<its port> /srv/www/scvc-sistemas/write-backend-env.sh $W scvc_<name_with_underscores> <free API port 8081+>
cd $W/backend && . /srv/www/scvc-sistemas/env.sh <name>
export DATABASE_URL=$(grep ^DATABASE_URL .env | cut -d= -f2-)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd $W/frontend && cp ../../../repo/frontend/.env.local .env.local   # NEXT_PUBLIC_API_URL=http://localhost:<backend port>
pnpm install --frozen-lockfile && pnpm lint && pnpm typecheck && pnpm test && pnpm build
```

`.env` and `.env.local` are gitignored. Wrap long runs in `timeout`.

## Going back to an older image

- Once a purchase has `competence_pending_reason = held_period_closed`, an image older than the release that first reads the reason (the one with migration `20270211100000`) can't read that purchase, nor the lists it is in. Count them first: `SELECT count(*) FROM finance.purchases WHERE competence_pending_reason = 'held_period_closed'`.
- With zero, any earlier image that runs on the current migrations is safe; with one or more, go back only to an image that knows the reason. Never clear the reason by hand to go back: the month would lose the mark.
- The reading goes out one release before the writing, with the same two migrations: from the release that writes the reason, going back one release is always safe.
- While a receivable of a broker's debit is live, never go back more than one release: the older ones don't lower it when a payment of the broker is undone. Count them first: `SELECT count(*) FROM finance.titles WHERE origin = 'broker_debit' AND deleted_at IS NULL`.

## Real-backend e2e

Start the API (it reads `backend/.env`, applies migrations, `APP_ENV=development` logs auth codes and messages instead of sending them, exports go to `backend/.local-storage/`):

```bash
cd $W/backend && . /srv/www/scvc-sistemas/env.sh <name> && cargo run -p app
```

Frontend: `NEXT_PUBLIC_API_URL=http://localhost:<backend port>`; the origin it is served from must be in `ALLOWED_ORIGINS` (`.env` allows 3000 and 3100). `pnpm e2e` builds into the shared `.next`, so run it in one worktree at a time (port via `E2E_PORT`, default 3100).
