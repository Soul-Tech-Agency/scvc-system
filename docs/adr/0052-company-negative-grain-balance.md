# ADR 0052: The company's own grain stock may go negative, with confirmation (#145)

**Status:** proposed (2026-12-17, Software Architect with Database Architect duties for the `CHECK`). Not built.
**Spec:** [company-negative-grain-balance](../product/features/company-negative-grain-balance.md) (#145, `agent/po-negco` @ `f7f4a018`), AC-1 to AC-18, user decisions Q-1 to Q-4 (negco) of 2026-12-17. AC numbers below are that spec's.
**Module rules (already updated by the PO):** [inventory CLAUDE.md, Stock and owners](../../backend/crates/inventory/CLAUDE.md), [stock-balances.md, Negative balances and Release rollback](../../backend/crates/inventory/docs/stock-balances.md#negative-balances), [movements.md, Errors](../../backend/crates/inventory/docs/movements.md#errors), [finance harvest-position.md](../../backend/crates/finance/docs/harvest-position.md#the-position).
**Amends:** ADR 0013 (D1 "the company's own stock … still refuses", D3 `CHECK`, A3), ADR 0031 (D1 row "company's own stock → `Never`", D2 company `insufficient_stock`, D8 MCP text), ADR 0032 (D4 "Company stock: … flag or not"). Everything else in them stands.
**Supersedes, for manual grain movements:** ADR 0046 (#127, on `agent/int-fiscal`, PR #21, not on `main`) R2.10 "Safety net", R3.4 "Trigger (DBA A)" and the trigger half of migration M-I5. See D7.

## Context

- `stock_policy::negative_policy(movement, number)` (`backend/crates/inventory/src/enterprise/stock_policy.rs:27`) answers `Never` for any line of the company's own stock: `balance_may_go_negative(owner_id)` is `owner_id.is_some()` (`:15`). The policy does not know the product's category.
- The repository (`movement_repository.rs::apply_lines`, `:537`) and the fake (`fakes/movement_repository.rs:186`) call it per line, after `lock_references` has locked the products `FOR SHARE` (`lock_products`, `:429`, which reads only `deleted_at`).
- `StockBalance::restore` (`stock_balance.rs:26`) rejects a negative row without an owner.
- The table's net is `stock_balances_quantity_check CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` (migration `20261104100000`), and `stock_balances_value_check CHECK (value >= 0)`.
- The refusal texts: `register.rs::refusal` gives the producer text for every `NegativeUnconfirmed`; `own_stock_message` maps the company's `insufficient_stock`. `may_confirm` (`register.rs:146`) keeps an integration key's or an assistant connection's flag only on a manual exit; `reverse.rs::honours_confirmation` (`:62`) refuses both.
- Finance: the harvest position sums the company's row into `house_total` only when positive and counts every negative into `owing_total`; the closing's `ClosingSurplus::quantity_of` is `tickets − max(company_stock, 0)`, floored at 0 (`harvest_closing.rs:61`); `close.rs::surplus_event` publishes `HarvestClosed` only when the closing has tickets.
- MCP: `generic.rs::negative_balance_line` returns `None` when `owner_id` is null, so a company line would get the "unread" text and **no flag**; the write would then be refused. `tools.rs:166` says "O estoque da companhia nunca fica negativo."

## D1. The rule: the company's own `Grain` balance takes the partner's policy, capped at `OnConfirmation`

`negative_policy` gains the line's product category as a boolean argument:

```rust
pub fn negative_policy(movement: &Movement, number: usize, grain: bool) -> NegativePolicy
```

1. A line that does not decrease → `Never` (as today).
2. (ADR 0046, when merged: the residue-reversal exception stays explicit and first.)
3. The partner table is computed as today, from kind, origin and purpose.
4. For a line of the company's own stock (`owner_id` `None`):
   - not `grain` → `Never`;
   - `grain` → the partner's answer with `Always` turned into `Never`. `OnConfirmation` stays `OnConfirmation`, `Never` stays `Never`.

`balance_may_go_negative(owner_id)` keeps its meaning (a partner's balance) and stays the gate of the outbound ticket's harvest pick (`post_ticket_stock.rs:260`): company tickets never get the negative pick.

### Policy matrix (origin × owner × grain)

| Line that takes stock | Partner, any product | Company, `Grain` | Company, not `Grain` (inputs, quirera, residues) |
|---|---|---|---|
| ticket `Exit` | `Always` | **`Never`** (refused ticket, sobra técnica; S3 later) | `Never` |
| manual `Exit` | `OnConfirmation` | **`OnConfirmation`** (AC-3; still a `Sale` in `finance`) | `Never` (AC-5) |
| `Transfer` origin, `Purchase` | `Always` | `Never` (no such flow; defensive) | `Never` |
| `Transfer` origin, `Correction`, manual, inside the company | `OnConfirmation` | **`OnConfirmation`** (AC-1; owner or harvest correction, also own → own between harvests or to sem safra) | `Never` |
| `Transfer` origin, `Correction` to another company | `Never` | `Never` (AC-6) | `Never` |
| `Transfer` origin, `Sale` ("Venda"; sócio grain-debt conversion) | `Never` | `Never` (AC-6) | `Never` |
| `Transfer` origin, `grain_debt` action (ADR 0046) | `Never` | `Never` | `Never` |
| manual decrease `Adjustment` | `OnConfirmation` | **`OnConfirmation`** (AC-3) | `Never` |
| `Loss` | `Never` | `Never` | `Never` |
| field application `Exit` | `Never` | `Never` | `Never` |
| `Reversal` of a manual movement (only the increase `Adjustment`'s takes stock) | `OnConfirmation` | **`OnConfirmation`** (AC-4) | `Never` |
| `Reversal` of a ticket, purchase, sale, input purchase | `Never` | `Never` | `Never` |
| `Reversal` of a `ticket_residue` entry (ADR 0046 D7.4) | — | — | `Always` (ADR 0046's own exception; unchanged here) |

- **Grain** is `ProductCategory::Grain` (`Product::is_grain`). Quirera is `animal_feed`, seeds are `seed`: both refuse.
- `OnConfirmation` works exactly as ADR 0031 D1: confirmed → `decrease_below_zero` (value 0, the line's cost 0 for grain); unconfirmed → guarded `decrease`, then the `FOR UPDATE` re-read, `NegativeUnconfirmed(shortfall)` with the locked numbers; nothing written.
- **Where `grain` comes from.** `lock_products` also selects `p.category = 'grain'` under the same `FOR SHARE` lock, so the category cannot change during the transaction; `apply_lines` passes it per line. A product the lock did not find is already refused by `lock_references`. The fake reads `products` (missing → `false`). No usecase reads the category for this: the repository stays the single decision point, and the batch preview (`Confirmation::Assume`) gets the same answer.

### Who may confirm (AC-13, AC-12)

- A session user with `movement:create` (or the owner), the same as for a partner. No new permission.
- **`may_confirm` gains one condition:** an integration key's or an assistant connection's flag on `POST /movements` is not honoured when the movement takes from the **company's own** stock, whatever its kind (`may_confirm(actor, kind, takes_from_company)`). For partners nothing changes (a manual exit keeps today's confirmation). Why: before #145 those callers could never take the company below zero, and AC-12 says the direct flag "keeps not being honoured"; the assistant's only path is the batch preview's token, which shows the numbers first.
- `POST /movements/batch` and its preview: unchanged (session users and assistant connections with the token; closed to integration keys).
- `POST /movements/{id}/reverse`: unchanged (`honours_confirmation` already refuses both).

## D2. Domain and texts

- `StockBalance::restore` accepts `quantity < 0` when `value == 0`, for any owner (it does not know the category; `negative_policy` enforces "only `Grain`"). The remaining refusal (a negative row with value, or a negative value) keeps its error variant; its message "Só o saldo de um parceiro fica negativo." becomes "Um saldo negativo não pode ter valor." (a corrupt row, answered as 500, never shown as a rule). The same change is ADR 0046 R2.10's first bullet: whichever branch lands second keeps one copy.
- `register.rs::refusal`, `NegativeUnconfirmed`: when `shortfall.owner_id` is `None`, the company text (proposed in `movements.md`, Errors; designer drafts, user approves): "O estoque da companhia não tem essa quantidade nesta safra. Se lançar assim, ele fica negativo." (sem safra: the designer's variant). The partner texts are unchanged.
- `insufficient_stock` for the company stays "Saldo insuficiente no estoque da companhia." (non-grain and every `Never` flow).
- Audit (AC-14): unchanged mechanism; `after.negative_balances` carries the company's entries with `owner_id` `null`, and `after.negative_balance_confirmed`.
- Events: none change. `MovementRegistered` is as today (`finance` ignores a `Correction` and a decrease `Adjustment`; a manual `Exit` from the company is a `Sale` to its buyer, as today).

## D3. Database (Database Architect)

Two inventory migrations, after every inventory migration on any branch (the highest today is `20261216100500` on `agent/int-fiscal`):

**`20261217100000_widen_stock_balances_quantity_check.up.sql`**

```sql
SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF (SELECT pg_get_constraintdef(oid) FROM pg_constraint
      WHERE conrelid = 'inventory.stock_balances'::regclass
        AND conname = 'stock_balances_quantity_check')
     IS DISTINCT FROM 'CHECK (((quantity >= 0) OR ((owner_id IS NOT NULL) AND (value = 0))))' THEN
    RAISE EXCEPTION 'stock_balances_quantity_check is not the 20261104100000 form: stop and review';
  END IF;
END
$$;

ALTER TABLE inventory.stock_balances
  DROP CONSTRAINT stock_balances_quantity_check,
  ADD CONSTRAINT stock_balances_quantity_check
    CHECK (quantity >= 0 OR value = 0) NOT VALID;
```

**`20261217100100_validate_stock_balances_quantity_check.up.sql`**

```sql
SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.stock_balances VALIDATE CONSTRAINT stock_balances_quantity_check;
```

- A widening: every row valid under the old form is valid under the new one, no row is rewritten, nothing is dropped or narrowed (no user approval needed under `backend/docs/production-data.md`). The `ALTER … ADD … NOT VALID` holds `ACCESS EXCLUSIVE` only for the catalog change; `VALIDATE` scans under `SHARE UPDATE EXCLUSIVE`, so writes continue (the finance `20261202100300`/`100400` pattern).
- The `DO` guard checks the definition by content, so an unexpected state (another branch already replaced it) fails the release instead of silently replacing it. DevOps confirms the exact `pg_get_constraintdef` text in the pre-deploy check below; the developer asserts it in the migration test.
- `stock_balances_value_check (value >= 0)` stays. "Only `Grain`" for the company is enforced by `negative_policy`, with one repository test per refused case (D6), as ADR 0013 D3 did for partners. **No trigger** (D7).

**Down files**

```sql
-- 20261217100100 down: a validated CHECK stays valid; nothing to undo.
SELECT 1;
```

```sql
-- 20261217100000 down: one-way once the company has a negative balance.
-- Resolve it in the app (an increase adjustment, a purchase, a Correction from a partner), never by SQL.
SET LOCAL lock_timeout = '5s';

LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM inventory.stock_balances WHERE quantity < 0 AND owner_id IS NULL) THEN
    RAISE EXCEPTION 'inventory.stock_balances has negative company balances: resolve them before going back';
  END IF;
END
$$;

ALTER TABLE inventory.stock_balances
  DROP CONSTRAINT stock_balances_quantity_check,
  ADD CONSTRAINT stock_balances_quantity_check
    CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0));
```

**Pre-deploy read-only checks** (DevOps/SRE on production, results to the Maestro; no writes):

```sql
SELECT conname, pg_get_constraintdef(oid) FROM pg_constraint
WHERE conrelid = 'inventory.stock_balances'::regclass AND contype = 'c';
SELECT count(*), count(*) FILTER (WHERE quantity < 0 AND owner_id IS NULL) FROM inventory.stock_balances; -- expect 0 for the second
```

### Rollback

- Before the first negative company balance: code rollback and the down migrations work.
- After it: **roll forward only.** The down refuses; a code-only rollback is unsafe too, because the previous build's `StockBalance::restore` answers a corrupt-row error (500) on any read that restores a negative company row (`GET /stock-balances`, the harvest position's balances). To go back, first cover every negative company balance in the app (`GET /stock-balances?negative=true&company_stock=true` lists them). This goes into the release note (the PO already wrote it in `stock-balances.md`, Release rollback).
- S2 (finance) alone is code only and rolls back freely; a closing that absorbed a negative keeps its adjustment (a movement, history).

## D4. Finance (S2)

**Harvest position (AC-16)**, `harvest_position.rs` (the totals block, `:384-405`), also used by the closing preview and stored closings:

- `house_total` = the house group's positive partner balances **plus the company's balance, signed** (the company row is in the house group). It may be below zero.
- `owing_total` = the sum of the **partners'** negative balances only (`owner_id` set). The company never enters "Devendo".
- `third_party_total` unchanged; `silo_total = house_total + third_party_total + owing_total` unchanged, so it stays the net sum of every balance.
- `company_stock` is the signed balance (already); `uncovered = to_deliver − (company_stock + to_receive)` uses it (already).
- Receiving capacity: no change (the company's grain never counts); a test only.

**Harvest closing (AC-17, AC-18):**

- `ClosingSurplus::quantity_of(tickets, company_stock)` becomes `tickets.saturating_sub(company_stock).max(0)`. With a balance ≥ 0 this is today's value; with a negative balance it adds its absolute value. Price rules unchanged (#113: typed, prefilled with the lousa of the closing date, never 0); `surplus_value` enters `total_result` as today.
- `close.rs::surplus_event`: published when **any product has `surplus.quantity > 0`**, one `HarvestSurplus` per such product, `ticket_ids` possibly empty. Shape unchanged (`HarvestClosed` already has `ticket_ids: Vec<Uuid>`), so events in the outbox and older consumers read it.
- `inventory::RegisterHarvestSurplusUseCase` already accepts an item without tickets; it records the increase `Adjustment` ("Sobra técnica do fechamento da safra …"), which brings the company toward 0. `HarvestSurplusRecorded` with an empty `ticket_ids` → `weighing::RepostSurplusTicketsUseCase` must be a no-op success (test; code change only if it refuses an empty list).
- Reopening: unchanged mechanism. A recorded sobra is carried ("Sobra já lançada") and its adjustment stays, so the next closing sees only a negative left by movements since (AC-18).
- The closing preview's description (OpenAPI) states the new formula (D5).

## D5. API and OpenAPI: descriptions only, no shape change

No request or response field is added or removed, so `frontend/src/lib/api/schema.ts` changes only in comments. `backend/openapi.json` is regenerated by the integration task from these `utoipa` texts:

| Route / schema | Today | Becomes |
|---|---|---|
| `POST /movements` 422 | "`insufficient_stock`: the company's own stock, with or without the flag, …; … a decrease of a partner's balance beyond it without `confirm_negative_balance`" | "`insufficient_stock`: the company's own stock of a product outside `Grain`, any flow that never goes below zero (a ticket, a loss, a `sale` origin, a transfer to another company, …), with or without the flag; `negative_balance_unconfirmed`: an exit, a correction, or a decrease of a partner's balance, or of the company's own `Grain` balance, beyond it without `confirm_negative_balance: true`" |
| `RegisterMovementBody.confirm_negative_balance` | partner wording | "… a partner's balance, or the company's own balance of a `Grain` product … Not honoured for an integration key or an assistant connection on a `correction`, a decrease, or any movement that takes from the company's own stock" |
| `POST /movements/batch`, `/batch/preview` 422 | "`insufficient_stock` … (the company's stock and the other flows that never go below zero)" | "(the company's stock outside `Grain` and the flows that never go below zero)" |
| `POST /movements/{id}/reverse` 422 and `ReverseMovementBody.confirm_negative_balance` | "Ignored for the company's own stock (never below zero)" | "a manual reversal taking a partner's balance, or the company's own `Grain` balance, below zero …; ignored for the company's stock outside `Grain`" |
| `GET /stock-balances` `negative`, `company_stock` | (`company_stock=true&negative=true` described as empty where it is) | "`negative=true` includes the company's own `Grain` balances below zero; with `company_stock=true` only those" |
| `GET /finance/reports/harvest-position` 200 | "`house_total` and `third_party_total` sum only the positive balances …, `owing_total` sums the negative ones" | "`house_total` sums the house group's positive partner balances plus the company's balance, which may be negative; `third_party_total` the third parties' positive ones; `owing_total` the partners' negative ones (never the company's); `silo_total` the net sum" |
| closing preview / `POST` closing | "`surplus_quantity` = the tickets' final weight minus the company's own balance" | "… minus the company's own balance (a negative balance adds to it); a sobra may have no tickets" |
| `ErrorDetail.balance.owner_id` | nullable already | add "null: the company's own stock" if missing |

## D6. MCP (S1-MCP)

- `tools.rs:166`, `preview_write` description: drop "O estoque da companhia nunca fica negativo." and append (proposal; the designer drafts, the user sees it): "O estoque da companhia só fica negativo em grãos, nesses mesmos lançamentos e com a mesma confirmação na prévia; fora de grãos, nunca."
- `generic.rs::negative_balance_line`: a balance with `owner_id` `null` is the company's; it no longer returns `None` for it. `stock::negative_line` takes `owner: Option<&str>`; for `None` the line is the spec's AC-12 text: "Saldo negativo: este lançamento deixa o estoque da companhia em {produto}, safra {safra} (ou \"sem safra\"), em {resultante} (hoje: {atual}). Ao confirmar, ele é lançado mesmo assim." The flag is set on the item exactly when `confirmation_required` is true, bound to the batch hash, the model's own flag dropped (ADR 0031 D5, unchanged).
- Without `stock_balance:read` (AC-24a): `stock::takes_from_partner` becomes "takes from a balance" and includes a company line, with a company variant of `hidden_line` (proposal: "Não foi possível conferir o saldo do estoque da companhia com a sua permissão. Se o lançamento deixar o saldo negativo, ele não será lançado."). No numbers, no flag.
- `inventory_movement_reverse` and the single `inventory_movement_register`: no change in mechanism (their flag is not honoured for the company, D1).
- `assistant-operations.txt`: no change.

## D7. ADR 0046 (#127, `agent/int-fiscal`): what this supersedes

ADR 0046 is on an unmerged branch, so its file is not edited here. The int-fiscal integration applies these notes (listed again in Slices):

1. **D4, Q-6 (a)** ("charge, waive and conversion … `Never` below zero …; never by letting own stock go negative") **stands for those flows**: they are `Never` in the matrix above, and the grain-debt routes keep their own-stock refusal. #145 adds only the four manual flows.
2. **D7.4 "Database"** and **M-I5's CHECK half**: already done by D3 here, with the same target form `quantity >= 0 OR value = 0`. If #145 is on `main` first, M-I5 drops its CHECK replacement (its `DO` guard would otherwise see the new form). If int-fiscal is first, D3's `DO` guard fails on purpose and D3's first migration is reduced to a no-op check that the form is already `quantity >= 0 OR value = 0`.
3. **R2.10 "Safety net" and R3.4 "Trigger (DBA A)"** (`inventory.guard_own_negative()`, `stock_balances_own_negative_guard`, setting `inventory.own_negative_allowed = '<txid>:<company>:<product>'`): **superseded; recommended: do not build the trigger.** Reasons:
   - it would block #145's confirmed lines unless every manual path also sets the setting, which moves the rule into a second place (`negative_policy` is the single decision point, ADR 0013/0031);
   - the setting holds one product per transaction, and a #145 batch (up to 50 movements) can take several products of the company below zero;
   - the partners' negatives have no such trigger; the company's grain now has the same net (`CHECK` value = 0, `negative_policy`, repository tests per refused flow).
   - Alternative if the DBA keeps a database net: the trigger allows a lowering whenever `apply_lines` decided `Always` or confirmed `OnConfirmation` for that line, with a setting that holds a set of keys; this costs one more statement per line on the hottest table and is not recommended.
4. **R2.10 "Domain"** (`restore` accepts any owner with value 0) is the same change as D2 here; keep one.
5. **R2.10 "Readers"**: `owing_total` counts only partners (same as D4 here); the company's negative is in `house_total` (#145 user decision, Q-4 (negco) (a)).
6. **`stock_policy.rs`** is edited by both branches: int-fiscal's residue-reversal exception and `GrainDebtAction` arms go before step 4 of D1; the resolution keeps both.

### Release order and migration timestamps

- D3's migrations are `20261217…`, after int-fiscal's newest inventory migration (`20261216100500`). Either order gives the same final schema.
- **#145 first (expected):** int-fiscal's `20261216…` files then reach production after `20261217…` were applied. sqlx applies every unapplied version, but the upgraded and fresh databases apply them in different orders. They touch different objects (`movements` origins, residue products, grain-debt tables vs this `CHECK`), so the end state is the same. DevOps runs the migration gate (upgrade from a database at `main` with #145, and fresh) on the int-fiscal merge before that PR merges; if the gate refuses out-of-order versions, int-fiscal renames its never-applied files after `20261217100100` (allowed only because they never ran in production; the DBA confirms).
- **int-fiscal first:** see D7.2.
- S1 and S2 go out in the **same release**: a closing made between them would leave a company negative in place (not wrong, just not absorbed).

## D8. Tests

**inventory (S1)**
- `stock_policy` unit tests: the matrix, row by row, for partner / company grain / company non-grain (each `Always` partner row is `Never` for the company; each `OnConfirmation` row is `OnConfirmation` for company grain and `Never` for company non-grain).
- Repository (real Postgres) and fake, same cases:
  - AC-1: a `Correction` company → partner, grain, beyond the balance, with the flag: company −, partner 0, `negative_balances` with `owner_id` null; audit `after.negative_balance_confirmed`.
  - AC-2: same without the flag: `negative_balance_unconfirmed`, `error.balance` (`owner_id` null, current, resulting), `stock_balances` byte-identical (no row created).
  - AC-3: manual `Exit` and decrease `Adjustment` of company grain, with and without the flag; the exit still emits `MovementRegistered` read by `finance` as a `Sale`.
  - AC-4: reversal of a manual increase `Adjustment` of company grain consumed since: with and without the flag; `harvest_closing_in_force` still first.
  - AC-5: each of the above on a company non-grain product (an input with value, and an `animal_feed` residue): `insufficient_stock` with the flag; nothing written; the value of the row untouched.
  - AC-6: company grain, flag set: ticket exit, loss, `Sale` transfer origin, transfer to another company, field application, reversal of an inbound ticket / a purchase / a sale: `insufficient_stock`.
  - AC-7: flag with no negative → registered, no confirmation in the audit.
  - AC-8: harvest and sem safra separate; AC-9: already negative → asks again; AC-10: an increase into a negative company row keeps `value` 0 and moves toward 0.
  - batch: two company decreases in one batch counted in sequence; preview `confirmation_required` for the company; a 2-product batch taking both below zero (the D7.3 point).
  - concurrency: the unconfirmed refusal re-read under `FOR UPDATE` (as for partners).
  - `may_confirm`: integration key and assistant connection flag on a company manual exit → `negative_balance_unconfirmed`; on a partner manual exit → honoured (no regression).
- `StockBalance::restore`: company negative with value 0 ok; negative with value > 0 refused.
- Migration: up on a database at `20261216…` with rows; `pg_get_constraintdef` = the new form after both files; down refuses with a company negative row; down succeeds without one; the existing migration tests that assert `owner_id IS NOT NULL` (`movement_repository.rs:3983`, `:4028`) assert the form at their own target version, not at the head.
- `GET /stock-balances?negative=true&company_stock=true` lists the company row; `?negative=true&per_page=1` counts it.

**MCP (S1-MCP)**: preview of a company correction beyond the balance → ready, the AC-12 line, `confirm_negative_balance: true` only from `confirmation_required`, the model's flag dropped; non-grain → not ready, "Saldo insuficiente no estoque da companhia.", no token; without `stock_balance:read` → the company hidden line, no flag, the write refuses; `tools.rs` text no longer contains "nunca fica negativo".

**finance and weighing (S2)**: position with company −406,90 sc: `company_stock`, `uncovered`, `house_total` = sócios − 406,90, `owing_total` without the company, `silo_total` net; closing preview and stored closing the same; receiving capacity equal at −406,90 and +1.875 sc; closing with only a negative → sobra 406,90 sc, value in `total_result`, `HarvestClosed` with empty `ticket_ids`, inventory adjustment brings the company to 0, weighing no-op; with refused tickets → tickets + 406,90; reopen and close again → nothing recorded twice (AC-18); a closing with balance ≥ 0 gives today's numbers (regression).

**frontend (S4/S5)**: form warns and does not block for company grain, blocks for non-grain; the 422 opens the shared dialog with the company subject; "Lançar assim" resends with the flag; reversal dialog the same; Saldos badge and filter; home card counts the company; harvest position "Da casa" negative and company row; closing preview with a sobra and no tickets.

## D9. Slices (each ≤ 1 day)

| # | Slice | Owner (tier) | Owns | Depends on | Gates |
|---|---|---|---|---|---|
| **S1** | inventory: D1 (policy + `grain` from `lock_products`, fake), D2 (`restore`, texts, `may_confirm`), D3 migrations, D8 inventory tests, `utoipa` texts of D5 (inventory rows), module docs if anything differs | `backend-dev`, **top tier** (stock invariant, concurrency, migration) | `backend/crates/inventory/` | this ADR | `backend-qa`, Code Reviewer, **Database Architect** (D3 `CHECK`, `DO` guard, down, timestamps), **QA [Security]** (`may_confirm` and the flag paths: integration key, assistant, batch token) |
| **S1-MCP** | Integration: `mcp` D6, `openapi.json` regen, `schema.ts` regen (comments only) | `backend-dev` with `Integration` in the task, fast tier | `backend/mcp/`, `backend/openapi.json`, `frontend/src/lib/api/schema.ts` (via the frontend integration owner) | S1 approved | `backend-qa`, Code Reviewer, **QA [Security]** (the token binding for company lines, AC-24a hidden path) |
| **S2** | finance D4 (position totals, `quantity_of`, `surplus_event`) + weighing empty-list test (code only if it refuses), `utoipa` texts of D5 (finance rows), D8 finance tests | `backend-dev`, top tier (harvest result money) | `backend/crates/finance/` (+ one test in `backend/crates/weighing/`, or a second owner if weighing is busy) | this ADR (parallel with S1: no shared file) | `backend-qa`, Code Reviewer |
| **S3** | texts: company 422, dialog subject, form warning, MCP lines, home card wording, position/closing labels | `ux-ui-designer`, fast tier | `frontend/docs/design/` | spec | user sees the texts (they are proposals until then) |
| **S4** | frontend inventory: `movement-form` `goesNegative` for company grain, `negative-confirm-content` / shared dialog subject, `manual-reverse-dialog`, Saldos, home card | `frontend-dev`, fast tier | `frontend/src/features/inventory/` (+ the home card through the frontend integration owner if it lives in `src/app/` or `src/components/`) | S3; contract shape unchanged, so it can start before S1 with MSW | `frontend-qa`, Code Reviewer |
| **S5** | frontend finance: position "Da casa" and company row negative, closing preview with a sobra without tickets | `frontend-dev`, fast tier | `frontend/src/features/finance/` | S3 | `frontend-qa`, Code Reviewer |
| — | whole change | `security-qa` | read-only | S1, S1-MCP, S2, S4, S5 | Full track: integration validation and e2e once before the GO |

S1, S2 and S3 start at once; S4 and S5 start when S3's texts exist. S1-MCP waits for S1's QA. One release carries S1 + S1-MCP + S2 + S4 + S5.

**For the int-fiscal integration (PR #21), from D7:** drop M-I5's CHECK half if #145 is on `main`; do not build R3.4's trigger (or bring the alternative to the DBA); keep one `restore` change; merge `stock_policy.rs` with the residue and grain-debt arms before the company cap; run the migration gate for the out-of-order versions.

## Options considered

- **A database trigger for "only `Grain`" on the company's rows.** Needs the category (a join to `products` per row write) or a setting per transaction; duplicates `negative_policy`. Rejected, as ADR 0013 D3 did for partners.
- **The usecase decides the company's grain case (a pre-check).** ADR 0031 removed the pre-check for being outside the transaction; rejected.
- **A new permission to confirm the company's negative.** The user decided `movement:create` (Q-4 (c)); rejected.
- **Count the company's negative in "Devendo".** The user decided "Da casa" (Q-4 (a)); rejected.

## Consequences

- The company's grain book stock can be below zero after a person confirms it; the sobra técnica now has two sources (refused own-stock tickets and a negative balance), joined at the closing.
- A company without harvest closings (a `Farm`, or a company grain balance sem safra) keeps a negative until an increase covers it by hand.
- Once a company negative exists, the release rolls forward only.
- `insufficient_stock` on the company now means "outside `Grain`" or a `Never` flow.
