# ADR 0013: A producer's grain balance may go negative (warning instead of `insufficient_stock`)

**Status:** proposed (2026-11-04, Software Architect with Database Architect duties), not built · **Spec:** [negative-producer-balance](../product/features/negative-producer-balance.md) (#72, Bússola, branch `build/po-discovery-1103` `fc6b1a0`; AC numbers cited below are that draft's) · **User decisions:** [decisions](../delivery/decisions.md), 2026-11-04 00:35 (1 to 5) · **Related:** [inventory stock balances](../../backend/crates/inventory/docs/stock-balances.md), [inventory tickets and purchases](../../backend/crates/inventory/docs/tickets-and-purchases.md), [inventory concurrency](../../backend/crates/inventory/docs/integration.md#concurrency), [weighing stock](../../backend/crates/weighing/docs/stock.md), [finance stock and pricing](../../backend/crates/finance/docs/stock-and-pricing.md), [finance harvest position](../../backend/crates/finance/docs/harvest-position.md), [harvest-close](../product/features/harvest-close.md)

**Amendment 2026-12-30 (EST-10):** the company's own grain may go below zero too, built in two steps (read, then write) and on since that day; see Negative balances in [inventory stock balances](../../backend/crates/inventory/docs/stock-balances.md).

**Amendment 2026-12-30 (CVR-13 and question 3):** a purchase or a fixação never passes what the producer has: it is refused (`purchase_above_balance`), and no confirmation gets past it. It replaces, for purchases only, D7, the `POST /purchases` row of D9 and note H4; `confirm_negative_balance` is still accepted there and does nothing. The `Purchase` transfer stays as in D1: once a purchase is accepted, its grain always moves. See [purchase-above-balance](../product/features/purchase-above-balance.md) and [finance stock and pricing](../../backend/crates/finance/docs/stock-and-pricing.md).

## Context

Today no balance is ever negative. `inventory` decreases a balance with `UPDATE … WHERE quantity >= $q` (`movement_repository.rs::decrease`); no row means `Registration::InsufficientStock`, and `stock_balances` has `CHECK (quantity >= 0)` and `CHECK (value >= 0)` as a safety net. Who refuses today, and how:

| Flow | Where | What the user sees |
|---|---|---|
| Outbound ticket (producer or own stock) | `PostTicketStockUseCase`: the harvest pick (`Harvest::InsufficientStock` when no harvest has enough) and the repository | `TicketStockRejected{insufficient_stock}` → ticket `Rejected` ("Recusado pelo estoque") |
| Revert of an inbound ticket | `ReverseTicketStockUseCase` | `TicketStockReversalRejected` → ticket stays `Posted` with `stock_rejection` |
| Grain purchase / fixation (finance) | `RegisterPurchaseUseCase` checks `StockDirectory.quantity` (422) and then `RegisterPurchaseTransferUseCase` (async `PurchaseRejected` → purchase `Canceled` with `rejection_code`) | 422 on the form (AC-8 of `contract-payment-modalities`, `purchase-form.md`) |
| Manual exit, loss, adjustment decrease, transfer origin | `RegisterMovementUseCase` (`POST /movements`) | 422 "Saldo insuficiente." |
| Reversal of a Sale/Purchase transfer or of an input purchase | `ReverseMovementUseCase` | 422 |
| Field application (farm's own inputs) | `PostFieldApplicationStockUseCase` | application `Rejected` |

Readers that assume `>= 0`: `GET /stock-balances` hides `quantity <= 0` unless `include_zero` (`b.quantity > 0`, so a negative balance would be **hidden**); `find_grain_balances` (`b.quantity > 0`) feeds the harvest position `owners` and totals, the closing's `owners`, and receiving capacity; `harvest_position.rs:170` and `receiving_capacity.rs:127` filter `> 0` again; the fakes do the same. Nothing in `fiscal` reads balances. MCP only passes the list through.

**The company's own stock depends on the refusal.** The harvest closing's sobra técnica is *defined* as the own-stock outbound tickets refused with `insufficient_stock` (`find_refused_own_stock_exits`, `harvest-close.md` "chosen"). Inputs (non-grain) carry a weighted average cost `value / quantity`, which has no meaning below zero.

## Decision

### D1. The rule: which balances may go negative, from which flows

A line may take its balance below zero only when **all** hold (one pure domain function, `enterprise::stock_policy::may_go_negative(movement, line, product_category) -> bool`, the only place this is decided):

1. the balance belongs to a **partner** (`owner_id IS NOT NULL`: producers and sócios), and
2. the product is **`Grain`** (so `value` is always 0 and no average cost is involved), and
3. the movement is one of:
   - an `Exit` with origin `Ticket` (outbound weighing ticket, user decision 1);
   - an `Exit` with origin `Manual` (a withdrawal typed by hand, decision 1);
   - the origin line of a `Transfer` with purpose `Purchase` (a grain purchase or a fixation from `finance`, decision 1).

Everything else **keeps refusing with `insufficient_stock`**, unchanged:

| Still refuses | Why |
|---|---|
| The company's own stock (`owner_id` NULL), any product, any flow | the sobra técnica is the set of own-stock exits refused for lack of balance; allowing negative would silently change the harvest closing. A `Sale` transfer that covers a producer must also come from grain the company holds, otherwise the cover is fictitious (and it becomes a sale for `finance`/`fiscal`). |
| Non-grain products of any owner | average cost (`value / quantity`) is undefined below zero. |
| Loss, adjustment decrease, `Correction` and `Sale` transfer origin lines, reversals of anything (incl. the revert of an inbound ticket) | not in decision 1 ("purchases/withdrawals"); a `Correction` that covers producer A must not push producer B below zero (PO, Q-B recommendation). Widening this later is a one-line change of D1.3; see Open question 2. |

`may_go_negative` is called by the repository, inside `apply_lines`, with the product category it already locks in `lock_references` (the query gains `category`). So every usecase, present and future, gets the same rule and no usecase can forget it. The fake repository calls the same function.

**Concurrency stays one atomic statement per line** ([integration.md, Concurrency](../../backend/crates/inventory/docs/integration.md#concurrency)), in the same key order:

- refused line (today): `UPDATE … SET quantity = quantity - $q WHERE … AND quantity >= $q RETURNING …`;
- negative-allowed line (new): `INSERT INTO inventory.stock_balances (…, quantity, value) VALUES (…, -$q, 0) ON CONFLICT (key) DO UPDATE SET quantity = b.quantity - $q WHERE b.quantity::numeric - $q >= -9223372036854775808 RETURNING b.quantity` (upsert: a producer with no row at all can also go negative; the `WHERE` gives `Registration::Overflow` as the increase does). `value` stays 0 (grain) and the line's `cost` is 0.

The repository reports, per registered movement, the balances it **left below zero** (`NegativeBalance { company_id, product_id, owner_id, harvest_id, quantity }`, `quantity` < 0, after the movement). `Registration::Registered` carries them next to the movements (shape is the backend's choice).

### D2. The outbound ticket's harvest when no harvest has enough

`PostTicketStockUseCase::harvest` keeps its order and only replaces the final `InsufficientStock` for a negative-allowed line (partner + grain): (a) the most recent started harvest with enough (as today); (b) sem safra with enough (as today); **(c) the most recent started harvest where the owner has a balance above 0; (d) sem safra if above 0; (e) the most recent harvest started on or before the date; (f) sem safra.** This keeps the negative as small as possible and on a harvest the owner actually has. A ticket with a harvest chosen by the user goes there, whatever its balance. For the company's own stock and non-grain the pick still ends in `insufficient_stock`.

### D3. Database (Database Architect)

One inventory migration `2026110410xxxx_allow_negative_partner_grain.up.sql`, transactional, `SET LOCAL lock_timeout = '5s'`:

```sql
ALTER TABLE inventory.stock_balances
  DROP CONSTRAINT stock_balances_quantity_check,
  ADD CONSTRAINT stock_balances_quantity_check
    CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0));
```

- The new `CHECK` is weaker than the old one, so existing rows pass; validation is a scan of a small table (one row per company × product × owner × harvest). `CHECK (value >= 0)` stays. The DB keeps the own stock strictly non-negative; "only `Grain`" is enforced by D1 (the category lives on `products`; no trigger), with a repository test per refused case.
- No index for the negative list (see Erratum 1). `?negative=true` reads the company's prefix of `stock_balances_key` with the filter `(NOT $10 OR b.quantity < 0)`. If the pre-deploy count below exceeds about 1 million rows / 500 MB, split the `CHECK` change into `ADD … NOT VALID` and a separate `VALIDATE CONSTRAINT` file.
- **Down migration:** locks `stock_balances` (`ACCESS EXCLUSIVE`), then restores `CHECK (quantity >= 0)`. It fails while any negative balance exists, which is intended. Once a negative exists, roll forward only (see Erratum 1).

One weighing migration (D5, D6):

```sql
ALTER TABLE weighing.ticket_stock
  ADD COLUMN negative_balance_grams BIGINT CHECK (negative_balance_grams < 0),
  ADD COLUMN negative_balance_harvest_id UUID,
  ADD COLUMN repost_due BOOLEAN NOT NULL DEFAULT false,
  ADD CONSTRAINT ticket_stock_negative_check CHECK (
    negative_balance_grams IS NULL OR stock_status IN ('posted', 'reversal_requested'));
CREATE INDEX ticket_stock_repost_due_idx ON weighing.ticket_stock (ticket_id) WHERE repost_due;
UPDATE weighing.ticket_stock k SET repost_due = true
FROM weighing.tickets t
JOIN weighing.ticket_participants pp ON pp.ticket_id = t.id AND pp.partner_type = 'producer'
JOIN weighing.participant_aliases pra ON pra.id = pp.alias_id
WHERE k.ticket_id = t.id AND t.direction = 'outbound' AND t.deleted_at IS NULL
  AND NOT t.third_party AND NOT pra.own_stock
  AND k.stock_status = 'rejected' AND k.stock_rejection = 'insufficient_stock';
```

The `UPDATE` freezes the set of tickets refused **before** the rule (decision 5) at deploy time; it touches only weighing's own tables. `repost_due` is dropped in a later release once no row is `true`.

**Pre-deploy read-only checks** (run on production by DevOps/SRE, results to the Maestro; no writes):

```sql
-- 1. the constraint names the migration drops
SELECT conname, pg_get_constraintdef(oid) FROM pg_constraint
WHERE conrelid = 'inventory.stock_balances'::regclass AND contype = 'c';
-- 2. table size and that nothing is negative yet (expect 0)
SELECT count(*), count(*) FILTER (WHERE quantity < 0) FROM inventory.stock_balances;
-- 3. the tickets the rollout will repost, per company, with age (the same WHERE as the UPDATE above)
SELECT t.company_id, count(*), min(t.second_weighing_at), max(t.second_weighing_at) FROM … GROUP BY 1;
-- 4. of those, linked to a non-grain product (they will be refused again, once): join weighing.product_aliases pa → inventory.products p, p.category <> 'grain'
-- 5. tickets whose revert was refused (stay as they are; the user reverts again if wanted)
SELECT count(*) FROM weighing.ticket_stock WHERE stock_status = 'posted' AND stock_rejection = 'insufficient_stock';
-- 6. purchases canceled for insufficient_stock (not re-sent; they stay canceled)
SELECT count(*) FROM finance.purchases WHERE rejection_code = 'insufficient_stock';
```

### D4. How "negative" is surfaced: a read-model predicate, not a stored flag

A balance is negative when `quantity < 0`; it stops being negative the moment a movement brings it to 0 or above. Nothing else is stored in `inventory`, so "until resolved" (decision 2) needs no job, no event, and cannot drift.

| Surface | Contract |
|---|---|
| Stock screen ("Saldos", filtered by producer) | `GET /stock-balances` returns negative balances by default (the hidden set becomes `quantity = 0`, i.e. `b.quantity <> 0` unless `include_zero`); new filter `negative=true` (only `quantity < 0`; with `company_stock=true` it is simply empty). Each balance gains `negative: bool` (= `quantity < 0`), so clients and MCP need no sign logic. Badge "Saldo negativo" is drawn from it. Permission unchanged: owner or `stock_balance:read`. |
| Home card ("Resumo" `/`) | no new route: `GET /stock-balances?negative=true&per_page=1`, reading `meta.total` (the pattern of the "Contratos sem via assinada" card). Visible to owner or `stock_balance:read`; the "Resumo" entry's visibility becomes `contract:read` **or** `stock_balance:read` (designer). Count is of balances (producer × product × harvest). |
| Ticket | D5. |
| Hand flows | D7. |

### D5. The ticket's answer and its warning

- `TicketStockPosted` (shared_kernel) gains `negative_balance: Option<{ harvest_id: Option<Uuid>, quantity: i64 }>` (`#[serde(default)]`, so events already in the outbox still parse): present when the posting left the producer's balance below zero, with the balance after it.
- `weighing` stores it on `Posted` in `ticket_stock.negative_balance_grams` / `negative_balance_harvest_id`, and clears both when the ticket leaves `Posted`/`ReversalRequested` (revert, repost). It is the fact *at posting*; it is not recomputed.
- `GET /tickets/{id}` and `GET /tickets` add `stock_negative_balance: { harvest_id, harvest_name, quantity_kg } | null`. `quantity_kg` (negative, 3 decimals like `stock_weight_kg`) is `null` unless the caller is owner or has `stock_balance:read` (a ticket reader without it learns only that the balance went negative, as the refusal text told him before). `GET /tickets` takes `negative_balance=true` (designer may use it; cheap).
- **Live state** ("already resolved?") is read by the screen, for a caller with `stock_balance:read`, with `GET /stock-balances?owner_id=&product_id=&harvest_id=&include_zero=true` (it has the producer's `partner_id`, the product's `product_id`, and `harvest_id` above). No weighing→inventory port.
- **Own-stock refusal text.** After this ADR, a ticket `Rejected` with `insufficient_stock` is the company's own stock (or a partner's non-grain product). The ticket screen's text changes by `own_stock` of the producer alias (D9 texts).

### D6. Automatic re-send of the tickets refused before the rule (decision 5)

- **Which:** exactly the rows the weighing migration flags `repost_due` (outbound, producer not `own_stock`, not removed, not a pesagem avulsa, `Rejected` with `insufficient_stock`, at deploy time). Own-stock tickets are never flagged (they are the sobra). Revert refusals and canceled purchases are not re-sent (check 5 and 6 report them).
- **How:** `RepostDueTicketsUseCase` (`System`), run by `app` every minute next to `request_ticket_stock`, **first run ≥ 5 minutes after startup** (so an old container that may still consume events during a rolling swap cannot refuse them again under the old rule). Per run: up to 100 flagged rows, `FOR UPDATE SKIP LOCKED`, ordered by `second_weighing_at, id` (balances evolve in weighing order). For each, in its own transaction: if still `Rejected` with `insufficient_stock` and not removed, do exactly what `repost` does with `{}` (keep the ticket's harvest choice) — `Requested` + `TicketStockRequested`, or `AwaitingLinks`/`Skipped` — with `ActionPerformed` `weighing.ticket.repost` (actor `System`, `after.cause = "negative_balance_rollout"`); in every case clear `repost_due`.
- **Idempotent by construction:** the flag is cleared in the same transaction as the repost; a ticket changed by a user meanwhile is skipped and unflagged; the set never grows. A non-grain partner ticket is refused again once and is not retried (no loop).
- **Harvest already closed:** not excluded. A closing never blocks tickets of its harvest ("The closing never blocks anything", `harvest-position.md`) and producer tickets are not part of the sobra; the closing's stored `owners` are history and do not change. If the user wants the PO's Q-C exclusion, see Open question 1 (costs a finance port).

### D7. Hand flows: confirmation before, warning after

- **Grain purchase / fixation (`finance`).** `RegisterPurchaseUseCase` keeps its `StockDirectory.quantity` read but no longer refuses: when `balance < quantity` and the request lacks `"confirm_negative_balance": true`, it answers 422 `negative_balance_unconfirmed`; with it, it registers. `PurchaseRejected{insufficient_stock}` can no longer happen for a purchase (D1.3). The check is advisory (a ticket may land in between; no limit, decision 4).
- **Manual exit (`inventory`, `POST /movements`).** Same: an `Exit` that would leave a partner's grain balance below zero needs `confirm_negative_balance: true`, else 422 `negative_balance_unconfirmed`; refused cases (D1 table) still answer `insufficient_stock`. The usecase computes it from `StockBalanceRepository` before registering (advisory, same as finance).
- **Answer after.** `POST /movements` and `POST /movements/{id}/reverse` answers add `negative_balances: [{ product_id, owner_id, harvest_id, quantity }]` (empty when none). The movement's `ActionPerformed` `after` carries the same list (audit of who made a balance negative).
- Why server-side: the form can only compute the projection with `stock_balance:read`, and MCP writes go through the same route; the confirmation must not depend on the client (PO AC-3a). MCP: the `preview_write` of these operations shows the 422 text and the apply needs the flag, so the assistant has to say it before it writes.

### D8. Effects on other modules

- **finance, harvest position** (`find_grain_balances` → `b.quantity <> 0`; `harvest_position.rs:170` `!= 0`): `owners` includes negative balances, `group` unchanged (`house`/`third_party`); new total `owing_total` (sum of the negatives, ≤ 0; also in the harvest's `totals` when the owners come); `house_total` and `third_party_total` sum only positives (what is held for owners, unchanged meaning); **`silo_total` = house + third party + owing (net)**, because grain that left beyond a producer's balance is no longer in the silo. This is the PO's "Devendo, not netted against the others" (Q-D) with a net physical total; the label is the PO's.
- **finance, harvest closing:** the preview and the stored `harvest_closing_owners` take the same `owners` (no `CHECK` on its quantity; negatives stored as history). The sobra is unchanged (own stock only).
- **finance, receiving capacity:** `third_party` keeps only positive balances (`receiving_capacity.rs:127` unchanged): a producer who owes grain adds no capacity and removes none (conservative; the debt is not cash).
- **finance, withdrawals:** an `Exit` of a producer balance is a `Withdrawal` with its fee, negative or not; nothing changes. A `Sale` transfer that covers him is a sale at the lousa plus the markup, as today.
- **inventory, farm's balance at a linked cerealista:** the sum includes negatives (shown as negative, PO Q-D).
- **inventory, product/harvest removal:** "blocked while a balance is not zero" already uses `<> 0`; a negative blocks it, correctly.
- **fiscal:** no read changes. While a producer is negative, grain left without a sale; the covering `Sale` transfer becomes a `finance` sale and its NF-e as any sale. The return-of-deposit note (pending in `crates/fiscal/docs/pending.md`) will be on the physical quantity, whatever the balance. Risk recorded: a negative not resolved is grain out without a sale note; the home card is the control.
- **data export / MCP reads:** quantities are already `i64`; negatives export as is; `inventory_stock_balance_list` gains `negative` (filter) and `negative` (field) from the OpenAPI.
- **Events:** `MovementRegistered` unchanged. No new event; no WhatsApp notification (not asked; can be added later from the `negative_balance` of `TicketStockPosted`).

### D9. API contract summary and pt-BR texts (proposals for the designer)

| Change | Shape |
|---|---|
| `GET /stock-balances` | default hides only `quantity = 0`; `?negative=true`; each item `negative: bool` |
| `POST /movements` | body `confirm_negative_balance?: bool`; answer `negative_balances: []`; 422 `negative_balance_unconfirmed` |
| `POST /movements/{id}/reverse` | answer `negative_balances: []` (always empty under D1, kept for symmetry) |
| `POST /purchases` (also a purchase-contract fixation, which is a purchase) | body `confirm_negative_balance?: bool`; 422 `negative_balance_unconfirmed` replaces `insufficient_stock` |
| `GET /tickets`, `GET /tickets/{id}` | `stock_negative_balance: { harvest_id, harvest_name, quantity_kg \| null } \| null`; `GET /tickets?negative_balance=true` |
| `TicketStockPosted` | `negative_balance?: { harvest_id, quantity }` |
| `GET /finance/reports/harvest-position`, closing preview | `owners` may hold negatives; new `owing_total`; `silo_total` net |

| Code / place | Text (pt-BR) |
|---|---|
| 422 `negative_balance_unconfirmed` (message) | "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo." |
| 422 `insufficient_stock` on own stock (message, inventory) | "Saldo insuficiente no estoque da companhia." (non-grain partner keeps "Saldo insuficiente.") |
| Confirmation dialog (form, with `stock_balance:read`) | "O saldo de {produtor} em {produto} na safra {safra} vai ficar em −{x} sc. Lançar assim? Depois, faça uma transferência para ele." Buttons "Lançar assim" / "Voltar" |
| Ticket, Posted with `stock_negative_balance` | title "Saldo do produtor negativo"; "Este ticket deixou o saldo de {produtor} em −{x} sc de {produto} na safra {safra}. Registre uma transferência para ele: de outro produtor ou do estoque da companhia (venda)." (without `quantity_kg`: "Este ticket deixou o saldo de {produtor} negativo…"); buttons "Registrar transferência", "Ver saldo"; live resolved: "O saldo de {produtor} já foi acertado." |
| Ticket refused, own stock (`insufficient_stock`, `own_stock`) | "O estoque da companhia não tem essa quantidade. Se o grão saiu mesmo, o ticket entra na sobra técnica no fechamento da safra." |
| Stock screen | badge "Saldo negativo"; filter "Só saldos negativos"; row action "Registrar transferência" |
| Home card | title "Saldos negativos"; "{n} saldos de produtores abaixo de zero"; link "Ver saldos" (`/estoque/saldos?negativo=sim`); zero: "Nenhum produtor com saldo negativo." |
| Toast after a hand movement with `negative_balances` | "Movimento registrado. O saldo de {produtor} ficou em −{x} sc." |

The "Registrar transferência" link opens the movement form as a transfer to the producer, product and harvest prefilled and the quantity = |balance|, origin chosen by the user: another producer (`Correction`) or the company's own stock (`Sale`). Both already exist; no new transfer purpose.

## Options considered

- **Allow negative for every partner balance and every flow (uniform).** Simplest code, but a `Correction` covering one producer would push another below zero and a loss typed by mistake would pass; rejected for D1's narrow set, which a one-line change can widen.
- **Allow negative also on the company's own stock.** Breaks the sobra técnica definition and the average cost; rejected.
- **A stored `negative` flag or a `NegativeBalanceDetected` event + projection.** Duplicates `quantity < 0`, can drift, needs "resolved" events; rejected for the predicate `quantity < 0` (no index; Erratum 1).
- **Re-send by a SQL migration that moves tickets to `awaiting_links`.** Reuses the minute job but writes no audit of the repost and depends on the links still being complete; rejected for the flagged `RepostDueTicketsUseCase`.
- **Re-send on every startup / permanent sweep of `insufficient_stock` tickets.** Loops on non-grain partner tickets and would repost own-stock sobra candidates; rejected.
- **Weighing reads the live balance through an inventory port.** One more cross-module read for a value the screen can read itself with the right permission; rejected.

## Consequences

- Producer withdrawals and purchases no longer stop at the scale or on the form; the company carries "grain owed by producers" until a transfer resolves it. The control is the home card, the badge and the ticket warning.
- Totals that summed only positives keep their meaning; the harvest position gains `owing` and a net silo total.
- `insufficient_stock` remains for own stock, non-grain, and the movements outside D1.3; its frontend texts must say "estoque da companhia" where that is now the only case (ticket, field application unchanged).
- The down migration is one-way once a negative exists.

## Slices and owners (for the Maestro)

| # | Slice | Owner (suggested tier) | Depends on | Gates |
|---|---|---|---|---|
| A | inventory: `stock_policy::may_go_negative`, repository upsert path + `NegativeBalance` report, D2 harvest pick, migration D3 (inventory), `GET /stock-balances` (`<> 0`, `negative` filter/field), `POST /movements` confirm + `negative_balances`, own-stock message, `TicketStockPosted.negative_balance` (shared_kernel, first commit so B can build), `find_grain_balances <> 0`, at-grain-merchants sum, OpenAPI | Backend Developer (inventory), **top tier** (stock/money invariant, concurrency) | this ADR | QA Backend, Code Reviewer, QA Security (company isolation of the new filter, money flow), Database Architect review of the migration |
| B | weighing: migration D3 (weighing), store/clear the negative fact, ticket API fields + filter, `RepostDueTicketsUseCase` + scheduling (≥ 5 min delay) | Backend Developer (weighing), top tier (job writing production state) | A's first commit (event field) | QA Backend, Code Reviewer, QA Security (cross-company job), Database Architect review |
| C | finance: purchase confirm flow (`negative_balance_unconfirmed`), harvest position `owners`/`owing_total`/net `silo_total`, closing preview, fakes `!= 0` | Backend Developer (finance), fast tier (follows patterns) | A's `find_grain_balances` change (contract only) | QA Backend, Code Reviewer |
| D | design: ticket warning, refusal text by own stock, badge/filter/row action, home card + "Resumo" visibility, confirmation dialogs (movement form, purchase form, fixation), harvest position "Devendo" | Product Designer, fast tier | spec + this ADR | PO acceptance of copy |
| E | frontend: D on MSW against D9, generated types after A/B/C OpenAPI | Frontend Developer, fast tier | D (copy), A–C contract | QA Frontend, Code Reviewer |
| F | journey: refused ticket → rollout repost → negative → transfer (Sale and Correction) → badge and card clear | QA [Integration & E2E] | A–E integrated | — |

A, B (after A's event commit), C and D run in parallel; `backend/openapi.json` has one owner per wave (A's developer), B and C send their route deltas through the Maestro. DevOps runs the pre-deploy checks (D3) before the release that carries A+B; deployment needs the user's go.

## Open questions

1. **Exclude tickets of a closed harvest from the automatic re-send (PO Q-C)?** Recommendation: **no** (the closing never blocks tickets; producer tickets are not sobra). If yes: `weighing` needs a `HarvestClosingDirectory` port to `finance`, and an unpinned ticket's harvest must be guessed by date and crop before inventory picks it; one more slice in B.
2. **Widen D1.3 (PO Q-B)?** Today: ticket exit, manual exit, purchase/fixation. Candidates: loss, adjustment decrease, `Correction` origin, revert of an inbound ticket. Recommendation: keep as is.
3. **Q-A (own stock keeps refusing)** is answered here as a technical constraint (sobra técnica, average cost, a real cover); the PO records it as such, or the user is told why it can't change without redesigning the closing.

## Erratum 1 (2026-11-05): no `stock_balances_negative_idx`

Source: Database Architect review `inbox/reports/dba-review-be-negstock-inventory.md`, M1 and L-4. Applied in `433312b6` (migration `20261104100000_allow_negative_partner_grain`, edited in place before release). D3 above is updated to match.

1. **Index removed.** D3 first added `stock_balances_negative_idx ON (company_id) WHERE quantity < 0`. PostgreSQL counts predicate columns as indexed columns, so every `UPDATE … SET quantity` on `stock_balances` stopped being HOT. That applies to every row, negative or not, on the most-updated table, with extra WAL, index growth and vacuum work (measured: 1,568 HOT updates without the index, 0 with it). The benefit was unreliable: the list and count share one prepared statement for `negative=false|true`. Once sqlx's cached statement switches to the generic plan, the planner cannot prove the index predicate from `(NOT $10 OR quantity < 0)` and ignores the index. The up and down files no longer create or drop it, and the migration test asserts that no index is added. Dev/QA databases that ran the earlier file must be recreated (sqlx checksum).
2. **How `?negative=true` is served.** `filter_balances!` keeps `AND (NOT $10::boolean OR b.quantity < 0)` and scans the company's prefix of `stock_balances_key (company_id, product_id, owner_id, harvest_id)`. The home card (`per_page=1`, `meta.total`) uses the same path. At the expected scale (low thousands of rows per company) this costs a few ms. Revisit if a company passes about 50k balance rows: add a dedicated count statement with a literal `quantity < 0` predicate, which a partial index can serve under any plan, and accept the HOT cost then.
3. **Roll forward only once negatives exist.** The down migration refuses while any `quantity < 0` row exists. A code-only rollback is not safe either: the previous build's `StockBalance::restore` rejects a negative row and answers a corrupt-row error (500) on reads that restore one (for example `GET /stock-balances?include_zero=true`). Once a negative exists, roll forward. Resolve negatives with a `Correction` or a `Sale` in the application, never by SQL on production. This goes in the release rollback note.

## Amendment 1 (2026-11-15): any product of a partner may go negative

**Status:** proposed (2026-11-15, Software Architect), not built · **Base:** `build/first-round` `a3b35297` · **User decision (2026-11-15, from production):** "a questão é que pode sim ficar negativo, apenas precisa ter um aviso no estoque, mas a entidade pode sim ficar negativo" · **Spec delta:** Bússola, `build/po-negative-any-product` (`inbox/reports/bussola-negative-any-product.md`) · **Evidence:** `inbox/reports/farol-ticket-stock-refusal.md` (R7), `inbox/reports/esteio-negstock-deep.md` (latent CHECK path).

This amends D1 row "Non-grain products of any owner", D2's last sentence, D5's last bullet and the non-grain sentence of D6. Everything else in this ADR stands.

### A1. The rule

`stock_policy::balance_may_go_negative(owner_id, _)` becomes `owner_id.is_some()`: a **partner's** balance (producer or sócio) of **any product** may go below zero, from the same flows as D1.3 (ticket `Exit`, manual `Exit`, `Purchase` transfer origin). Unchanged and still refusing with `insufficient_stock`: the **company's own stock** (`owner_id` NULL, the sobra técnica), losses, adjustment decreases, `Correction`/`Sale` origins and every reversal (revert of an inbound ticket included). Those are open questions to the user (Bússola q1, q3); the defaults here are "partners only" and "the D1.3 flows only".

Where it is decided today (a3b35297):

| What | Where |
|---|---|
| The rule | `backend/crates/inventory/src/enterprise/stock_policy.rs:21-23` (`owner_id.is_some() && product_is_grain`) |
| Applied per line, the refusal itself | `backend/crates/inventory/src/infra/database/movement_repository.rs:488-497` (`may_go_negative` → `decrease_below_zero`; otherwise `decrease` → `None` → `Registration::InsufficientStock` at l.510) → `post_ticket_stock.rs:192` → `TicketStockRejected{insufficient_stock}` |
| Harvest pick (grain only; a non-grain ticket returns `Harvest::Chosen(None)` at `post_ticket_stock.rs:209` and never reaches l.257) | `post_ticket_stock.rs:257` |
| Manual exit confirmation (`negative_balance_unconfirmed`) | `register.rs:410` |
| Fake repository | `application/repositories/fakes/movement_repository.rs:147,155` |

### A2. Average cost across zero (the reason D1 excluded non-grain)

A non-grain balance carries `value` (weighted average cost). The table's CHECK, unchanged since `20261104100000`, is `quantity >= 0 OR (owner_id IS NOT NULL AND value = 0)` and `StockBalance::restore` (`stock_balance.rs:26-32`) mirrors it. So a negative row must have `value = 0`. Today `decrease_below_zero` (`movement_repository.rs:187-207`) never touches `value`, which is harmless for grain (always 0) but for a non-grain balance with `value > 0` would violate the CHECK: the event fails, the ticket hangs in "Aguardando o estoque" and a manual movement answers 500. The same happens on the way back up: `increase` (l.209-226) and `add_value` (l.228-240) add the entry's cost to a row that may still be negative.

Decision (one statement per line, same key order, concurrency unchanged):

1. **Exit that may go negative** (replaces `decrease_below_zero`): lock the row, take the average cost while the balance covers the exit, and **the whole remaining value when it crosses zero**; `value` becomes 0 at or below zero. The line's cost is what was taken (not 0). Grain is unaffected (value 0 → cost 0). Sketch:
   ```sql
   WITH cur AS (SELECT quantity, value FROM inventory.stock_balances
                WHERE <key> FOR UPDATE)
   INSERT INTO inventory.stock_balances AS b (<key cols>, quantity, value)
   VALUES (<key>, -$5, 0)
   ON CONFLICT (<key cols>) DO UPDATE
   SET quantity = b.quantity - $5,
       value = CASE WHEN b.quantity > $5
                    THEN b.value - round(b.value::numeric * $5 / b.quantity)::bigint
                    ELSE 0 END
   WHERE b.quantity::numeric - $5 >= -9223372036854775808
   RETURNING b.quantity, COALESCE((SELECT value FROM cur), 0) - b.value AS taken
   ```
   `apply_lines` records `costs = -taken`. This also closes Esteio's latent path for grain rows with `value <> 0`.
2. **Increase into a negative balance** (`increase`, and the `FromOrigin` destination in `add_value`): the part of the entry that only covers the negative carries no value; `value = 0` while the result is `<= 0`; when it crosses zero, `value = round(entry_value * new_quantity / entry_quantity)`; otherwise unchanged (`b.value + entry_value`). `add_value` needs the line quantity to prorate the same way.
3. **Accounting consequence (accepted, to record in the spec):** units that left beyond the balance leave at cost 0, and the covering entry's cost for those units does not stay in the balance. The average cost of what remains is correct; the cost of those exits is understated. No consumer reads it today: `finance` ignores non-grain movements (`finance/src/application/usecases/movement/apply.rs:100`), `fiscal` reads no balances, and harvest costs (`inventory/.../harvest/costs.rs`) read field applications of the **company's** stock, which still refuses.

### A2 delta 1 (2026-11-15): the reversal of an exit that crossed zero restores the cost it took

**Status:** built (2026-11-16): `7430b511` on `build/be-negative-any-product` (over `8e885545`, `c5b3f6d1`), Architect conformance confirmed; proposed 2026-11-15 (Software Architect), rules Code Review M1 (`inbox/reports/lente-cr-negative-be.md` §M1) over S1 `c5b3f6d1`; replaces "accepted" in DBA condition 2 (`inbox/reports/alicerce-dba-negative.md`).

**Problem.** A2.2 prorates an entry's cost over its whole quantity. That is right for a purchase (uniform unit cost) and wrong for a `Reversal` line: its cost is exactly what the reversed exit took, and A2.1 took all of it from the units the balance covered; the units beyond zero left at cost 0. Prorating it destroys value that no line records. Example: (4000, value 4000) exits 10000 → (-6000, 0), line cost -4000; the reversal (+10000, `Known(4000)`) comes back as (4000, 1600) instead of (4000, 4000). The 2400 can never be repaired later: the units an exit covered are not persisted.

**Decision.** In `increase`, a positive line whose movement origin is `Reversal` and which crosses zero keeps its **whole** cost in the part above zero. Every other entry keeps A2.2.

| Before the line | After the line | `value` |
|---|---|---|
| any | `quantity <= 0` | 0 (CHECK; unchanged) |
| `quantity >= 0` | any | `b.value + entry_value` (unchanged) |
| `quantity < 0`, crosses zero, origin `Reversal` | `> 0` | **`entry_value`** (the row's value was 0) |
| `quantity < 0`, crosses zero, any other origin | `> 0` | `round(entry_value * new_quantity / entry_quantity)` (A2.2, unchanged) |

Statement (one statement per line, key order and concurrency unchanged; `$7` = the line belongs to a `Reversal` movement, decided in `apply_lines` from `movement.origin()`):

```sql
value = CASE
          WHEN b.quantity + EXCLUDED.quantity <= 0 THEN 0
          WHEN b.quantity >= 0 OR $7 THEN b.value + EXCLUDED.value
          ELSE round(EXCLUDED.value::numeric * (b.quantity + EXCLUDED.quantity)
                     / EXCLUDED.quantity)::bigint
        END
```

The overflow guards stay as they are. `add_value` is not affected (a reversal line is `Known`, never `FromOrigin`). The fake repository mirrors the same table. The recorded line cost stays `entry_value` (already so).

**Why no cap on the average.** Lente suggested capping the average at the reversed exit's average. That needs the quantity the exit covered, which is not stored (it would need a column, i.e. a migration, not a hotfix). Without it, the rule above keeps the ledger invariant instead: the balance's value equals the sum of the recorded line costs, so nothing disappears. Exact result when nothing touched the balance between the exit and its reversal (the common case: a ticket corrected and reposted). Known residuals, accepted:
- other exits beyond zero between the exit and its reversal: the restored value sits on fewer units, so the average is higher than before the exit (those exits left at cost 0 under A2.3, the reversal does not re-price them);
- entries into the negative between them: their cost stays lost per A2.3; the reversal restores its own cost only.
- a reversal that does not cross zero still ends with `value = 0` (CHECK).

**Tests (Torno, `-p inventory`).** Repository (real Postgres) and fake, replacing the assertion of the loss in `the_reversal_of_an_exit_that_went_negative_restores_the_balance_without_breaking_the_check`:
1. (4000, 4000), exit 10000 → (-6000, 0), exit line cost -4000; reversal → **(4000, 4000)**, reversal line cost +4000.
2. Same exit, then another exit 2000 → (-8000, 0); reversal of the first → (2000, 4000) (residual above, asserted so it is deliberate).
3. A purchase of `Known` cost crossing zero still prorates: (-6000, 0) + 10000 at 10000 → (4000, 4000) (A2.2 unchanged).
4. A reversal that does not cross zero → `quantity <= 0`, value 0.

**Ships in this hotfix** (before Trilho's full chain): every occurrence writes a value that cannot be recovered afterwards, the change is one CASE branch plus a flag, no migration, no API or contract change, and the chain has not run yet. If the Maestro needs to release before it is ready, release without it under the DBA's caveat and land it as the first follow-up; no data written meanwhile is repairable.

### A3. Database (Database Architect)

**No migration for the default (partners only).** The CHECK `stock_balances_quantity_check` already allows any product: it tests `owner_id` and `value`, never the category. Nothing is dropped or narrowed; no trigger or view in `inventory` depends on the category; `stock_balances_value_check (value >= 0)` stays and A2 keeps it true.

Only if the user answers q1 "the company's own stock too": one migration that **only widens** the CHECK to `quantity >= 0 OR value = 0` (drop the `owner_id IS NOT NULL` term), transactional, `lock_timeout 5s`, no data rewritten, no rows dropped or narrowed; its down refuses while a company row is negative (same pattern as `20261104100000.down`). That case also changes the sobra técnica (`find_refused_own_stock_exits`), field applications and the closing, and is not a hotfix.

**Rollback:** code-only rollback to `a3b35297` is safe: its `restore` accepts any partner row with `value = 0`, so negative non-grain rows read fine; it just refuses further exits again.

### A4. Other consumers checked (a3b35297)

| Consumer | Assumes non-grain `>= 0`? | Change |
|---|---|---|
| `GET /stock-balances` (`<> 0`, `negative` field and filter, D4) | no | none (already returns negatives of any product) |
| `StockBalance::average_cost` (`quantity <= 0` → `None`); `stock-balances-page.tsx:91-96` | no | none |
| finance: harvest position, closing, receiving capacity, withdrawals | grain only (`apply.rs:100`, `harvest_position.rs:343`) | none |
| fiscal | reads no balances | none |
| product removal (`<> 0`) | no | none (a negative blocks removal, correctly) |
| weighing `ticket_stock.negative_balance_*`, `TicketStockPosted.negative_balance` | category-agnostic | none (a non-grain negative now fills it; `harvest_id` null) |
| Texts that say "só grão" | yes | `ticket-view.ts:55-59`; `stock_balance.rs:31` (internal); `register.rs:423` "nesta safra"; utoipa/OpenAPI descriptions "a partner's grain"; `crates/inventory/CLAUDE.md:66`; `docs/stock-balances.md:20` |

### A5. Tickets already refused

Non-grain partner tickets `Rejected` with `insufficient_stock` stay rejected until reposted. **Manual "Relançar no estoque" works after the fix** (`Ticket::ensure_repostable` accepts `Rejected`, `ticket.rs:748`). Default recommendation: a **weighing data migration** that sets `repost_due = true` with exactly the WHERE of `20261104120000` (outbound, not removed, not third party, producer alias not `own_stock`, `rejected` + `insufficient_stock`), so the existing `RepostDueTicketsUseCase` re-sends them once ≥ 5 min after startup. It only sets a flag (no schema change, nothing removed); down is a no-op. Bússola confirms with the user.

### A6. Slices (for the Maestro)

| # | Owner | What | Depends |
|---|---|---|---|
| **S1 — hotfix** | Backend (inventory) | A1 rule; A2 repository statements; texts `stock_balance.rs:31`, `register.rs:423`; OpenAPI descriptions + `frontend/src/lib/api/schema.ts` regen; module docs. Tests: `stock_policy` unit tests flip for non-grain partners, company still refuses; repository tests: non-grain partner with value > 0, exit beyond → `quantity < 0`, `value = 0`, line cost = −old value; entry into a negative with cost; reversal of that exit. QA updates `qa_negstock.rs` non-grain refusal cases. **No migration.** | — |
| **S1b — same release** | Backend (weighing) | A5 flag migration | S1 deployed with it |
| **S2 — same release, parallel** | Frontend (weighing) | `ticket-view.ts`: replace `NON_GRAIN_REFUSAL` (text no longer says "só grão"; `fix: "correct"` so the block offers "Relançar no estoque"). Designer text proposal: "O estoque recusou este ticket pela regra antiga, quando só grão podia ficar negativo. Relance o ticket: agora o saldo do produtor pode ficar negativo." No API change. | — |
| S3 — next | Frontend (inventory) + Designer | Estoque warning: "Saldo negativo" badge from `balance.negative`, filter `negative=true`, Resumo card (`meta.total`) — D4 contract, already served by the backend, not built in the frontend at a3b35297. Also the movement form does not send `confirm_negative_balance` (pre-existing gap, now reachable for any product). | Bússola's warning AC |

## Amendment 1 — note H4 (2026-11-16): the confirm dialog is shared, the purchase form follows D7

**Status:** proposed (boundary ruling only). H4 itself (spec `negative-producer-balance.md` row H4, AC-3, AC-3a) is proposed by the PO; whether it ships, and when, is the user's decision. Read at `55cc92b5` (`build/rel-10-trialx`, hotfix `052403a2` included).

### N1. Where the dialog lives

The AC-4a dialog built in S4 is `frontend/src/features/inventory/components/negative-balance-confirm.tsx` (`useNegativeBalanceConfirm`, `isNegativeBalanceUnconfirmed`, `NEGATIVE_BALANCE_UNCONFIRMED`). It depends only on `@/components/shared/confirm-dialog` and `@/lib/api/api-error`, and holds no inventory rule: it reacts to an API error code and replays a request the caller gives it. The frontend rule (`frontend/CLAUDE.md`: "a feature never imports from another feature's folder: what both need goes to `components/shared/` or `lib/`") forbids `finance` importing it where it is.

**Decision:** move the file as is to `frontend/src/components/shared/negative-balance-confirm.tsx` (same exports, same texts); `inventory/components/movement-form.tsx` imports it from there; `finance/components/purchase-form.tsx` uses the same hook. No copy in `finance`, no re-export left in `inventory`, no new API. The texts stay in that one file, so H2 ("parceiro", the new last sentence) changes the dialog once for both forms; the body is always the API's message, so each module keeps its own wording (`finance`: "… nesta safra …").

Rejected: importing across features (breaks the boundary); a copy in `finance` (two dialogs drift on H2); a generic "confirm-and-retry on any 422 code" abstraction (one caller pair, no evidence).

### N2. The contract the purchase form follows (D7, unchanged)

1. `POST /purchases` as today, without `confirm_negative_balance`.
2. On 422 `negative_balance_unconfirmed`: open the dialog with the API's message; "Lançar assim" resends **the same body** with `confirm_negative_balance: true`; "Voltar"/Esc rejects with the original refusal and puts the focus on "Quantidade". Any other error of the first request opens no dialog and goes where the form puts it today (`placeError`); any error of the confirmed request closes the dialog and goes there too.
3. The server decides: the flag is checked on every request, and the form may send it only after the clerk confirmed.
4. A fixation of a **purchase** contract is a purchase (`POST /purchases` with `contract`; `POST /fixations` refuses purchase contracts with `fixation_not_allowed`), so the same form path covers it. A sale contract's fixation moves no partner balance and needs nothing. `PATCH /purchases/{id}` cannot change the quantity and needs nothing.

Backend at `55cc92b5` already does it: `RegisterPurchaseBody.confirm_negative_balance` (`#[serde(default)]`, `finance/src/infra/http/purchase.rs:69-71`, passed through at `:337`); `RegisterPurchaseUseCase` computes the balance after the purchase from the stock port and refuses with `negative_balance_unconfirmed` when it is below zero and the flag is false (`finance/.../purchase/register.rs:121-145`); `inventory` lets a `purchase` transfer take a partner's balance below zero (`inventory/src/enterprise/stock_policy.rs` `flow_may_go_negative`). OpenAPI (`backend/openapi.json`, `frontend/src/lib/api/schema.ts`) documents the field and the 422. **No backend change is needed for the form.**

### N3. Gaps outside the form (follow-ups, not part of H4's frontend)

| Gap | Owner | Note |
|---|---|---|
| The assistant's preview of `finance_purchase_register` (AC-3a, "the same through the assistant's preview") shows only the contract excess, not the negative balance; without the flag the write fails at `apply_confirmed` (`failed`, API message), after the member confirmed | backend `mcp` (`backend/mcp/src/enrichers.rs`, `PURCHASE_REGISTER`) | the body schema already accepts `confirm_negative_balance` (generic, from `openapi.json`); the enricher would read `GET /stock-balances` (member's `stock_balance:read`) and add a warning line. Separate slice, needs the PO's text |
| No HTTP/integration test of `POST /purchases` with and without the flag (only use-case tests with fakes) | QA backend (`backend/app/tests`) | gate for H4, not a code gap |
