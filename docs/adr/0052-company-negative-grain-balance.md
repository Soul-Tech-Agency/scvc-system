# ADR 0052: The company's own grain stock may go negative, with confirmation (#145)

**Status:** proposed (2026-12-17, Software Architect with Database Architect duties for the `CHECK`). Not built. **Amendment 1 (2026-12-19)** at the end: the closing's choice (user 2026-12-18, Q-8 to Q-14 (negco) decided 2026-12-19), the permission split, the netted repost, and the capped cover entry into a closed harvest (A7, decided 2026-12-19, Q-15 (negco) (a)). Where D4 or D5 differ from Amendment 1, Amendment 1 wins.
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

**`20261217200000_widen_stock_balances_quantity_check.up.sql`**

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

**`20261217200100_validate_stock_balances_quantity_check.up.sql`**

```sql
SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.stock_balances VALIDATE CONSTRAINT stock_balances_quantity_check;
```

- A widening: every row valid under the old form is valid under the new one, no row is rewritten, nothing is dropped or narrowed (no user approval needed under `backend/docs/production-data.md`). The `ALTER … ADD … NOT VALID` holds `ACCESS EXCLUSIVE` only for the catalog change; `VALIDATE` scans under `SHARE UPDATE EXCLUSIVE`, so writes continue (the finance `20261202100300`/`100400` pattern).
- The `DO` guard checks the definition by content, so an unexpected state (another branch already replaced it) fails the release instead of silently replacing it. DevOps confirms the exact `pg_get_constraintdef` text in the pre-deploy check below; the developer asserts it in the migration test.
- `stock_balances_value_check (value >= 0)` stays. "Only `Grain`" for the company is enforced by `negative_policy`, with one repository test per refused case (D6), as ADR 0013 D3 did for partners. **No trigger** (D7).

**Down files**

```sql
-- 20261217200100 down: a validated CHECK stays valid; nothing to undo.
SELECT 1;
```

```sql
-- 20261217200000 down: one-way once the company has a negative balance.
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

**Harvest closing (AC-17, AC-18):** *(superseded by Amendment 1, A2 to A6: the negative joins the sobra only on the owner's choice "Sobra técnica")*

- `ClosingSurplus::quantity_of(tickets, company_stock)` becomes `tickets.saturating_sub(company_stock).max(0)`. With a balance ≥ 0 this is today's value; with a negative balance it adds its absolute value. Price rules unchanged (#113: typed, prefilled with the lousa of the closing date, never 0); `surplus_value` enters `total_result` as today.
- `close.rs::surplus_event`: published when **any product has `surplus.quantity > 0`**, one `HarvestSurplus` per such product, `ticket_ids` possibly empty. Shape unchanged (`HarvestClosed` already has `ticket_ids: Vec<Uuid>`), so events in the outbox and older consumers read it.
- `inventory::RegisterHarvestSurplusUseCase` already accepts an item without tickets; it records the increase `Adjustment` ("Sobra técnica do fechamento da safra …"), which brings the company toward 0. `HarvestSurplusRecorded` with an empty `ticket_ids` → `weighing::RepostSurplusTicketsUseCase` must be a no-op success (test; code change only if it refuses an empty list).
- Reopening: unchanged mechanism. A recorded sobra is carried ("Sobra já lançada") and its adjustment stays, so the next closing sees only a negative left by movements since (AC-18).
- The closing preview's description (OpenAPI) states the new formula (D5).

## D5. API and OpenAPI: descriptions only, no shape change *(amended: Amendment 1, A8 adds fields to the closing and to `POST /movements`)*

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
- **#145 first (expected):** int-fiscal's `20261216…` files then reach production after `20261217…` were applied. sqlx applies every unapplied version, but the upgraded and fresh databases apply them in different orders. They touch different objects (`movements` origins, residue products, grain-debt tables vs this `CHECK`), so the end state is the same. DevOps runs the migration gate (upgrade from a database at `main` with #145, and fresh) on the int-fiscal merge before that PR merges; if the gate refuses out-of-order versions, int-fiscal renames its never-applied files after `20261217200100` (allowed only because they never ran in production; the DBA confirms).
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

## Amendment 1 (2026-12-19): the closing's choice, Q-8 to Q-14 (negco), and covering a negative in a closed harvest

**Inputs:** the user's change of 2026-12-18 (the closing never turns the negative into sobra by itself; the owner chooses per line) and his answers of 2026-12-19 to Q-8 to Q-14 (negco), spec [company-negative-grain-balance](../product/features/company-negative-grain-balance.md) at `agent/po-negco` `a7b0bfcf` (AC-17 to AC-22). Software Architect, with Database Architect duties for M-F1.
**Status of this amendment:** A1 to A13 are **decided** and can be built. A7 was proposed with the verdict "no conflict with the closed-harvest lock" and decided by the user on 2026-12-19 (Q-15 (negco) (a), with his condition quoted in A7).
**Also changed since the ADR:** ADR 0046 (#127) is on `main` (PR #21). D7's notes now apply to its slice R3 (M-I5 and R3.4 are not built yet), not to the int-fiscal integration. D3's timestamps stand: the newest inventory migration on `main` is still `20261216100500`.

### A1. Decisions recorded

| Question | Decided (user, 2026-12-19) | Where it lands |
|---|---|---|
| Q-8 (negco) | (a) "Cobrir com entrada" closes the harvest. The negative stays in the stock, out of the sobra and the result; the stored closing keeps the line and the choice as history; a later entry changes nothing in it; a reopening shows the line again while it is still negative. **Added:** after the closing it must be possible to post the missing entry into that closed harvest, for that product, limited to the remaining negative, and the closed-harvest lock must not block it | A2, A3, A6, A7 |
| Q-9 (negco) | (a) one line per product of the harvest, one choice for its whole negative | A2 |
| Q-10 (negco) | whoever may close (owner or `harvest_closing:create`) may choose "Cobrir com entrada" and close; **only the owner** may choose "Sobra técnica" (it creates result with no cash or grain coming in; the reasoning of R2-Q1 and R2-Q4, ADR 0046); a non-owner sees it disabled with a short reason | A4 |
| Q-11 (negco) | (a) no default | A2 |
| Q-12 (negco) | (a) a close with any negative line unchosen is refused (422), nothing saved; the screen keeps "Fechar safra" disabled | A2 |
| Q-13 (negco) | (a) refused loads are still the sobra and are reposted as sales; the company ends at the same negative: the repost is netted against the closing's adjustment | A5 |
| Q-14 (negco) | (a) the texts (N9, N19, N25 and the closing texts N27 to N35) say the choice comes at the closing; final words by the designer | S3 (designer) |
| Q-15 (negco) | (a) a capped "Lançar entrada" on the closing's "Cobrir com entrada" line; condition: "after a season is closed with 'Cobrir com entrada', the missing inbound entry can be posted directly into that closed season, for that product only, capped at the remaining negative balance; nothing else in the closed season is unlocked." Answers the PO's Q-16 (an entry above the remaining negative is refused with the numbers) | A7, A13 |

### A2. The closing's line and its choice (finance)

- A **negative line** exists for a product of the harvest when the company's own balance of it in that harvest (`company_stock`, read at the close, signed) is below zero. Its quantity is `−company_stock`. Sem safra is never in a closing.
- `NegativeChoice` (value object): `Surplus` ("Sobra técnica") or `Cover` ("Cobrir com entrada"); stored as `surplus` / `cover`. No default, never inferred.
- `ClosingSurplus::quantity_of(tickets, company_stock, choice)` (replaces D4's formula):
  - `company_stock ≥ 0`: `max(tickets − company_stock, 0)` (today's rule, unchanged);
  - `company_stock < 0` and `Surplus`: `tickets + (−company_stock)`;
  - `company_stock < 0` and `Cover`: `tickets` (the loads' sobra only; 0 with no loads).
- Price, `surplus_value`, `total_result`: as today (#113: the lousa of the closing date prefilled, a typed price above 0, never 0), over that quantity. With `Cover`, nothing of the negative reaches "Sobra técnica", "Valor da sobra" or "Resultado total".
- `ClosingProduct` gains `negative_choice: Option<NegativeChoice>`: `Some` exactly when `company_stock < 0` at the close; `None` otherwise. The negative's quantity is not stored apart: it is `−company_stock`, already stored. The negative's part of a `Surplus` sobra is `surplus_quantity − Σ tickets of the product`, derivable.
- **The close request (Q-11, Q-12).** `products[]` gains `negative_choice` (`surplus` | `cover`, optional in the shape). After the position is computed inside the close:
  - a product with a negative line and no `negative_choice` in the body (or not in the body at all) → **422 `negative_choice_required`**, nothing saved, message (proposal) "Escolha «Sobra técnica» ou «Cobrir com entrada» para o saldo negativo de {produto}." The first such product is named; `error.field` is `products.negative_choice`.
  - a `negative_choice` for a product with no negative line at that moment (the balance changed since the preview) is ignored and stored as `None`. The choice always covers the whole negative at the close (Q-9), whatever its size in the preview; this is the same race the close already accepts for tickets and balances.
- **The preview** answers per product `negative_quantity` (grams, `null` without a negative) and keeps writing nothing. Its `surplus_quantity` is the loads' sobra (the `Cover` formula), so "Sobra técnica" shows no negative until the owner picks "Sobra técnica"; the screen adds the negative's part on that pick, at the product's price.
- **`HarvestClosed`** (shape unchanged): one `HarvestSurplus` per product with `surplus_quantity > 0`. `Surplus` with no loads: the negative's quantity and `ticket_ids` empty (D4). `Cover` with no loads: the product is not in the event; a closing with no product above 0 publishes no event (today's rule).

### A3. What `Cover` does in the stock

- Nothing for the negative: no adjustment, the balance stays below zero. With loads, A5.
- The stored closing never changes after the close (Q-8 (a)). The live "still to cover" figure is computed, never stored: `remaining = min(−company_stock at the close, max(−live balance, 0))` for a `Cover` line, read through `StockDirectory.quantity` (A8, closing responses).

### A4. Who may choose "Sobra técnica" (Q-10)

- **Server check**, in `CloseHarvestUseCase`, after `actor.require("harvest_closing:create")` (owner passes it) and after the position is computed: if any product with a negative line has `negative_choice = surplus` and `!actor.is_owner()` → **403 `forbidden`** (`UseCaseError::ForbiddenBecause { permission: "owner", message }`, the finance pattern of `not_charged::owner_only`), nothing saved, no event. An integration key is never an owner, so it can only choose `cover`.
- The order of checks in the close: permission (403) → shape (400 / 422 `invalid` on an unknown `negative_choice` value) → harvest and `harvest_already_closed` → position → `negative_choice_required` (422) → owner check on `surplus` (403) → the existing price checks (#113) → save. A missing choice is reported before the owner check so a non-owner first learns he must choose.
- **pt-BR texts (proposals; the designer drafts the final words, the user sees them):**
  - 403 message: "Só o dono pode escolher «Sobra técnica»: ela entra no resultado da safra sem entrada de dinheiro nem de grão."
  - the disabled option's short reason on the closing screen: "Só o dono pode escolher."
- **The screen** disables "Sobra técnica" for a non-owner from the session's owner flag in the active company (the existing owner-only pattern; no new API field). "Cobrir com entrada" is enabled for anyone who sees the close.
- `reopen` stays owner only (unchanged).

### A5. Refused loads with `Cover` (Q-13 (a)): the netted repost

The closing's adjustment adds the loads' sobra `L` to a balance of `−N`, and each reposted load's exit takes it back. A ticket `Exit` of the company's own stock is `Never` (D1), so without a rule the exits that cross zero would be refused. The netting:

- **The exception.** A ticket `Exit` line of the company's own `Grain` stock is `Always` (may go below zero) when, and only when, all hold:
  1. the ticket is one of the stored tickets of a closing whose line for that product is `Cover` (finance, through `HarvestClosingDirectory.cover_surplus_ticket(company_id, ticket_id)` → `Option<{ closing_id, product_id, harvest_id, quantity }>`; finance's closing tickets and choice never change after the close, so reading them outside the inventory transaction has no race; the closing may be in force or reopened, because a reopening does not undo a sobra that was recorded);
  2. the line is in that closing's harvest and product, and its quantity is at most the ticket's stored `quantity` (a ticket corrected upward after the close falls back to `Never`, stays refused, and the owner handles it by hand);
  3. inside the repository transaction: inventory holds that closing's adjustment for the product (`origin = 'harvest_closing'`, `origin_id = closing_id`), and the ticket has no earlier stock movement (`origin = 'ticket'`, `origin_id = ticket_id`), so a ticket reverted and posted again never gets the exception twice.
- `post_ticket_stock` reads (1) and passes it to the repository as a per-line allowance (like `negative_balance_confirmed`, never stored); `negative_policy` gains it as one more input, checked before the company cap of D1 step 4, and `apply_lines` verifies (3) under the balance row's `FOR UPDATE`. `stock_policy.rs` stays the single decision point.
- The result: `−N + L − Σ exits = −N`, the company ends at the same negative; each load becomes a sale to its buyer, as any ticket. It works whoever reposts the ticket first (the system's `RepostSurplusTicketsUseCase` or a person), and only once per ticket.
- `TicketStockPosted.negative_balance` is not set for these postings (that fact is the producer's, ADR 0013 D9); the company's negative shows in Saldos.
- `Surplus` with loads needs no exception: the adjustment is `L + N` and the exits end at 0 (D4).
- No migration (inventory reads its own movements and finance's stored closing).

### A6. Reopening and closing again

- Unchanged mechanism: owner only; refused while a sobra is `Requested`; the reopened closing stays as history with its choices.
- A `Cover` line recorded no sobra for the negative, so nothing is carried for it. The new closing shows a negative line again while the live balance is still below zero, for a new choice (AC-18). Choosing `Surplus` then records it once, in the new closing; it can never be recorded twice, because a `Surplus` adjustment brings the balance to 0 and the next closing sees only what movements left since.
- The loads of a reopened `Cover` closing are carried as "Sobra já lançada" (today's rule) and their netted reposts (A5) stay valid after the reopening.

### A7. Covering the negative after the closing: conflict analysis and design (decided 2026-12-19, Q-15 (negco) (a))

**Decided (user, 2026-12-19, Q-15 (negco) (a)), on this condition:** "after a season is closed with 'Cobrir com entrada', the missing inbound entry can be posted directly into that closed season, for that product only, capped at the remaining negative balance; nothing else in the closed season is unlocked."

- **Nothing new is unlocked.** The cover entry below is the only addition. It is keyed to one closing's `Cover` line: that closing's harvest, that product, the company's own stock, an increase, at most the remaining negative. Every refusal of a closed harvest listed below stays exactly as it is: the manual reversal (`harvest_closing_in_force`), the manual ticket on create, correction and a person's repost (`manual_ticket_harvest_closed`; options (b) and (c) of Q-15 were not chosen), the removal of a scale ticket (`closed_harvest`) and a second close (`harvest_already_closed`). The closed month (#129, ADR 0045) still applies to the cover entry like any movement.
- **The paths that already accept entries into a closed harvest stay as today**, uncapped and unchanged: a purchase, a correction from a producer into the company's stock, a plain increase adjustment, a manual entry and an imported scale ticket. They are not part of the exception and the cap does not apply to them (option (c) was not chosen); they were never locked, so nothing about them is "unlocked" either.
- **The PO's Q-16 (an entry bigger than the remaining negative)** is answered by the refusal with the numbers: the cover entry is never cut down or split, it is refused whole with `negative_cover_exceeds` (or `negative_cover_settled` when nothing is left), and nothing is written. See "Cap, under the lock" and "Refusal texts" below.

**What a closed harvest refuses today** (a closing in force, `reopened_at IS NULL`):

| Writer | Refused with | Rule |
|---|---|---|
| a manual reversal touching the harvest | 422 `harvest_closing_in_force` | ADR 0032 D3.4, `transfers-and-reversals.md` |
| a manual ticket (#132): create; a correction moving its date, product or direction into it; a person's repost | 422 `manual_ticket_harvest_closed` | ADR 0049 D8, Q-8 and Q-20 (manual) |
| removing a scale ticket of the harvest | the blocking link `closed_harvest` | ADR 0008 |
| a second close | 422 `harvest_already_closed` | `harvest-position.md` |

**Everything else is accepted on a closed harvest** ("the closing never blocks anything", `harvest-position.md`, The closing): `POST /movements` and the batch (increase `Adjustment`, `Correction` from a partner into the company, manual `Entry`), purchases (the `Purchase` transfer into the company's stock), imported scale tickets of the company's own stock, sales, contracts, withdrawals. The closed **month** (#129, ADR 0045) is a separate lock by date and applies to any movement dated in it, cover included.

**Verdict: NO CONFLICT.** The lock does not block the inbound entries that cover a company negative: an increase adjustment, a correction from a producer, a purchase and an imported own-stock scale ticket already post into a closed harvest today, uncapped, and change nothing in the stored closing, its result or `HarvestClosed`. Nothing in the lock has to give. Two points do not match the user's picture, and they are Q-15 (negco):
1. **The cap is new.** Nothing caps an entry today, closed harvest or not. Capping the existing paths in a closed harvest would *narrow* the decided rule "the closing never blocks anything" (a late purchase or a scale load into a closed harvest could be refused). So the cap belongs on a dedicated entry, keyed to the closing's `Cover` line.
2. **The manual ticket is the one inbound entry the lock refuses** (ADR 0049 D8). If the missing entry is an unweighed load the clerk would type as a manual ticket, it is refused in a closed harvest today.

**The design (Q-15 (a), decided): "Lançar entrada" on the closing's `Cover` line, a capped increase adjustment.**

- **Request.** `POST /movements` gains an optional `covers_closing_id` (uuid). Allowed only on `kind = adjustment`, `direction = increase`, one line, `owner_id` null, a `Grain` product; otherwise 422 `invalid` on `covers_closing_id`. Not accepted by `/movements/batch`, its preview, or the MCP tools (unknown field there, as today). Origin `Manual`, so no change to `movements_origin_check` or `movements_origin_kind_check`. `reason` required as for any adjustment; the screen prefills (proposal) "Entrada que faltou na safra {safra}".
- **Who.** Owner or `movement:create`, the same as any increase adjustment (which that person could already post uncapped). An integration key may send it too: the cap is a limit, not a privilege.
- **Key.** Through `HarvestClosingDirectory.cover_line(company_id, closing_id, product_id)` → `ClosingCoverLine` (A7.1, R4): the closing exists in the company and its line for the product is `Cover`. Missing closing → 404; no `Cover` line for the product, or the line's harvest differs from the request's `harvest_id` → 422 `negative_cover_not_chosen` (proposal: "Este fechamento não tem saldo negativo de {produto} para cobrir com entrada."). The closing may be in force **or reopened**: after a reopening the harvest is open and nothing is bypassed, so a reopen racing the entry changes nothing.
- **Cap, under the lock.** In `apply_lines`, the company's balance row of `(company, product, null, harvest)` is locked `FOR UPDATE` (it exists, being negative; a missing row means nothing to cover) and `remaining = min(negative_quantity − covered, max(−quantity, 0))` is computed on the locked row, where `covered` is what this closing's cover entries for the product already put in (A7.1, R1):
  - `remaining = 0` → 422 `negative_cover_settled`, with `error.balance` (`current` = the locked balance, `resulting` = what the entry would have left);
  - line quantity > `remaining` → 422 `negative_cover_exceeds`, with `error.field` `lines.0.quantity` and `error.balance` as above; the message carries the entry's quantity and `remaining` (which may be smaller than `−current` when the balance went deeper than the closing's line or part of the line was already covered); who sees the figure and how it is rounded: A7.1, R2 and R3.
  - Nothing is written on a refusal. Two cover entries at once serialize on the row lock; the second sees the smaller remainder and the larger `covered`. A confirmed decrease that deepens the negative never raises `remaining` above `negative_quantity − covered`; the deeper part is a new negative for the next closing's choice. A concurrent close again (after a reopen) reads the balance at its own moment, the race ADR 0032 D8 already accepts.
- **Refusal texts (pt-BR proposals; the designer drafts the final words, the user sees them).** Quantities in sacas of 60 kg with two decimals, as the closing screens show them:
  - `negative_cover_exceeds`: "A entrada de {quantidade} sc passa do que falta cobrir do saldo negativo de {produto} na safra {safra}: {restante} sc. Lance no máximo {restante} sc."
  - `negative_cover_settled`: "O saldo negativo de {produto} na safra {safra} já foi coberto. Não há mais entrada a lançar por este fechamento."
  - `negative_cover_not_chosen` (unchanged proposal): "Este fechamento não tem saldo negativo de {produto} para cobrir com entrada."
  - The form avoids most refusals: the quantity is prefilled with `remaining` and the screen blocks a larger number before sending (same text as `negative_cover_exceeds`); the server check is the authority.
- **Effects.** An increase `Adjustment` of the company's own stock: `finance` ignores it (no purchase, no sale, no result); the stored closing, its `total_result` and `HarvestClosed` are untouched; the balance moves toward 0 (value 0 while it stays at or below zero, ADR 0013 A2). It is a manual adjustment, so its reversal is a manual reversal (refused while the harvest is closed, ADR 0032 D3.4, unchanged).
- **Audit.** The movement stores `covers_closing_id` (A7.1, M-I6); its `inventory.movement.register` record also carries `after.covers_closing_id` and `after.negative_cover_remaining` (the locked `remaining` before the entry). The close's `finance.harvest_closing.create` record carries each product's `negative_choice`.
- **Screens.** The stored closing shows per `Cover` line "A cobrir com entrada: {negative} sc" (history) and the live "Falta cobrir: {remaining} sc" (A8), with "Lançar entrada" while `remaining > 0` for the owner or `movement:create`; it opens the adjustment form prefilled (product, harvest, company stock, quantity = remaining, `covers_closing_id`). Texts by the designer.
- **The existing paths stay as they are**, uncapped: a purchase, a correction from a producer, a plain increase adjustment and an imported scale ticket keep posting into a closed harvest.

**Migration.** M-I6 (A7.1, R1), additive. A2's column is M-F1 (A9).

### A7.1 Rulings after backend-qa (2026-12-19, before the S2b/S2c fix round)

**R1. The cap tracks what was already covered (option (a)).** The formula of the first text, `min(N, max(−live, 0))`, let the cover entries add up to more than the line's negative: the line says N, the balance later goes to −2N, a first cover of N leaves −N and the cap is still N, so a second cover of N passes (2N in total). That does not fit the user's words: "capped at the remaining negative balance", "so the negative can actually be covered", and Q-16's "the remaining negative" all speak of the negative the closing's line chose to cover, and what remains of it once some was covered. Option (b) (keep the formula and call the deeper part intended) is rejected: it turns the exception into an open door for any later negative, which the condition "nothing else in the closed season is unlocked" rules out. A deeper negative left by later movements is a new negative for the next closing's choice (A6), or for the uncapped existing paths.

- **The rule:** `remaining = min(N − covered, max(−live, 0))`, floored at 0, where `N` is the line's `negative_quantity` and `covered` = the sum of the line quantities of this closing's cover entries for the product that are **not reversed**. A reversed cover entry (possible only after a reopen, ADR 0032 D3.4) gives its quantity back, because its grain is out again.
- **The link is stored**, not only audited. **M-I6** (inventory, additive), three files after every inventory migration on `main` and after D3's (`20261217200100`):

`20261219100000_add_movements_covers_closing_id.up.sql`

```sql
SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements
  ADD COLUMN covers_closing_id UUID,
  ADD CONSTRAINT movements_covers_closing_shape
    CHECK (covers_closing_id IS NULL OR (origin = 'manual' AND kind = 'adjustment')) NOT VALID;
```

and its down: `ALTER TABLE inventory.movements DROP CONSTRAINT movements_covers_closing_shape, DROP COLUMN covers_closing_id;` (safe before the first cover entry; after it, roll forward only, the link is history).

`20261219100100_add_movements_covers_closing_index.up.sql`, the concurrent index alone, as `backend/docs/production-data.md` requires (the finance `20261216130100` pattern):

```sql
-- no-transaction
CREATE INDEX CONCURRENTLY IF NOT EXISTS movements_covers_closing_idx
  ON inventory.movements (company_id, covers_closing_id) WHERE covers_closing_id IS NOT NULL;
```

and its down: `-- no-transaction` then `DROP INDEX CONCURRENTLY IF EXISTS inventory.movements_covers_closing_idx;`.

`20261219100200_validate_movements_covers_closing_shape.up.sql`

```sql
SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements VALIDATE CONSTRAINT movements_covers_closing_shape;
```

and its down: a validated CHECK stays valid; nothing to undo (`SELECT 1;`). A nullable column with no default is a catalog change; every existing row gets `NULL` and passes the check; nothing is dropped, narrowed or rewritten, so no production row changes. No foreign key to `finance` (module boundary); the closing is checked through the port when the entry is written. `covers_closing_id` is set only by the cover path (A7) and never changed afterwards.

- **The sum under the same lock.** In `apply_lines`, for a line with `covers_closing_id`, in this order inside the transaction: (1) lock the company's balance row `(company, product, NULL, harvest)` `FOR UPDATE`; (2) then read

```sql
SELECT COALESCE(SUM(l.quantity), 0)
FROM inventory.movements m
JOIN inventory.movement_lines l ON l.company_id = m.company_id AND l.movement_id = m.id
WHERE m.company_id = $1 AND m.covers_closing_id = $2
  AND l.product_id = $3 AND l.owner_id IS NULL AND l.harvest_id = $4
  AND NOT EXISTS (SELECT 1 FROM inventory.movements r
                  WHERE r.company_id = m.company_id AND r.origin = 'reversal' AND r.origin_id = m.id);
```

(column names as in the current schema; the developer adapts them to the real ones); (3) compute `remaining` and refuse or write. Every cover entry of the closing and product, and every reversal of one, writes that same balance row, so they all serialize on its lock; under READ COMMITTED the statement in (2) runs after the lock is granted and sees every one committed before it. No extra lock and no advisory lock.
- **The live "Falta cobrir" of A3** uses the same formula. `finance` cannot read `inventory`'s tables, so `StockDirectory` gains `covered_by_closing(company_id, closing_id, product_id, harvest_id) → i64` (the sum above, without the lock, for display only); A3's figure becomes `min(N − covered, max(−live, 0))`, floored at 0. The adapter lives in `app/` (integration task).
- Tests added to A10: the backend-qa case (N, the balance goes to −2N, a cover of N, then a second cover above 0 → `negative_cover_settled`); a cover, its reversal after a reopen, then a new cover of N accepted; two concurrent covers whose sum passes `N − covered` → one refused; M-I6 up on rows (three files), the index present, the check validated, downs.

**R2. Who sees the remaining figure (F1, QA [Security], approved by the Maestro under the user's delegation of the texts).** The `negative_cover_exceeds` message shows `{restante}` and `error.balance` carries numbers only for the owner or a member with `stock_balance:read` (the rule of ADR 0013 D9 for any balance). Without it: `error.balance` is omitted and the text is "A entrada de {quantidade} sc passa do que falta cobrir do saldo negativo de {produto} na safra {safra}." (the entry's own quantity is the caller's, so it stays). `negative_cover_settled` carries no number and is the same for both.

**R3. Rounding (F2).** `{restante}` in sacas is rounded **down** to 0,01 sc, so "Lance no máximo {restante} sc" is always accepted when typed. When the excess (`quantity − remaining`) is below 0,01 sc (600 g), so that both figures would print the same in sacas, both `{quantidade}` and `{restante}` are shown in kg (with the kg unit) so the message never contradicts itself. The kg switch applies only to the variant with `stock_balance:read`, which shows both figures. The R2 variant (without `stock_balance:read`) always shows the entry in sacas, rounded half up to 0,01 sc, and no remaining figure, whatever the excess (Security N1: switching its unit would hint that the remaining is within 600 g).

**R4. `ClosingCoverLine` (accepted form of the port answer).** `HarvestClosingDirectory.cover_line` answers the three-way enum built in S2b instead of A7's `Option`: `ClosingNotFound` → 404; `NotCover` (no `Cover` line for the product) → 422 `negative_cover_not_chosen`; `Cover { harvest_id, negative_quantity }` → the cap of R1 (a request whose `harvest_id` differs from the line's is also `negative_cover_not_chosen`). The three cases keep the 404 and the 422 apart without a second read.

**R5. A netted repost with no harvest (F3).** When a reposted sobra ticket of A5 comes without a harvest (the event's `harvest_id` absent), inventory picks **the closing's harvest first** (the one `cover_surplus_ticket` returns) before the usual harvest pick by date; A5's condition 2 (same harvest and product) is then checked against that harvest. A ticket the closing's harvest cannot take falls back to the normal pick and to `Never`.

### A8. API changes (additive; old clients keep working)

| Route / schema | Change |
|---|---|
| `POST /harvest-closings` body, `products[]` | `negative_choice`: `surplus` \| `cover`, optional in the shape, required (422 `negative_choice_required`) for a product with a negative line; 403 `forbidden` for `surplus` by a non-owner |
| closing preview, per product | `negative_quantity` (grams or `null`); `surplus_quantity` is the loads' sobra (A2) |
| closing get / list / `POST` answer, per product | `negative_choice` (`surplus` \| `cover` \| `null`) and, for a `Cover` line of the closing in force, `negative_remaining` (grams, live, A3; `null` otherwise) |
| `POST /movements` body | `covers_closing_id` (A7, decided Q-15 (a)) and its 422s `negative_cover_not_chosen`, `negative_cover_settled`, `negative_cover_exceeds` |
| D5's closing row | "`surplus_quantity` = the loads' final weight minus the company's own balance when that balance is positive; with a negative balance, the loads' weight plus the negative only when `negative_choice` is `surplus`; a sobra may have no tickets" |

`openapi.json` and `schema.ts` are regenerated by the integration task. `ClosingProductBody` keeps `deny_unknown_fields`; the new field is optional in the shape.

### A9. Database: M-F1 (finance, additive)

**`<timestamp>_add_harvest_closing_products_negative_choice.up.sql`** (timestamp after every finance migration on `main` when written):

```sql
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.harvest_closing_products
  ADD COLUMN negative_choice TEXT,
  ADD CONSTRAINT harvest_closing_products_negative_choice_check
    CHECK (negative_choice IN ('surplus', 'cover')) NOT VALID,
  ADD CONSTRAINT harvest_closing_products_negative_choice_needs_negative
    CHECK (negative_choice IS NULL OR company_stock < 0) NOT VALID;
```

and a second file that `VALIDATE`s both constraints. A nullable column with no default is a catalog change; every existing row gets `NULL` and passes both checks; nothing is dropped, narrowed or rewritten, so no production row changes (`backend/docs/production-data.md`). The down drops the two constraints and the column (safe before the first close with a negative; after it, roll forward only, as D3). "A negative line has a choice" is enforced by the close usecase (422), not by the database, because the implication form is the one every existing row satisfies.

Pre-deploy read-only check: `SELECT count(*) FROM finance.harvest_closing_products WHERE company_stock < 0;` (expect 0: before #145 the company's stock never went negative).

### A10. Tests added

- finance: `quantity_of` for the three cases; close with a negative and no choice → 422 `negative_choice_required`, nothing saved; `cover` by a member with `harvest_closing:create` → saved, no negative in `surplus_*` or `total_result`, no event without loads; `surplus` by that member → 403, nothing saved, no event; `surplus` by the owner → D4's numbers and event; a choice for a product no longer negative → stored `null`; preview `negative_quantity`; get/list `negative_choice` and `negative_remaining`; reopen and close again after `cover` (line shown again, choice required) and after `surplus` (never twice); M-F1 up on rows, both checks validated, down.
- inventory: A5 exception: a `Cover` closing with loads `L` and the company at `−N` → after the adjustment and every repost the balance is `−N`, each load a sale; a ticket not in the closing, a ticket of a `Surplus` closing, a ticket heavier than its stored quantity, a second posting after a revert → `Never` (refused); no closing adjustment in inventory → `Never`.
- inventory, A7: cap exact, an entry equal to `remaining` accepted and the balance at the line's level; above → `negative_cover_exceeds`; settled → `negative_cover_settled`; not a `Cover` line, wrong harvest, partner owner, decrease, non-grain → the listed 4xx; two concurrent covers summing above `remaining` → one refused; reopened closing accepted; batch and MCP reject the field; audit fields; on a closed harvest the manual ticket, the manual reversal and the ticket removal still refused (no regression: nothing else unlocked).
- frontend: the two choices, none preselected; "Sobra técnica" disabled for a non-owner with the reason; "Fechar safra" disabled until every negative line has a choice; the stored closing's line, "Falta cobrir" and "Lançar entrada".

### A11. Slices (replaces S2's row; others unchanged)

| # | Slice | Owner (tier) | Owns | Depends on | Gates |
|---|---|---|---|---|---|
| **S2a** | finance A2 to A4, A6, A8 closing rows, M-F1, `HarvestClosingDirectory` adapter's two finance reads (`cover_surplus_ticket`, `cover_line`) as `finance` functions | `backend-dev`, top tier (harvest result, permission) | `backend/crates/finance/` | this amendment | `backend-qa`, Code Reviewer, Database Architect (M-F1), QA [Security] (the owner check) |
| **S2b** | inventory A5 (the netted repost), port methods and fakes; weighing empty-list test (D4) | `backend-dev`, top tier (stock invariant) | `backend/crates/inventory/` (+ the weighing test) | S2a's function signatures | `backend-qa`, Code Reviewer |
| **S2c** | inventory A7, the capped cover entry | `backend-dev`, top tier | `backend/crates/inventory/` (after S2b, same owner) | S2b | `backend-qa`, Code Reviewer, QA [Security] |
| — | Integration: `app` adapter wiring of the two port methods, `openapi.json`, `schema.ts` | `backend-dev` with `Integration` | `backend/app/`, `openapi.json` | S2a, S2b (S2c when built) | full validation |
| **S5** | frontend finance: the closing choice, owner-only option, stored line, "Lançar entrada" with the cap and its texts | `frontend-dev` | `frontend/src/features/finance/` (+ the inventory form's prefill through its owner) | S3 texts | `frontend-qa`, Code Reviewer |

S1 + S1-MCP + S2a + S2b + S4 + S5 go in one release (D7's note stands: a closing between them would treat a negative by the old rule). S2c may follow in a later release; until then the existing paths cover a negative in a closed harvest, uncapped, as today.

### A12. One owner for the `stock_balances` quantity CHECK (#145 and ADR 0046 M-I5)

Two changes need a company (`owner_id` null) row below zero: #145's confirmed manual `Grain` movements, and ADR 0046's reversal of a `ticket_residue` entry (slice R3, a residue product, `animal_feed`, not `Grain`). They must not each replace the constraint.

- **The single widened form**, which allows both: `stock_balances_quantity_check CHECK (quantity >= 0 OR value = 0)`. It is owner- and category-agnostic on purpose: a negative row of any owner is allowed when its `value` is 0, which covers a partner (ADR 0013), the company's grain (#145) and the company's residue (ADR 0046 R3). Which flows may reach it is decided only by `negative_policy` (D1, and ADR 0046's residue arm before D1 step 4). `stock_balances_value_check CHECK (value >= 0)` stays. It is the same target form ADR 0046 D7.4 already names, so no flow of either change is refused by it.
- **Owner: D3's two migrations**, `20261217200000_widen_stock_balances_quantity_check` (`DO` guard on the `20261104100000` form, then `NOT VALID`) and `20261217200100_validate_stock_balances_quantity_check`. They are the only migrations that replace this constraint.
- **M-I5 (ADR 0046, slice R3) never touches the CHECK**, whatever the order: its CHECK half is dropped (none of its files is on `main` yet; the newest inventory migration is `20261216100500`). M-I5 keeps only what D7.3 leaves to the Database Architect (the trigger, recommended not to build; if built, it must let both #145's confirmed lines and the residue reversal pass). If R3 is built before #145 ships, R3 carries D3's two files unchanged (same names and timestamps) instead of writing its own, and #145 then carries none; either way exactly one pair of files replaces the constraint, and D3's content guard fails the release if anything else changed it first.
- D3's down refuses while any company row is below zero (grain or residue) and restores the `20261104100000` form; after the first such row, roll forward only (D3 Rollback).
- The PO's line in `stock-balances.md` (Negative balances, "sketched as `quantity >= 0 OR value = 0` … the exact form is the Architect's") is answered by this section; the inventory doc owner replaces the sketch with a link here.

### A13. Q-15 (negco), as asked (decided 2026-12-19: (a), with the condition quoted in A7)

**Q-15 (negco). How the missing entry is posted into the closed harvest.** The closed-harvest lock does not block it: a purchase, a correction from a producer, an increase adjustment and an imported scale ticket already post into a closed harvest today, with no limit. The limit "up to the remaining negative" does not exist anywhere today.
- **(a) [recommended; chosen by the user 2026-12-19]** A "Lançar entrada" button on the closed closing's "Cobrir com entrada" line: an increase adjustment of the company's stock in that harvest and product, with a reason, the quantity prefilled with what is left to cover and refused above it (checked by the server under a lock). The existing ways keep working as today, without the limit. Small (inventory only, no migration), exact limit.
- **(b)** (a), plus a manual ticket (#132) inbound to the company's stock may be typed into the closed harvest up to what is left to cover. It partly reverses the decided rule "a manual ticket is refused in a closed harvest" (Q-8 and Q-20 (manual)); the limit is checked when the ticket is created but the stock is posted afterwards, so two tickets typed at the same moment can pass it; more work in `weighing` and a port to `finance`.
- **(c)** Limit every increase of the company's stock in a closed harvest to the remaining negative. It changes the decided rule "the closing never blocks anything": a late purchase or a scale load into a closed harvest would be refused. Not recommended.
