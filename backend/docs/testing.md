# Tests and validation

## Tests

- Unit tests live in each usecase file and use the fakes. Entities and value objects test their invariants in their own files.
- A usecase is finished only when its tests are written and pass.
- Every migration that copies, moves, or reshapes existing data has a migration test, written with it, in `backend/tests/migrations/` (the `backend/tests/` crate, a workspace crate of its own, is created with the first one). With `#[sqlx::test]` and the local Postgres, the test applies the module's migrations before it, inserts rows in the old shape (including edge cases: `NULL`s, removed rows, zeros, the largest values), applies the new migration, and checks that every row is in its new place with the same values.
- A migration test that takes a module's migrations back below some version must first take back every newer migration whose rows or constraints depend on the old keys, newest first, and apply them again after. In `finance`, the helpers `revert_latest`, `revert_after`, `reapply_latest` and `reapply_after` (`crates/finance/src/infra/database/mod.rs`, module `testing`) do it from the hand-kept list `LATEST`: every new `finance` migration that depends on the keys or columns of an older one goes into `LATEST`, in migration order (the helpers take them back newest first), in the same change.
- End-to-end tests come at the end of the project, also in `backend/tests/`. Don't write them now.
- Connection budget: `#[sqlx::test]` gives each test binary 20 connections, and each test up to 5 of them, with a 30 s wait (fixed in sqlx). `backend/.cargo/config.toml` sets `RUST_TEST_THREADS=4`, so 4 tests × 5 connections fit in the 20 (a starting test only holds a short-lived connection to create its database, in its own thread's slot). Run `cargo` from `backend/`: cargo finds `.cargo/config.toml` from the current directory, so `--manifest-path` from the repository root skips the setting. Don't pass a higher `--test-threads`: tests then wait for each other's connections and fail with `PoolTimedOut` under load. Inside a test, keep concurrent database work at 4 tasks or fewer (for example with a `tokio::sync::Semaphore`), or the waiting tasks reach the 30 s.

## Validation

While working, use `cargo check -p <crate>` and `cargo test -p <crate>`. Before finishing any task, run once from `backend/`:

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

If the project uses the `sqlx::query!` macros, run `cargo sqlx prepare --workspace` after changing queries. If a route or its types changed, run `cargo run -p app -- export-openapi`.
