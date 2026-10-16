# Tests and validation

## Tests

- Unit tests live in each usecase file and use the fakes. Entities and value objects test their invariants in their own files.
- A usecase is finished only when its tests are written and pass.
- Every migration that copies, moves, or reshapes existing data has a migration test, written with it, in `backend/tests/migrations/` (the `backend/tests/` crate, a workspace crate of its own, is created with the first one). With `#[sqlx::test]` and the local Postgres, the test applies the module's migrations before it, inserts rows in the old shape (including edge cases: `NULL`s, removed rows, zeros, the largest values), applies the new migration, and checks that every row is in its new place with the same values.
- End-to-end tests come at the end of the project, also in `backend/tests/`. Don't write them now.

## Validation

While working, use `cargo check -p <crate>` and `cargo test -p <crate>`. Before finishing any task, run once from `backend/`:

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

If the project uses the `sqlx::query!` macros, run `cargo sqlx prepare --workspace` after changing queries. If a route or its types changed, run `cargo run -p app -- export-openapi`.
