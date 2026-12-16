# ADR 0051: Fractional quantities for unit products (#144)

**Status:** **proposed (2026-12-17, America/Sao_Paulo)**, Software Architect. Database Architect: approved with required changes on `b7cb9376` (S1, M-U1, M1–M3), folded in this revision; D2 (A) confirmed by the DBA, and the user decides (A) or (B) as Q-15 (frac). Track **Full** (stock valuation, a migration, an owner-only write, the assistant). Reviews needed: Database Architect (D1, D4.3, D10), QA [Security] (D4 owner gate, D10 read-only SQL), Code Reviewer on each slice.
**Spec:** [fractional-unit-quantities](../product/features/fractional-unit-quantities.md) (#144, `agent/po-fraction` `85efbe16`: AC-1..AC-20, Q-0, Q-12..Q-14 (frac) open).
**User decisions (2026-12-17):** Q-1 (b) new unit in thousandths, nothing rescaled; Q-3 (b) any "un" product, whole or fractional at creation, not changeable once it has movements, then only by migration; Q-4 (c) "un" on screens, "Unidade (aceita decimais)" in the product form, never "sc"; Q-5 (a) up to 3 decimals, no trailing zeros; Q-6 manual pair of adjustments, owner only, a tool later only if the count shows many products; Q-7 (a) the new product keeps the name, the old one becomes "{nome} (unidade inteira)", deactivated for new entries once zeroed; Q-8 integrations and the assistant still create whole "un" products; Q-9 fractional doses; Q-10 (a) existing applications stay.
**Provisional:** everything about the API's representation of a fractional quantity (D5) until **Q-0 (frac)**, the cut-off end of the user's request, is answered.
**Answers here, for the user to decide:** Q-12, Q-13, Q-14 (frac) (D3, D4.6, D4.1), and a reading of Q-3 (D2).

## Context

Facts on `origin/main` (`ccb3a3d4`) and the branch base (`agent/po-fraction`), verified in the code:

1. `MeasurementUnit` is a fixed enum `Kilogram | Liter | Unit` stored as text, and `smallest_units()` returns 1 000 for kg and L and **1 for `Unit`** (`backend/crates/inventory/src/enterprise/value_objects/product/measurement_unit.rs:1-20`).
2. The database keeps it by an inline, unnamed column `CHECK (unit IN ('kilogram', 'liter', 'unit'))` on `inventory.products.unit` (`backend/crates/inventory/migrations/20261015103029_create_inventory_tables.up.sql:12`); Postgres names it `products_unit_check`.
3. Which units a category allows is `ProductCategory::allows` (`backend/crates/inventory/src/enterprise/value_objects/product/category.rs:162-171`): grain kg only, seed kg or `Unit`, a fuel its fixed unit or any (`FuelType::Other`), every other category any.
4. The inventory export writes quantities with `CsvField::quantity(value, decimals)`, 3 decimals for kg and L, **0 for `Unit`** (`backend/crates/inventory/src/infra/database/export/mod.rs:394-399`); its average cost uses `smallest_units()` (`:409-416`); its unit label maps `Unit => "un"` (`backend/crates/inventory/src/infra/database/export/labels.rs:52-58`).
5. The assistant formats a quantity by matching the unit text: `"kilogram"`, `"liter"`, and `_ => … " un"` whole (`backend/mcp/src/stock.rs:117-133`). A fractional product falling in `_` would print **1 000 times** its real count ("4.570 un" for 4,57). `generic.rs:532` and `:584` pass the API's `unit` to it.
6. The frontend keys display and input by the **symbol**: `UNIT_DECIMALS.un = 0`, `SMALLEST_PER_UNIT.un = 1` (`frontend/src/lib/units.ts:25-41`), `ProductUnit = "kilogram" | "liter" | "unit"` with `PRODUCT_UNIT_SYMBOLS` (`:191-205`), `SMALLEST_PER_PRODUCT_UNIT` (`:207-211`) for `costPerUnit`, `DOSE_UNITS.unit = ["un"]` (`:279-285`); `ANY_UNIT` in `frontend/src/lib/product-categories.ts:19` and the seed row at `:244`. `finance` keeps its own copy, `SMALLEST_PER_UNIT.un = 1` (`frontend/src/features/finance/lib/unit-cost.ts:3-8`). Since the fractional unit also reads "un" (Q-4), a symbol-keyed table can't tell the two apart.
7. `farming` is unit-agnostic: `dose_per_area` and `quantity` are plain `i64` checked only `> 0` (`backend/crates/farming/src/enterprise/entities/application.rs:216-224`), `dose_per_pump` is `round(dose × area_per_pump / dose_area_unit.m²)` in `i128` (`:379-386`); the product's unit is passed through as `product_unit` (`backend/crates/farming/src/infra/http/application.rs:243`). Its export writes `dose_per_area` and `quantity` as raw integers (`backend/crates/farming/src/infra/database/export.rs:297-311`).
8. `finance` input purchases store the raw `quantity` (`backend/crates/finance/src/enterprise/entities/input_purchase.rs:18-33`) and pass the product's unit through (`backend/crates/finance/src/application/usecases/input_purchase/get.rs:100`). Its export writes the raw integer under the header `Quantidade (g, mL ou un)` (`backend/crates/finance/src/infra/database/export/mod.rs:1352-1386`).
9. Valuation is scale-free: a negative line takes `round(value × moved / quantity)` in SQL `numeric` (`backend/crates/inventory/src/infra/database/movement_repository.rs:162`, `:223`), a balance reaching 0 takes all its value; the shown average is `round(value × smallest_units / quantity)` in `i128` (`backend/crates/inventory/src/enterprise/entities/stock_balance.rs:72-79`).
10. The ledger is append-only by rule: "Movements are never edited or deleted" (`backend/crates/inventory/docs/movements.md:5`); a migration never changes a quantity's meaning ([production-data](../../backend/docs/production-data.md), rule at line 12).
11. The OpenAPI enum of a balance's unit is `shared_kernel::http::ErrorBalanceUnit` (`backend/crates/shared_kernel/src/http.rs:50-59`), and the movement answer's `negative_balances` entries carry no `unit` (`backend/crates/inventory/src/infra/http/movement.rs:255-265`).
12. A removed product refuses every new manual movement, ticket, purchase, harvest surplus and field application, and is missing from `find_products`, so no module can pick it for a new record; it still gets an input purchase's entry registered before its removal and any reversal (`backend/crates/inventory/docs/integration.md:81`, `docs/tickets-and-purchases.md:32`, `:60`). Removal is blocked while any balance is not zero (`product_has_stock`).
13. Inventory migrations are per module (`inventory._sqlx_migrations`). The latest on any open branch is `20261216100500_add_grain_debt_actions_reference_pair` on `origin/agent/g1` (and `origin/agent/qa-g1`); `origin/agent/int-r2` ends at `20261215100200`; `main` at `20261104100000`. `g1`'s `20261216100100_widen_movement_origins` rewrites `movements_origin_check` and `movements_origin_kind_check` by content.

## Decisions

### D1. The unit: `MeasurementUnit::FractionalUnit`, stored `fractional_unit`, 1 000 per unit

**Confirmed** as the PO proposed. `FractionalUnit` says what differs from `Unit` (fractions allowed); the scale is an implementation fact kept in `smallest_units()`, not in the name.

| | `Unit` | `FractionalUnit` |
|---|---|---|
| Stored text | `unit` | `fractional_unit` |
| `smallest_units()` | 1 | 1 000 |
| Max decimals typed and shown | 0 | 3 |
| Screen symbol | un | un |
| Product form label | un | Unidade (aceita decimais) |
| Export label (`labels::unit`) | un | un |
| `ProductCategory::allows` | as today | exactly where `Unit` is allowed: `Seed`, and every category with "any"; never `Grain`; a fuel only when its unit is not fixed (`FuelType::Other`) |

- Every exhaustive `match` on `MeasurementUnit` gets the new arm (the compiler finds them: `measurement_unit.rs`, `export/mod.rs:396`, `export/labels.rs:53`, `sub_items.rs:519` (test), `product_repository.rs:338` (test)). No `_ =>` arm is added anywhere.
- `shared_kernel::http::ErrorBalanceUnit` gains `FractionalUnit` (renamed `fractional_unit`); the `example = "liter"` schemas are unchanged.

**Migration `M-U1`** (slice U1), `backend/crates/inventory/migrations/20261217100000_add_fractional_unit.{up,down}.sql`. The version is after every inventory migration on open branches (fact 13); whoever integrates after `g1` keeps it last. Additive, widened by content as `g1` does:

```sql
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  before CONSTANT text :=
    $t$CHECK ((unit = ANY (ARRAY['kilogram'::text, 'liter'::text, 'unit'::text])))$t$;
  after CONSTANT text :=
    $t$CHECK ((unit = ANY (ARRAY['kilogram'::text, 'liter'::text, 'unit'::text, 'fractional_unit'::text])))$t$;  -- both texts checked on postgres:16
  live text;
BEGIN
  SELECT pg_get_constraintdef(oid) INTO live FROM pg_constraint
  WHERE conrelid = 'inventory.products'::regclass AND conname = 'products_unit_check';
  live := regexp_replace(live, ' NOT VALID$', '');
  IF live IS DISTINCT FROM before AND live IS DISTINCT FROM after THEN
    RAISE EXCEPTION 'inventory.products_unit_check is not in a known shape: %', live;
  END IF;
END $$;

ALTER TABLE inventory.products
  DROP CONSTRAINT products_unit_check,
  ADD CONSTRAINT products_unit_check
    CHECK (unit IN ('kilogram', 'liter', 'unit', 'fractional_unit'));
```

- The live text is compared with ` NOT VALID` stripped, so a constraint left unvalidated by a hand fix still matches its shape (DBA, `b7cb9376`).
- It only widens: every existing row passes, so no `NOT VALID`/`VALIDATE` step is needed (the table is small and the check is a scan of `products`, not of the ledger). It rewrites no row.
- The down narrows: it first raises when any row has `fractional_unit` (`DO` block, as [production-data](../../backend/docs/production-data.md) line 10 requires), then restores the 3-value check by the same content guard. Production never runs it.
- Test (U1, `backend-qa`): the migration from both known shapes (`before` and an already-widened one) succeeds; an unknown shape fails and changes nothing; down with a `fractional_unit` row fails.

### D2. Whole or fractional lives in the unit itself; changing it

The choice "whole vs fractional" is **the product's `unit`** (`unit` or `fractional_unit`), not a separate flag: every reader of a quantity already reads the unit next to it (fact 4, 5, 8, 11), and a flag beside the unit would be a second place to forget.

Q-3 says the choice "cannot change once the product has movements". The PO wrote it into the module docs as "`Unit` ↔ `FractionalUnit` may change while the product is in no movement line" (AC-4, `product_unit_locked`), which loosens today's "unit never changes after creation". **That loosening is not safe as written:** "no movement line" is not "no quantity stored". An input purchase item (`finance`), an application item awaiting stock (`farming`, `Requested`) or their events in the outbox hold a raw integer typed in the old scale with no movement line yet. Changing `unit` → `fractional_unit` in that window makes the later entry land 1 000 times smaller, silently.

| Option | What it costs | Risk |
|---|---|---|
| **(A) Keep the unit fixed after creation (recommended).** A product created in the wrong mode with nothing on it is removed (or purged, owner) and created again. | None: no code, no new error. AC-4 and `product_unit_locked` are dropped; the PO reverts the two lines in `products-and-harvests.md`. | None. Satisfies the user's condition (no change once it has movements) strictly. |
| (B) Loosen, guarded. Allowed only between `unit` and `fractional_unit`, under the product row's `FOR UPDATE`, when the product is in no `inventory.movement_lines` row **and** in no `finance.input_purchase_items` and no `farming.application_items` row (two new ports in `inventory`, `ProductUsage`, implemented by `finance` and `farming` public queries), **and** `InputPurchaseRegistered` and `FieldApplicationStockRequested` carry each item's `unit` as read at registration, so `inventory` fails the entry (input purchase) or rejects it (`invalid`, application) on a mismatch instead of reinterpreting it. | Size M across 3 modules and 2 event contracts; a shared-kernel change (events). | Low once built; the cross-module window is closed only by the unit snapshot in the events. |

**Recommendation: (A).** It gives the user exactly what (B) gives in practice (fix a wrong choice before use) with no new failure mode. If the user wants the change on a product with no movements anyway, build (B) completely, never the movement-line check alone. **Maestro: confirm with the user** (it reverses a line the PO already wrote).

#### D2.1 The `unit_locked` flag for the product form (designer, `agent/ux-fraction`)

The product answer gains a read-only **`unit_locked: bool`**, so the form shows the locked state before the user tries. Named after what the form needs (can the unit change?), not after one of its causes, so it stays right whichever option the user picks.

- **Where:** `GET /products/{id}` and the answers of `POST /products` and `PATCH /products/{id}` (`ProductData`, `required = true`). Not in `GET /products` (the list): the form opens one product, and a per-row check would cost a query per page for nothing. If a later screen needs it in the list, it is added there as one batched `EXISTS`.
- **Computed, never stored:**
  - Under (A): `true` for every product (the unit never changes). The form shows the unit read-only always; the field costs one constant.
  - Under (B): `true` when the unit is `kilogram` or `liter`, or the product is removed, or `EXISTS (SELECT 1 FROM inventory.movement_lines WHERE company_id = $1 AND product_id = $2)` (served by the `(company_id, product_id)` index), or `ProductUsage` (D2 (B)) says a `finance` input purchase item or a `farming` application item names it; `false` otherwise. It is a hint read without locks: the `PATCH` repeats every check under the product row's `FOR UPDATE`.
- **Backstop:** `PATCH` with `unit` on a locked product answers `product_unit_locked`. Status: **422**, as the PO wrote and as every rule refusal of a product (`product_has_stock` is 422); 409 is kept for version and contention conflicts in this module. The designer's screens should read 422.
- Under (A) the `PATCH` keeps refusing `unit` as today (400 `bad_request`, unknown field) and `product_unit_locked` is not added; the flag alone tells the form.

### D3. "Deactivated for new entries" is today's removal (Q-12 (frac): (a) + (d))

Today's removal already does what Q-7 needs, with one gap, which D4 closes:

- Blocked while any balance of the product is not zero (`product_has_stock`), so "once zeroed" is enforced by the database lock path that exists (`integration.md:81`).
- After it, the product is gone from every list and from `find_products`: no new manual movement, input purchase, ticket, purchase, harvest surplus, or application can name it.
- It still receives what was already in flight: the entry of an input purchase registered before, and every reversal (an application cancelled later returns the whole sacos it took). Those land as a balance on the removed product, which the balances screen already shows with its name.
- **The gap:** a manual movement can't name a removed product, so that late balance could not be migrated. D4.4 lets the migration pair take its decrease from a removed product. Then the owner repeats the pair for the late balance.

| Option | What it costs | What it gives |
|---|---|---|
| **(a) Today's removal + (d) the owner removes (recommended)** | Nothing new beyond D4.4 (one rule in the pair). | Zeroed old product leaves every choice list; late returns are migrated by the same pair. |
| (b) A new "Desativado" state refusing every entry, returns included | Additive column `inventory.products.deactivated_at TIMESTAMPTZ NULL` (migration `20261217100200`), a new refusal in reversals, input purchase entries and `farming`'s cancel (`application_product_deactivated`), the event contracts for it, new screens and texts. Size M–L, 3 modules. A refused input purchase entry has no rejection event today (it fails and retries for good), so a deactivated product would leave a purchase without its stock: a new failure for finance to handle. | The old product truly stays at 0; the cost of a cancelled application has nowhere to return (the user must accept that the cancel is blocked). |
| (c) Automatic at zero after a migration pair | Needs (b)'s state or an automatic removal inside the pair; removes a product the owner may still need to look at; surprising. | Nothing the owner can't do with one click. |

### D4. The migration pair (Q-6, Q-14 (frac) (a), Q-13 (frac))

#### D4.1 How a migration adjustment is recognised: its own origin (Q-14 (a))

**Recommendation: (a)**, in the form the ledger already uses to say where a movement comes from: a new **`MovementOrigin::UnitMigration(migration_id)`**, stored `origin = 'unit_migration'`, `origin_id` = one id shared by every movement of the pair, `kind = 'adjustment'`. Only the route of D4.2 writes it, and that route is owner-only.

| Option | What it costs | Effect on others |
|---|---|---|
| **(a) Own origin + own route** | One movements `CHECK` widening (D4.3), one usecase and route, its audit; the pair's value carried by the server (no typed cost). Size M, `inventory` only. | None: ordinary adjustments keep `owner or movement:create`. |
| (a′) A field on the ordinary adjustment (`unit_migration: { counterpart_product_id }`) | Same CHECK work plus a conditional permission inside `POST /movements` and the batch, two separate requests for the two halves (not atomic unless batched), the cost still typed. | Complicates the hottest write path. |
| (b) Every adjustment on a whole `unit` product becomes owner-only | One permission branch. | Takes the ordinary adjustment (inventory count, breakage) away from every member with `movement:create` on parts, EPI, packaging and seeds; can't tell a migration in the ledger afterwards. Rejected. |

#### D4.2 The usecase and route

`MigrateUnitBalancesUseCase`, `POST /products/{id}/unit-migration` (`{id}` = the old product):

```json
{
  "to_product_id": "…",
  "occurred_at": "2026-12-17T10:00:00-03:00",
  "reason": "Migração para unidade com decimais: Semente Soja X",
  "lines": [ { "owner_id": null, "harvest_id": null, "quantity": 11 } ]
}
```

- **Who:** the company's owner only (as `purge`), session users only. An integration key gets 403; the assistant gets the operation as class `closed` in `assistant-operations.txt` (never offered). `forbidden` for anyone else (AC-19).
- **Checks, in order, all before any write:** the old product exists in the company (removed allowed, purged not), unit `unit`; `to_product_id` exists in the company, **not removed**, unit `fractional_unit`, the same `category` and `subcategory`, and not the same product (`invalid` on `to_product_id`, "Escolha um produto do mesmo tipo, em Unidade (aceita decimais)."); 1 to 50 `lines`, no balance key twice; each `quantity` > 0 and `quantity × 1000` fits `i64` (`invalid` on `lines.<n>.quantity`); `reason` required (as for every adjustment).
- **The write, one transaction:** lock both products (`FOR SHARE`, id order) and each old balance (`FOR UPDATE`, balance-key order), as the movement repository does. For each line, the locked old balance (company, old product, owner, harvest) must equal `quantity` exactly; otherwise 409 `balance_changed` ("O saldo mudou desde que você abriu a tela. Confira e tente de novo.") with `error.index`, nothing written. A balance at or below 0 can't be a line (`invalid`). Then per line two movements, both `kind = adjustment`, origin `UnitMigration(migration_id)`, `occurred_at` and `reason` from the request, no `used_in_harvest_id`:
  1. decrease of the old balance by `quantity`; it reaches 0 and so takes **its whole value** as its cost (fact 9, no rounding);
  2. increase of the new balance (same owner and harvest) by `quantity × 1000` with `cost` = exactly the cost line 1 took.
- **Invariant checked in the usecase before commit:** Σ decreases' costs = Σ increases' costs and Σ increases' quantities = 1000 × Σ decreases' quantities; otherwise 500, rolled back (never expected).
- **Answer:** 201 `{ data: { migration_id, movements: [MovementData] } }`.
- **Audit:** one record per movement, as `register` writes, with `after.unit_migration = { migration_id, from_product_id, to_product_id }`.
- **Events:** each movement publishes `MovementRegistered` as any movement; `finance` ignores it (not grain, no input purchase). Adjustments carry no `used_in_harvest_id`, so harvest costs never count them (AC-18).
- **Reversal:** `POST /movements/{id}/reverse` on a `unit_migration` movement is owner-only and reverses **every movement of its `migration_id`** in one transaction (each puts back exactly its quantity and cost, ADR 0032 D4 rules for the own stock and partners), so the pair is never half undone. A member with `movement:create` gets 403.

#### D4.3 Migrations `M-U2` and `M-U3` for the origin (slice U4b, with D4; DBA review of `b7cb9376` folded)

**Precondition:** `g1` (ADR 0046, `20261216100100`..`20261216100500`) is merged **and released** before U4b. `g1`'s own guard accepts only `main`'s 7-origin text, so if U4b ran first `g1` would refuse to start (D9 gate).

**`M-U2`**, `backend/crates/inventory/migrations/20261217100100_add_unit_migration_origin.{up,down}.sql`: widens both CHECKs `NOT VALID`. **`M-U3`**, `20261217100200_validate_unit_migration_origin.{up,down}.sql`: only `VALIDATE CONSTRAINT movements_origin_check` and `… movements_origin_kind_check` (as `g1`'s `20261216100300`), so the full scan of the ledger runs under `SHARE UPDATE EXCLUSIVE` in its own transaction, never under the `ACCESS EXCLUSIVE` that `M-U2`'s `ALTER … DROP/ADD CONSTRAINT` holds. Its down is a no-op (`SELECT 1;`).

**Guard by set, not by one fixed text.** `M-U2` reads each constraint with `pg_get_constraintdef(oid)`, strips a trailing `' NOT VALID'`, and accepts exactly one of the texts below (deparsed by Postgres 16, production's major: the Architect produced every text below with `pg_get_constraintdef` on a scratch `postgres:16` from the migrations' own SQL; `NOT VALID` is printed as a ` NOT VALID` suffix, which is why it is stripped; QA asserts them again on the test database). Any other text raises and changes nothing. The base found (`main` or `g1`) decides what is written back: the origins found plus `unit_migration`, and the kind branches found plus the new branch. A text that already has `unit_migration` is left as it is (re-run safe).

`movements_origin_check`:

| Shape | Deparsed text |
|---|---|
| O7 (`main`) | `CHECK ((origin = ANY (ARRAY['manual'::text, 'ticket'::text, 'purchase'::text, 'input_purchase'::text, 'harvest_closing'::text, 'field_application'::text, 'reversal'::text])))` |
| O7+U | `CHECK ((origin = ANY (ARRAY['manual'::text, 'ticket'::text, 'purchase'::text, 'input_purchase'::text, 'harvest_closing'::text, 'field_application'::text, 'reversal'::text, 'unit_migration'::text])))` |
| O9 (`g1`) | `CHECK ((origin = ANY (ARRAY['manual'::text, 'ticket'::text, 'purchase'::text, 'input_purchase'::text, 'harvest_closing'::text, 'field_application'::text, 'reversal'::text, 'grain_debt'::text, 'ticket_residue'::text])))` |
| O9+U | `CHECK ((origin = ANY (ARRAY['manual'::text, 'ticket'::text, 'purchase'::text, 'input_purchase'::text, 'harvest_closing'::text, 'field_application'::text, 'reversal'::text, 'grain_debt'::text, 'ticket_residue'::text, 'unit_migration'::text])))` |

`movements_origin_kind_check` (K7 is `main`'s, character for character as `g1`'s guard has it):

| Shape | Deparsed text |
|---|---|
| K7 (`main`) | `CHECK ((((origin = 'manual'::text) AND (kind <> 'reversal'::text)) OR ((origin = 'ticket'::text) AND (kind = ANY (ARRAY['entry'::text, 'exit'::text]))) OR ((origin = 'purchase'::text) AND (kind = 'transfer'::text) AND (transfer_purpose = 'purchase'::text)) OR ((origin = 'input_purchase'::text) AND (kind = 'entry'::text)) OR ((origin = 'harvest_closing'::text) AND (kind = 'adjustment'::text)) OR ((origin = 'field_application'::text) AND (kind = 'exit'::text)) OR ((origin = 'reversal'::text) AND (kind = 'reversal'::text))))` |
| K7+U | `CHECK ((((origin = 'manual'::text) AND (kind <> 'reversal'::text)) OR ((origin = 'ticket'::text) AND (kind = ANY (ARRAY['entry'::text, 'exit'::text]))) OR ((origin = 'purchase'::text) AND (kind = 'transfer'::text) AND (transfer_purpose = 'purchase'::text)) OR ((origin = 'input_purchase'::text) AND (kind = 'entry'::text)) OR ((origin = 'harvest_closing'::text) AND (kind = 'adjustment'::text)) OR ((origin = 'field_application'::text) AND (kind = 'exit'::text)) OR ((origin = 'reversal'::text) AND (kind = 'reversal'::text)) OR ((origin = 'unit_migration'::text) AND (kind = 'adjustment'::text))))` |
| K9 (`g1`) | `CHECK ((((origin = 'manual'::text) AND (kind <> 'reversal'::text)) OR ((origin = 'ticket'::text) AND (kind = ANY (ARRAY['entry'::text, 'exit'::text]))) OR ((origin = 'purchase'::text) AND (kind = 'transfer'::text) AND (transfer_purpose = 'purchase'::text)) OR ((origin = 'input_purchase'::text) AND (kind = 'entry'::text)) OR ((origin = 'harvest_closing'::text) AND (kind = 'adjustment'::text)) OR ((origin = 'field_application'::text) AND (kind = 'exit'::text)) OR ((origin = 'reversal'::text) AND (kind = 'reversal'::text)) OR ((origin = 'grain_debt'::text) AND (kind = 'transfer'::text)) OR ((origin = 'ticket_residue'::text) AND (kind = 'entry'::text))))` |
| K9+U | `CHECK ((((origin = 'manual'::text) AND (kind <> 'reversal'::text)) OR ((origin = 'ticket'::text) AND (kind = ANY (ARRAY['entry'::text, 'exit'::text]))) OR ((origin = 'purchase'::text) AND (kind = 'transfer'::text) AND (transfer_purpose = 'purchase'::text)) OR ((origin = 'input_purchase'::text) AND (kind = 'entry'::text)) OR ((origin = 'harvest_closing'::text) AND (kind = 'adjustment'::text)) OR ((origin = 'field_application'::text) AND (kind = 'exit'::text)) OR ((origin = 'reversal'::text) AND (kind = 'reversal'::text)) OR ((origin = 'grain_debt'::text) AND (kind = 'transfer'::text)) OR ((origin = 'ticket_residue'::text) AND (kind = 'entry'::text)) OR ((origin = 'unit_migration'::text) AND (kind = 'adjustment'::text))))` |

The migration spells each of the eight texts out in full as `CONSTANT text` (no string building in the comparison), and the two CHECKs must agree on the base (O7 with K7, O9 with K9), or it raises.

Written back (SQL source; Postgres deparses it to the `+U` shape of the base found):

```sql
-- base g1 (O9/K9); base main is the same without the grain_debt and ticket_residue values and branches
ALTER TABLE inventory.movements
  DROP CONSTRAINT movements_origin_check,
  ADD CONSTRAINT movements_origin_check CHECK (
    origin IN ('manual', 'ticket', 'purchase', 'input_purchase', 'harvest_closing', 'field_application', 'reversal', 'grain_debt', 'ticket_residue', 'unit_migration')
  ) NOT VALID,
  DROP CONSTRAINT movements_origin_kind_check,
  ADD CONSTRAINT movements_origin_kind_check CHECK (
    (origin = 'manual' AND kind <> 'reversal')
    OR (origin = 'ticket' AND kind IN ('entry', 'exit'))
    OR (origin = 'purchase' AND kind = 'transfer' AND transfer_purpose = 'purchase')
    OR (origin = 'input_purchase' AND kind = 'entry')
    OR (origin = 'harvest_closing' AND kind = 'adjustment')
    OR (origin = 'field_application' AND kind = 'exit')
    OR (origin = 'reversal' AND kind = 'reversal')
    OR (origin = 'grain_debt' AND kind = 'transfer')
    OR (origin = 'ticket_residue' AND kind = 'entry')
    OR (origin = 'unit_migration' AND kind = 'adjustment')
  ) NOT VALID;
```

The choice between the two `ALTER`s is made inside the `DO` block (`IF base = 'g1' THEN EXECUTE … ELSE EXECUTE … END IF`, each a fixed literal). `movements_transfer_purpose_check` is not touched.

**Down of `M-U2`:** a `DO` block raises while `EXISTS (SELECT 1 FROM inventory.movements WHERE origin = 'unit_migration')`; then it reads both CHECKs the same way (accepting only O7+U/K7+U or O9+U/K9+U), and re-adds them **without** `unit_migration` and without its branch, keeping every other value and branch of the base found, **validated** (no `NOT VALID`: no row can break the narrower CHECK once the `DO` block passed).

**Tests (U4b, `backend-qa`):** up from O7/K7 and from O9/K9 (both end at the `+U` shape, then `M-U3` validates); up re-run on a `+U` shape changes nothing; an unknown text, or O7 with K9, raises and changes nothing; down with a `unit_migration` row raises; down without one returns to the base found, validated (`convalidated` true).

#### D4.4 The old product may be removed

The decrease of D4.2 may name a **removed** old product (fact 12's gap, D3). Nothing else changes for removed products.

#### D4.5 Valuation is exact

The old balance goes to 0, so its decrease takes the remaining value whole (fact 9); the increase adds exactly that. Value per balance is equal before and after; the average per whole unit is equal up to the half-up rounding of its display (D8): 11 sacos for R$ 4.400,00 → `11000` thousandths, 440000 cents, average 40000 cents per saco, as before.

#### D4.6 Pending application and negative partner balance (Q-13 (frac): (a), warn only)

**Recommendation: (a), a warning on the migration screen, no block in the backend.**

- *An application awaiting stock (`Requested`):* when `inventory` posts it, the old balance is 0 and a field application is never allowed below zero, so it ends `Rejected` (`insufficient_stock`) and the clerk re-registers it with the new product. No data is wrong, only a retry. *`ReversalRequested` or a later cancel:* the sacos return to the old product; the owner migrates them with another pair (D4.4).
- *A partner's negative balance on the old product:* it can't be a line (D4.2), and it keeps the old product from being removed (`product_has_stock`). The partner's balance must first be settled on the old product (a `Correction`, as today).
- **The warning** ("Este produto tem aplicação aguardando o estoque ou saldo negativo de terceiro. A migração deixa isso no produto antigo.") is the frontend's, from routes that exist: `GET /stock-balances?product_id=…&negative=true` and `farming`'s application list filtered by product and `stock_status` (U3 checks that filter exists; if not, it is a small additive `farming` query filter, size S).
- Cost of (b) (block in the backend): a `farming` port in `inventory` (`PendingApplications`), size S–M, for a case that already ends safely.

#### D4.7 What it is not

Not the "conversion tool" of Q-6: it does not create or rename products, nor pick the balances. The owner renames the old product (Q-7, `PATCH /products/{id}` name, today's route), creates the new one, chooses the lines, and later removes the old one. If the production count (D10) shows many products, a later ADR adds a one-click action on top of this same usecase.

### D5. API contract (**provisional until Q-0 (frac)**)

- Quantities of every product stay **integers in the product's smallest unit**; for `fractional_unit` that is thousandths (4,57 sacos = `4570`), the same shape kg already has (grams). No request or response changes type; no decimal string is introduced. This is the reversible choice: if Q-0 asks for decimals, a later additive field (e.g., `quantity_decimal`) can be added without breaking clients.
- **Every response that carries a quantity of a product also carries that product's `unit`** (stored text). Known gap: the `negative_balances` entries of `POST /movements` and `POST /movements/{id}/reverse` (`NegativeBalanceData`, fact 11) gain `unit` (additive). U1's dev audits every response schema with a quantity of a product in `inventory`, `finance` (input purchases), `farming` (applications, plantio costs) and lists any other gap under **Shared changes needed**; each gap gets the same additive field.
- Requests are unchanged: `quantity`, `dose_per_area` are positive integers; for a whole `unit` product nothing changes (integers are already whole), and the API can't reject "decimals" it never receives. AC-6's "4,5701" refusal is the screen's (D7).
- `GET /stock-balances` `average_cost`: cents per **whole** unit for `fractional_unit` (D8).
- Descriptions (`utoipa`, then `openapi.json`): every "(grams, milliliters, or units)" and "smallest unit" text in `inventory`, `finance` and `farming` handlers says "(grams, milliliters, units, or thousandths of a unit for `fractional_unit`)"; `average_cost` "in cents per kilogram, liter, or unit (a whole unit for `fractional_unit`)"; the product `unit` description lists `fractional_unit`. These texts are the assistant's tool descriptions (D6).
- Integrations and the assistant keep creating `unit` products (Q-8); `fractional_unit` is accepted from every caller as any allowed unit.

### D6. Assistant (MCP)

- `stock::quantity(value, unit)` (`backend/mcp/src/stock.rs:117-133`) becomes an **exhaustive** match on the known texts, with no guessing arm:

| `unit` | Output (pt-BR) |
|---|---|
| `kilogram` | as today, 2 decimals half up, "kg" |
| `liter` | as today, 2 decimals half up, "L" |
| `unit` | as today, whole, "un" |
| `fractional_unit` | `value / 1000` with up to 3 decimals, trailing zeros dropped, thousands dot, decimal comma, "un": `4570` → "4,57 un", `11000` → "11 un", `1250125` → "1.250,125 un", `-500` → "-0,5 un" (Q-5 (a), AC-12) |
| anything else (incl. empty) | the raw integer and the stored text: "4570 (unidade não reconhecida: xyz)", never a unit label; a test asserts it |

- The kg/L 2-decimal rule is unchanged (out of scope; not a #144 decision).
- Tool descriptions come from `openapi.json` (D5); `describe_operation` returns them. No MCP-specific description text is added except, in the stock-batch instructions that mention "smallest unit", the same "thousandths for `fractional_unit`" clause.
- The new route of D4.2 is `closed` for the assistant (owner-only, value-moving).
- Tests (U2): the table above, `i64::MIN`/`MAX` for `fractional_unit`, and one stock-batch preview with a `fractional_unit` balance line.

### D7. Frontend tables

Display and input are keyed by the **product unit** (`ProductUnit`), not by the printed symbol, because two units print "un".

| `ProductUnit` | Internal `MeasureUnit` key | Printed symbol | `UNIT_DECIMALS` | Smallest per unit | `DOSE_UNITS` | Form label |
|---|---|---|---|---|---|---|
| `kilogram` | `kg` | kg | 3 | 1 000 | `g`, `kg` | kg |
| `liter` | `L` | L | 3 | 1 000 | `ml`, `L` | L |
| `unit` | `un` | un | 0 | 1 | `un` | un |
| `fractional_unit` | **`un3`** (new) | **un** | **3** | **1 000** | `un3` | Unidade (aceita decimais) |

- `frontend/src/lib/units.ts`: `ProductUnit` and `PRODUCT_UNIT_SYMBOLS` (now to the internal key), `SMALLEST_PER_PRODUCT_UNIT`, `UNIT_DECIMALS`, `SMALLEST_PER_UNIT`, `DOSE_UNITS` gain the row; a new `UNIT_SYMBOL: Record<MeasureUnit, string>` with `un3 → "un"` is what `formatQuantity` prints (today it prints the key). `quantityDecimalsMessage` already gives "Use até 3 casas decimais." for 3 and "Use um número inteiro." for 0 (AC-6, AC-8).
- `frontend/src/lib/product-categories.ts:19` `ANY_UNIT` and the seed row (`:244`) gain `fractional_unit` (the backend still validates, fact 3).
- `frontend/src/features/finance/lib/unit-cost.ts`: **delete its private `SMALLEST_PER_UNIT`** and call `costPerUnit` from `@/lib/units` with the product unit, so the scale lives once. (It is a `finance` file and `units.ts` is shared: the integration task does both.)
- An unknown `unit` from the API never falls back to "un": `productUnitSymbol` returns `null` and the screen shows the raw value with no unit (as today for an unknown unit), plus a test.
- `src/lib/api/schema.ts` is regenerated from `openapi.json`.
- The product form offers "Unidade (aceita decimais)" wherever "un" is offered; the designer updates design system 7.2 ("`un` is a whole number" becomes "whole for `unit`, up to 3 decimals for `fractional_unit`").
- The migration screen (D4) belongs to `inventory`'s product page, owner only (hidden for others; the API refuses anyway), with the D4.6 warning.

### D8. Rounding rules (documented in `inventory/docs/stock-balances.md` by U1)

1. **Stored values never round:** quantities are integers in thousandths; a line's cost is `round(value × moved / quantity)` half up in `numeric` (unchanged); a balance reaching 0 takes all its value; the last exit always leaves value 0. So the costs of a fractional product's exits add up to what entered, exactly (AC-9: 182800 + 257200 = 440000).
2. **Average cost answered:** `round(value × smallest_units / quantity)`, half up, in `i128`, cents **per whole unit** (per saco), `null` for grain and for a balance ≤ 0; `smallest_units` is 1 000 for `fractional_unit`, so the existing formula (fact 9) needs no change (3 sacos, R$ 1.000,00 → 33333 cents). It is shown only; it never values a movement.
3. **Display of a quantity:** exact, never rounded: up to 3 decimals for `fractional_unit`, trailing zeros dropped; a thousandth is the smallest step, so every stored value has an exact decimal form.
4. **Derived quantities (`farming`):** `suggested quantity = round(dose × applied_m² / dose_area_unit.m²)` and `dose_per_pump` likewise, half up, in thousandths (unchanged formulas, fact 7); the user may overwrite the suggestion.
5. **Export:** `quantity(value, 3)` for `fractional_unit` (exact), average cost as rule 2.

### D9. Slices, sizes and gates

Order: U1 first (it adds the value every other slice reads). U2, U3, U4a and U5 start in parallel once U1's contract (D1, D5) is merged to the integration branch; U4b (the pair) after the production count (D10) and the user's answers to Q-12..Q-14. Nothing is released before U1+U2+U3 are all in, because an older MCP or frontend would misread a `fractional_unit` product (fact 5, fact 6).

| Slice | Owner | Scope | Size | Gates |
|---|---|---|---|---|
| **U1 inventory** | `backend-dev`, Owns: `inventory` (+ Integration for `shared_kernel/src/http.rs`, `openapi.json`) | D1 (enum, `allows`, M-U1, export decimals and labels), D2.1 (`unit_locked`; under (B) also the guarded `PATCH`, then size L), D5 (descriptions, `unit` in `negative_balances`, gap audit), D8 docs; tests: AC-9 numbers end to end through input purchase entry and two field application exits, AC-10, AC-13, export AC-15 | M | `backend-qa`, Code Reviewer, Database Architect (M-U1) |
| **U2 MCP** | `backend-dev`, Owns: `mcp` | D6 | S | `backend-qa`, Code Reviewer, QA [Security] (assistant surface) |
| **U3 frontend** | `frontend-dev`, Integration (shared `src/lib/`) then module owners | D7; designer first for 7.2 and the form label | M | `frontend-qa`, Code Reviewer |
| **U4a farming docs and tests** | `backend-dev`, Owns: `farming` | no code change expected (fact 7); docs already updated by the PO; tests: a `fractional_unit` application with dose `110` per alqueire, suggested quantity and `dose_per_pump` in thousandths, posting and cancel returning exact cost; export columns documented as "smallest unit (thousandths for `fractional_unit`)" (contradiction 8 of the spec stays raw integers, consistent with `finance`) | S | `backend-qa`, Code Reviewer |
| **U4b migration pair** | `backend-dev`, Owns: `inventory` | D3, D4 (usecase, route, M-U2 and M-U3, owner-only reverse, audit); frontend screen follows in U3's module owner | M | **Starts only after `g1` is merged and released** (D4.3); `backend-qa`, Code Reviewer, QA [Security] (owner gate, value moving), Database Architect (M-U2, M-U3) |
| **U5 finance export header** | `backend-dev`, Owns: `finance` | `itens_das_compras_de_insumos.csv` header `Quantidade (g, mL ou un)` → `Quantidade (g, mL, un ou milésimos de un)`, values unchanged (raw integers, joined with `estoque/produtos.csv` for the unit); update `INPUT_PURCHASE_ITEMS_HEADER` in tests and `finance/docs/integration.md` | S | `backend-qa`, Code Reviewer |

Integration: QA [Integration & E2E] runs the AC-9 journey (input purchase of 11 sacos → two applications → plantio costs and harvest costs → export) once on the integrated revision, plus the full local verification of the root `CLAUDE.md`.

Deviation from the spec, for the PO: AC-15 asks `itens_das_aplicacoes.csv` for `quantity(value, 3)`. `farming` doesn't know the product's unit when it exports (it stores none), and its other quantity columns are raw; U4a keeps raw integers and documents the scale, as `finance` does. Changing it would need a `ProductCatalog` read per export row; ask the user only if the farm's sheet needs it.

### D10. Production count (Q-2 (frac)), read-only

[`docs/ops/checks/unit-products-count.sql`](../ops/checks/unit-products-count.sql), run by the user (or SRE with the user's authorisation) with `psql -f`. It opens `BEGIN READ ONLY`, sets `statement_timeout = '60s'` and `lock_timeout = '5s'`, stops on the first error (`ON_ERROR_STOP`), and ends with `ROLLBACK`. Output: per company id, the number of products with unit `unit` (not removed / removed), with any movement line, with a non-zero balance, with a negative partner balance, with applications by stock status, with any input purchase item, and with an input purchase awaiting its entry (status `registered` and no `inventory.movements` row with `origin = 'input_purchase'` and `origin_id` = the purchase's id, in the same company: the entry `RegisterInputPurchaseEntriesUseCase` writes, `docs/tickets-and-purchases.md`; served by `movements_origin_idx (origin, origin_id)`); then the product ids (no names) that have movements, with the same awaiting flags. A purchase awaiting its entry holds a whole-unit integer outside the ledger (the D2 risk). No names, no partner ids, no quantities of anyone.

## Consequences

- Nothing stored changes: M-U1 widens a `CHECK`, M-U2 widens two; no row is rewritten, no quantity changes meaning.
- Two scales for "un" live side by side forever; every reader reaches the scale only through `MeasurementUnit` (backend) or `ProductUnit` (frontend), and exhaustive matches catch a forgotten one at compile time. MCP and the frontend must ship with U1.
- The migration is a per-balance owner action with exact value; a late return is migrated again.

## Open (for the user, through the Maestro)

1. **Q-0 (frac):** the end of the request (D5 is provisional).
2. **Q-15 (frac), the Q-3 reading (D2):** keep the unit fixed after creation (A, recommended) or build the guarded change (B). The PO's docs currently say (B) without the guards.
3. **Q-12 (frac):** (a)+(d) recommended (D3).
4. **Q-13 (frac):** (a) warning only, recommended (D4.6).
5. **Q-14 (frac):** (a) recommended, as an own origin and route (D4.1).
6. AC-15 for `itens_das_aplicacoes.csv` (D9, deviation).
7. `product_unit_locked` status: 422 (D2.1), not the 409 in the designer's draft.
