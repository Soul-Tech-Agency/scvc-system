# Changing what is already in production

Production holds real data, and a release never loses, corrupts, or silently changes a record that exists. `app` runs the migrations at startup, so every rule below holds for every migration.

**Migrations**

- A migration is never edited or deleted once committed: it may have run in production, and sqlx refuses to start when an applied migration changed. A fix is a new migration.
- Changes are additive first (expand, then contract). To rename or reshape a column or a table: add the new one, copy the data into it in the same migration, and switch the code to it; drop the old one only in a later release, as a task of its own. Never `RENAME` or `DROP` in the release that introduces the replacement.
- A new `NOT NULL` column has a `DEFAULT`, or is filled in the same migration before the constraint is set.
- A destructive or narrowing change (dropping a column or a table, narrowing a type, removing a value from a `CHECK`, or adding a `CHECK`, a unique index, or a `NOT NULL` over existing rows) is made only when the task says the user approved it. The migration first proves that no row breaks it: a `DO` block that raises an exception when any row would, so the migration fails and changes nothing.
- A value stored as text for an enum is only ever added. Renaming one is adding the new value, moving the rows, and removing the old value in a later release.
- A migration moves or reshapes data; it never changes its meaning (a quantity, a price, an amount, a status). Business data is corrected through usecases (a reversal, an adjustment, a `Correction` transfer), so the correction is audited.
- Data a migration copies is checked in the same migration: a `DO` block compares the row counts, and the sums of money and quantities, between the old place and the new one, and raises an exception when they differ.
- Every migration starts with `SET LOCAL lock_timeout = '5s'`, so it fails instead of blocking the system when a table is busy. An index on a large table (movements, movement lines, tickets, audit records, outbox events) is created with `CREATE INDEX CONCURRENTLY`, in a migration of its own that starts with sqlx's `-- no-transaction` directive and holds a single statement, without `SET`: Postgres runs a string of several statements in an implicit transaction, which `CREATE INDEX CONCURRENTLY` and `DROP INDEX CONCURRENTLY` refuse. They take only a `SHARE UPDATE EXCLUSIVE` lock and never block reads or writes. Its up uses `IF NOT EXISTS` and its down `DROP INDEX CONCURRENTLY IF EXISTS`.
- After a release with a `CONCURRENTLY` migration, check for invalid indexes: `SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;`. A build that failed halfway leaves its index invalid, and `IF NOT EXISTS` skips it on the next run; drop it with `DROP INDEX CONCURRENTLY` and run the migration again.
- Every migration has its down file (`-r`), for development. Production only rolls forward: a mistake is fixed by a new migration, because the down file of a destructive step can't bring data back.

**Rules change forward**

- A new or changed business rule applies to the records created from then on. Existing records keep what was decided when they were made (a priced sale, a movement's cost, a withdrawal's fee). Changing past records is the user's explicit decision, carried out through usecases, never by recomputing them.

**Stored JSON**

- Events stay in the outbox while a new version starts, and failed ones can wait for days, so every later version must read them (see `docs/events-and-queries.md`). The same goes for stored JSON read back by the code, such as `fiscal`'s `TaxRule.taxes`: a new version still reads the old shape.

**Payroll history guard (the codebase's first triggers)**

- `payroll`'s recorded facts (runs, versions, employee lines, rubric lines, terceiros, allocation shares, imports) refuse every `UPDATE`, `DELETE` and `TRUNCATE` through triggers. The tables with a state (charge profiles, allocations, openings, guides and their titles and lines, run documents, documents) accept an `UPDATE` of their state columns only (`payroll.allow_only`), and the reference data (rubrics, cost centers, revenue codes, import mappings) accept an `UPDATE` but never a `DELETE` (soft delete only). See ADR 0017 A3-M2.
- The only bypass is the company purge, through `payroll`'s single function `authorize_purge` (`infra/database/purge_repository.rs`): inside one transaction it sets `payroll.purging_company` to `'<company id>:<txid_current()>'` (transaction-local), then the purge deletes `WHERE company_id = '<company id>'` leaf-first (`PURGE_ORDER`). The value is bound to that transaction's id, so a session-level setting or one left from another transaction opens nothing, and only that company's rows can be deleted; `UPDATE` is never bypassed.
- A run version is closed once a later version exists or it is a reversal: inserting employees or rubric lines into it is refused (`payroll.check_version_open`). Reference rows (rubrics, cost centers, revenue codes, import mappings) never change `id` or `company_id` (`payroll.keep_identity`).
- Fixing payroll data under the guard is a reviewed migration that sets `payroll.purging_company` for a `DELETE` of that company only, or a correction through the use cases (a new run version, a reversal, a supersession). Never `ALTER TABLE ... DISABLE TRIGGER`: it bypasses the guard for every company and leaves no trace. The guard protects against application bugs, not against the database owner.
- `inventory.grain_debt_actions` refuses every `UPDATE` except a one-time reversal and the partner-purge reason replacement (`inventory.guard_grain_debt_action()`, ADR 0046 R11.4/R12). A future backfill that updates these rows meets this guard: it is a reviewed migration that changes the guard by content, never `DISABLE TRIGGER`.
- `payroll.cost_centers.name_key` is written only by `CostCenterName::key`. Changing that normalization is a backfill migration.
