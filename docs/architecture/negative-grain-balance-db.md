# Negative grain balance: database decision

**Owner:** Database Architect · **Date:** 2026-11-23 · **Feature:** #32, [`docs/product/features/negative-grain-balance.md`](../product/features/negative-grain-balance.md) · **Rules:** [inventory, Stock and owners](../../backend/crates/inventory/CLAUDE.md#stock-and-owners) (Negative balances), [Concurrency](../../backend/crates/inventory/CLAUDE.md#concurrency), [Tables](../../backend/crates/inventory/CLAUDE.md#tables) · **Production rules:** Changing what is already in production in [`backend/CLAUDE.md`](../../backend/CLAUDE.md)

## 1. Starting point

- `inventory.stock_balances` (migration `20261121030000`) has `CHECK (quantity >= 0)` (`stock_balances_quantity_check`) and `CHECK (value >= 0)` (`stock_balances_value_check`). The row has no category.
- `inventory.products.category` is set at creation and **cannot change** afterwards (inventory doc, Product: "cannot change after creation"; `update` changes only the name). A product is never moved to another company. So a balance's category is a fixed function of `(company_id, product_id)`.
- Writing a movement already: takes `FOR SHARE` on its products and harvests by id (`LOCK_PRODUCTS`, `LOCK_HARVESTS`), creates any missing balance with quantity 0 in canonical order (`CREATE_BALANCES`), locks every balance it touches with `FOR UPDATE` in canonical order (`LOCK_BALANCES`), then applies the lines sorted by address (`apply`). Decreases use the guarded `DECREASE` (`... AND quantity >= $5`).
- The grain rule (decided 2026-11-23): a `Grain` balance may go below 0 for any owner, except the origin of a `Purchase` transfer; every other category, `Seed` included, never.

## 2. Decision

**Option (b), a trigger, as the database safety net; the rule itself stays in the usecase and the statements.**

1. The quantity `CHECK` is replaced by a `BEFORE INSERT OR UPDATE` row trigger on `inventory.stock_balances` that fires only when `NEW.quantity < 0` and refuses the row unless its product is in category `grain`. It raises SQLSTATE `23514` (`check_violation`) with constraint name `stock_balances_quantity_check`, so a violation looks like the old `CHECK` to every log and error mapper (the kernel maps it, as before, to an internal error: it is a bug, never a user error).
2. `CHECK (value >= 0)` stays as it is. Grain keeps `value = 0`.
3. The application keeps enforcing the rule first: outside `Grain`, and for a `Purchase` transfer's origin, the guarded `DECREASE` (no row affected = `insufficient_stock`); every other grain decrease runs without a guard (section 5).
4. One new partial index for negative balances (section 6).

**No existing row is updated, inserted, or deleted.** No column is added, so there is no backfill. The constraint set is only widened: every row and write that the old `CHECK` accepted is still accepted, and the only newly accepted rows are grain rows below 0. This matches N13 and AC-17, and needs no narrowing approval.

### Why the trigger

- It reads the **source of truth** (`products.category`), which is immutable, so there is nothing to keep in sync and nothing to backfill.
- Its cost is paid only by writes that produce a negative quantity (the `WHEN` clause is evaluated without calling the function): one primary-key lookup on `products`, a row the movement already holds `FOR SHARE`. Writes of non-negative quantities, which are nearly all of them, pay nothing.
- It keeps the safety net the inventory doc asks for ("a check that the quantity is not negative for products outside `Grain`... as a safety net").

## 3. Rejected options

| Option | Why not |
|---|---|
| (a) Copy the category (or an `allows_negative` flag) onto `stock_balances`, plus `CHECK (quantity >= 0 OR is_grain)` | Needs a backfill `UPDATE` of every existing grain row (otherwise existing grain balances stay guarded and AC-1 fails on them), i.e. it rewrites production rows. A redundant column can also disagree with the product; making the database prove it agrees needs a composite foreign key to `products (company_id, id, category)`, which needs a new unique index on `products`, and adding a unique index over existing rows is on the list of changes that need the user's approval. The category never changes, so the sync problem is theoretical, but the backfill and the extra unique index are real costs for no gain over (b). A variant that sets the flag lazily on the next grain write avoids the backfill but leaves a column whose value means "touched since the release", and trusts the application to set it right, which is exactly what a safety net must not do. |
| (c) Drop the quantity `CHECK` and rely on the usecase and the guarded statements only | Simplest, and functionally correct today, but it removes the only database guarantee that an item (diesel, seed, fertilizer) never goes negative. An unguarded statement written by mistake for an item would corrupt the count and the average cost silently. The inventory doc keeps that safety net on purpose. |
| `CHECK` calling a function that reads `products` (declared `IMMUTABLE`) | Postgres forbids subqueries in `CHECK`; hiding one in a function that lies about being `IMMUTABLE` is unsupported: it is not rechecked, and `pg_dump`/restore can load rows before `products` and fail. |
| Constraint trigger (`AFTER ... DEFERRABLE`) | No benefit here: the check needs nothing written later in the transaction, and a `BEFORE` trigger fails before the tuple is written. |

## 4. Migration steps

Two new migrations in the `inventory` block (`20261121030000`–`20261121035900`; take the next free minutes, below assumed `030100` and `030200`; if another branch has taken them, use the next free ones, keeping this order).

### 4.1 `20261121030100_stock_balances_negative_grain` (in a transaction)

```sql
SET LOCAL lock_timeout = '5s';

LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE;

CREATE FUNCTION inventory.stock_balances_quantity_guard() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM inventory.products p
    WHERE p.company_id = NEW.company_id AND p.id = NEW.product_id AND p.category = 'grain'
  ) THEN
    RAISE EXCEPTION 'stock balance below zero for a product outside grain'
      USING ERRCODE = 'check_violation',
            CONSTRAINT = 'stock_balances_quantity_check',
            SCHEMA = 'inventory',
            TABLE = 'stock_balances';
  END IF;
  RETURN NEW;
END
$$;

CREATE TRIGGER stock_balances_quantity_guard
BEFORE INSERT OR UPDATE ON inventory.stock_balances
FOR EACH ROW
WHEN (NEW.quantity < 0)
EXECUTE FUNCTION inventory.stock_balances_quantity_guard();

ALTER TABLE inventory.stock_balances DROP CONSTRAINT stock_balances_quantity_check;
```

- Lock: the explicit `ACCESS EXCLUSIVE` is taken first so the transaction never upgrades a weaker lock (no upgrade deadlock with a movement in flight). Everything after it is catalog-only: no table scan, no rewrite, no row touched. It is held for milliseconds; `lock_timeout = '5s'` makes the startup fail instead of queueing behind a long transaction, and a retry of the startup applies it.
- The trigger is created before the `CHECK` is dropped, inside one transaction, so there is no instant without a guard.
- The migration copies or reshapes no data, so no migration test in `backend/tests/migrations/` is required (section 8 lists the tests to write).

Down file (development only; production rolls forward):

```sql
SET LOCAL lock_timeout = '5s';
LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE;
ALTER TABLE inventory.stock_balances
  ADD CONSTRAINT stock_balances_quantity_check CHECK (quantity >= 0) NOT VALID;
DROP TRIGGER stock_balances_quantity_guard ON inventory.stock_balances;
DROP FUNCTION inventory.stock_balances_quantity_guard();
```

(`NOT VALID` so the down file works on a development database that already holds negative grain balances.)

### 4.2 `20261121030200_stock_balances_negative_idx` (no transaction)

```sql
-- no-transaction
CREATE INDEX CONCURRENTLY stock_balances_negative_idx ON inventory.stock_balances (company_id, product_id) WHERE quantity < 0
```

Down file:

```sql
-- no-transaction
DROP INDEX CONCURRENTLY IF EXISTS inventory.stock_balances_negative_idx
```

`stock_balances` is not on the doc's list of large tables, but every movement writes it, so the index is built `CONCURRENTLY` (no write blocking) following the `-- no-transaction`, single-statement rule of `backend/CLAUDE.md`.

## 5. Statements

### 5.1 Which statement each line uses

| Line | Statement |
|---|---|
| any increase | `INCREASE` (unchanged) |
| decrease of a product outside `Grain` | `DECREASE`, guarded (unchanged); no row = `insufficient_stock` |
| decrease that is the origin of a `Purchase` transfer (grain) | `DECREASE`, guarded (unchanged); no row = `insufficient_stock` (N5) |
| any other grain decrease (exit, loss, adjustment decrease, transfer origin of purpose `Sale` or `Correction` or between companies, reversal lines, outbound ticket) | `GRAIN_DECREASE`, unguarded |

The repository already knows which products are grain (`lock_references` returns their ids from `LOCK_PRODUCTS`) and knows the movement's origin, so `apply` can choose per line.

### 5.2 `GRAIN_DECREASE`

The row always exists and is already locked when `apply` runs (`CREATE_BALANCES` + `LOCK_BALANCES`), so the plain upsert is enough and is the same statement as `INCREASE`, with the negative quantity and cost 0:

```sql
INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value)
VALUES ($1, $2, $3, $4, $5, 0)               -- $5 < 0
ON CONFLICT ON CONSTRAINT stock_balances_key DO UPDATE
SET quantity = stock_balances.quantity + EXCLUDED.quantity,
    value = stock_balances.value + EXCLUDED.value
```

Backend may simply call `INCREASE` with the signed quantity and cost 0 for these lines. Grain `value` is always 0 and stays 0. The upsert (not a bare `UPDATE`) keeps it correct even for a path that skipped `CREATE_BALANCES`: the missing row is inserted negative, and the trigger accepts it because the product is grain.

Trigger behaviour on the upsert: the `BEFORE INSERT` trigger fires on the proposed row (quantity `$5 < 0`, grain: accepted), then, on conflict, the `BEFORE UPDATE` trigger fires on the resulting row only if the new quantity is below 0. For an item, nothing in the application produces a negative row, so the trigger never fires on the normal path.

### 5.3 Guarded `DECREASE` (unchanged)

```sql
UPDATE inventory.stock_balances
SET quantity = quantity - $5,
    value = CASE WHEN quantity = $5 THEN 0 ELSE GREATEST(value - $6, 0) END
WHERE company_id = $1 AND product_id = $2
  AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4
  AND quantity >= $5
```

A `Purchase` origin on a balance that is already negative fails the guard (no row) and is `insufficient_stock`, as AC-13 asks.

### 5.4 Reads

- `negative=true` in `GET /stock-balances`: add `AND ($n::BOOLEAN IS NOT TRUE OR b.quantity < 0)` to `stock_balance_filter!`. The default filter stays `b.quantity <> 0`, so negatives are listed by default (AC-11).
- `partners_owing` in `SummarizeStockUseCase`, per grain product, in the same pass as the net sums:

```sql
SELECT b.product_id,
       sum(b.quantity)                                            AS total,
       coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NULL), 0)      AS own,
       coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL), 0)  AS partners,
       coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity < 0), 0) AS partners_owing
FROM inventory.stock_balances b
JOIN inventory.products p ON p.company_id = b.company_id AND p.id = b.product_id
LEFT JOIN inventory.harvests h ON h.id = b.harvest_id
WHERE b.company_id = $1 AND p.category = 'grain'
  AND p.deleted_at IS NULL AND h.deleted_at IS NULL
GROUP BY b.product_id
HAVING bool_or(b.quantity <> 0)
```

  `sum(bigint)` returns `numeric`; decode as `i64` with an explicit `::BIGINT` cast (grams of a company fit in `i64`).
- Unchanged and already right for negatives: `owner_has_stock` (`quantity <> 0`, N12), product and harvest `HAS_STOCK` (`quantity <> 0`: a negative grain balance blocks removing the product or the harvest, as a positive one does).

## 6. Indexes

| Query | Index |
|---|---|
| `GET /stock-balances?negative=true` (company, optionally product) | new partial `stock_balances_negative_idx (company_id, product_id) WHERE quantity < 0`: holds only negative rows, so it stays tiny and the "Saldos negativos" list reads only them |
| `partners_owing` and the summary's net sums | the existing unique `stock_balances_key (company_id, product_id, owner_id, harvest_id)` already gives the company's rows grouped by product; the partial index serves a separate `partners_owing` query if backend prefers one |
| everything else | unchanged |

Write cost of the partial index: only updates that move a row into or out of negative touch it (and those updates are not HOT). Negligible.

## 7. Lock order

- Unchanged canonical order: products and harvests `FOR SHARE` by id, then balances `(company_id, product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST)`: `CREATE_BALANCES` (zero rows, in that order), `LOCK_BALANCES` (`FOR UPDATE`, in that order), then `apply` in that order. The unguarded grain upsert runs inside `apply`, on a row already locked by the same transaction, so it adds **no new lock and no new order**.
- The trigger reads `products` without a lock of its own; the movement already holds the product `FOR SHARE`, and the category is immutable, so the read can't race.
- Outbound ticket (N4): `LOCK_CANDIDATE_HARVESTS` (`FOR SHARE`, by id), then `LOCK_CANDIDATE_BALANCES` (`FOR UPDATE`, canonical), then the choice: a harvest with enough, else the fallback (the most recent candidate harvest, else sem safra), then the normal `CREATE_BALANCES`/`LOCK_BALANCES`/`apply` for the chosen address. The fallback needs no extra read: it is the candidate with the latest `starts_on` (or `NULL`), already known from `LOCK_CANDIDATE_HARVESTS`.
- Accepted residual risk: when the fallback balance does not exist yet, `CREATE_BALANCES` inserts it after the other candidate balances of the same owner and product are locked. If, at that same instant, another transaction is inserting that very same new row while waiting on one of those locked rows (a two-line movement of the same product and owner, e.g. a `Correction` transfer between harvests), Postgres detects the deadlock within `deadlock_timeout` and aborts one of the two (SQLSTATE `40P01`), rolling back its whole movement. A ticket event is redelivered by the outbox and retried; a manual request gets an error and can be resent. Nothing is written half. Pre-creating zero rows for every candidate to avoid this would leave zero balances behind for every producer and harvest; not worth it for this window.

## 8. Notes for backend-dev

1. Write the two migrations of section 4 exactly (names, `lock_timeout`, explicit lock, trigger before the drop; the index alone in a `-- no-transaction` file without `SET` or `IF NOT EXISTS`).
2. In `apply` (`movement_repository.rs`), choose per line: guarded `DECREASE` for items and for a `Purchase` transfer's origin line; `INCREASE` with the signed quantity and cost 0 for every other grain decrease. Only the guarded path can report `insufficient_stock`.
3. In `choose_harvest`, when `pick_harvest` finds no harvest with enough and the product is grain, assign the fallback of section 7 instead of failing; items keep failing with `insufficient_stock`.
4. The pricing step (`advance` and the cost computation) must not compute an average cost over a negative or zero grain quantity; grain cost is 0 anyway, so skip it for grain lines.
5. Add `negative` to `StockBalanceFilter` and to `stock_balance_filter!` (section 5.4); add `partners_owing` to the summary.
6. Do not add a category column, do not run any `UPDATE` on existing rows, and do not touch `stock_balances_value_check`.
7. Update the inventory doc in the same change: in Tables, replace "how the database knows a balance is grain ... is the Database Architect's choice" with "a `BEFORE INSERT OR UPDATE` trigger (`stock_balances_quantity_guard`) refuses a quantity below 0 unless the product is `Grain`, raising `23514` with constraint name `stock_balances_quantity_check`; see `docs/architecture/negative-grain-balance-db.md`"; and in Concurrency, the safety-net bullet to name that trigger.
8. Tests (repository level, `#[sqlx::test]`): a raw `UPDATE` setting an item balance below 0 fails with `23514` and constraint `stock_balances_quantity_check`; a raw insert or update of a grain balance below 0 succeeds; a grain exit beyond the balance leaves the row negative with `value = 0`; a `Purchase` transfer against a short or negative balance is `insufficient_stock` and writes nothing; the `negative=true` filter and `partners_owing` with mixed positive and negative rows; after the migrations on a database with existing balances, every row's `quantity` and `value` is unchanged.
