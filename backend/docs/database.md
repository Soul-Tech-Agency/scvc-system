# Table design, concurrency, and migrations

## Table design

Tables have few columns that can be `NULL`. A column is nullable only when "no value" is a normal state for any row: `deleted_at`, the time of a state a row may never reach (`confirmed_at`), a truly optional field (a complement, a note), or a reference whose absence means something (`owner_id` `NULL` = the company's own stock).

- **Fields that exist together** (an address, bank details, a certificate) go in their own table, 1:1 with the main one: its primary key is the main row's id, and its columns are `NOT NULL`. No row means no group. In the entity, the group stays an `Option` of a struct or value object, and the repository reads and writes both tables in one transaction.
- **Data of only one kind or stage of a row** (the SEFAZ data of an issued note, the payment of a freight the company pays) goes in its own table the same way.
- **Where a row comes from**, when it can come from several places, is a pair of columns: `origin` (text, restricted by a `CHECK`) and `origin_id` (`NULL` only for an origin without a record, such as `manual`). Never one column per possible origin. In the entity, it is an enum with data.
- **A link between two records of the same module is stored on one side only**: the title points to the purchase that generated it, and the purchase doesn't keep the title's id.
- **A record that changes several things of the same kind** (a stock movement changing two balances) is a header plus one row per line, never a set of `destination_*` columns.
- When a nullable column depends on a kind, a `CHECK` constraint ties them (e.g., `counterparty_id` only on an `exit`).

## Concurrency

When a rule spans several entities (e.g., "every company has at least one owner"), the main entity is loaded with its dependents and has a `version` column. `save` writes everything in one transaction, only if the version is unchanged (`UPDATE ... SET version = version + 1 WHERE id = $1 AND version = $2`); if no row is affected, it returns `RepositoryError::Conflict` and writes nothing.

## Migrations

Each module has its own Postgres schema and migrations, through sqlx 0.9's per-crate `sqlx.toml`. The `sqlx` dependency needs the `sqlx-toml` and `migrate` features, and sqlx-cli is installed with `cargo install sqlx-cli --features postgres,sqlx-toml`.

```toml
[migrate]
create-schemas = ["party"]
table-name = "party._sqlx_migrations"
```

- Table names are always schema-qualified (`party.users`), in migrations and in queries. Never change `search_path`.
- Run sqlx-cli from inside the module folder, so it picks up the module's `sqlx.toml`: `cd crates/<module> && sqlx migrate add -r <description>`, and `sqlx migrate run`.
- `lib.rs` exposes `migrate`, which `app` calls at startup:

```rust
pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}
```

- A content guard that compares `pg_get_constraintdef` text (such as `finance.assert_offsets_checks_known()`) matches the PostgreSQL 16 output exactly. After a major PostgreSQL upgrade it fails closed (every migration calling it stops) until its known texts are checked against the new version and the guard is updated in a new migration.
