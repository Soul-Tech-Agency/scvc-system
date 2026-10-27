# ADR 0003: The barter offset as a settlement of two titles

**Status:** accepted (2026-10-27, user; Q-1 to Q-3 (a)), not built · **Author:** Software Architect · **Backlog:** #60 (slice 1 the barter part and the offset; slice 2 the closing's shortfall) · **Behavior spec:** [barter](../product/features/barter.md) (Product Owner; its AC-1 to AC-12 are referenced below) · **User decisions:** [decisions](../delivery/decisions.md), 2026-10-27 (#60 Q1 to Q7, all option (a))

Rules this proposal keeps: [finance, Barter](../../backend/crates/finance/docs/contracts.md#barter), [titles and settlements](../../backend/crates/finance/docs/titles-and-settlements.md), [stock and pricing, Titles](../../backend/crates/finance/docs/stock-and-pricing.md#titles), [finance, integration](../../backend/crates/finance/docs/integration.md), [database](../../backend/docs/database.md), [production data](../../backend/docs/production-data.md).

## Context

A barter is a `Fixed` sale contract whose barter part names the input purchases from the contract's buyer that it pays. Each sale delivered under the contract makes its receivable as today; while the barter part isn't paid, that receivable is offset against the inputs' payables, with no account and no account movement, and both sides are reversed together (user, 2026-10-27).

Facts that shape the design:

- A `Settlement` today always has an `account_id` (`NOT NULL`) and creates one `Transaction` (origin `Settlement`). `Title::settle` / `unsettle` change an installment's stored `settled`; `has_settlements()` guards the sale, title, and withdrawal usecases (`title_has_settlements`).
- `RegisterSettlementUseCase` and `RemoveSettlementUseCase` (estorno) write through the `UnitOfWork` with the title's `version`.
- A sale under a `Fixed` contract is priced, and its receivable generated, in the transaction that allocates it, which bumps the contract's version (`touched_contracts`), so two deliveries of one contract never interleave.
- Undoing a sale (cancel, or the `Reversal` of its movement) removes its receivable, or makes the sale `Reverted` when the receivable has settlements.
- Cash flow, account balances, and the categories report come from transactions and installments, never from settlements' accounts.

## Decision drivers

1. Reuse the settlement: an offset is visible wherever a payment is (the title's settlements, `has_settlements`, the estorno route, the export), so no guard can miss it.
2. No account movement (AC-8): no transaction, no clearing account.
3. Atomic and reversible together (AC-6): one transaction creates both sides; one transaction reverses both.
4. Additive storage (AC-12): no stored contract, title, or settlement changes.

## Decision 1: data model

| Option | For | Against |
|---|---|---|
| **A. A settlement of kind `offset`, grouped by an `Offset`** | Every reader of settlements sees it with no second source; `Title::settle`/`unsettle` unchanged; estorno reuses its route. | `settlements.account_id` becomes nullable: readers of it must handle `None`. |
| B. A separate offsets table that the installments' `settled` also counts | `settlements` untouched. | Every guard, the title's settlements list, and the export need a second source; easy to miss one. |
| C. A clearing account with an `In` and an `Out` transaction | No schema change in settlements. | Moves an account (the user said none), shows in the cash flow and the account list. |

**Decision: A.**

### `Settlement` (changed)

- `kind: SettlementKind`: `Payment { account_id }` (every existing row) or `Offset { offset_id }`. Stored as `kind` (`payment` / `offset`), `account_id`, `offset_id`.
- An offset settlement has `interest = 0`, `discount = 0`, no `Transaction`, and skips `account.check_date`.
- `Settlement::new` keeps building payments; `Settlement::new_offset(company_id, title_id, installment_number, offset_id, amount, settled_on)` builds the other kind.

### `Offset` (new aggregate, `finance`)

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| contract_id | `Uuid` | the barter contract |
| sale_id | `Uuid` | the delivery whose receivable it settles |
| amount | `i64` | cents, > 0; equals the sum of its receivable-side settlements and the sum of its payable-side settlements |
| settled_on | `NaiveDate` | the sale's `sold_on` (Q-3 (a)) |
| settlements | `Vec<Settlement>` | one on the sale's receivable; one or more on the payables' installments |
| created_at, deleted_at | | `deleted_at` set when reversed |

`Offset::plan(left, receivable, payables) -> Option<Offset>` is a pure function: `amount = min(receivable's open amount, left, Σ payables' open amounts)`, where `left` = the barter's value − the contract's live offsets; the payables' installments are taken oldest `due_on` first (then title id, installment number); `None` when `amount` is 0.

### Barter part on the contract

`Contract` gains `barter_purchase_ids: Vec<Uuid>` (empty = no barter). Value = the sum of the linked input purchases' totals, not canceled; quantity = value ÷ `price_per_sack`, in sacas to 2 places, answered in grams (sacas × 60 000).

### Tables (additive migration, one file)

- `finance.barter_purchases`: `input_purchase_id UUID PK REFERENCES finance.input_purchases`, `company_id UUID NOT NULL`, `contract_id UUID NOT NULL REFERENCES finance.contracts`, `created_at`; index on `contract_id`. The primary key makes "one contract per input purchase" a database rule (`barter_purchase_linked` from the usecase; the key backs it under a race, answering 409 `conflict`).
- `finance.offsets`: the fields above (without `settlements`); index `(contract_id) WHERE deleted_at IS NULL` and on `sale_id`.
- `finance.settlements`: `ADD COLUMN kind TEXT NOT NULL DEFAULT 'payment'`, `ADD COLUMN offset_id UUID REFERENCES finance.offsets`, `ALTER COLUMN account_id DROP NOT NULL`, and `CHECK ((kind = 'payment' AND account_id IS NOT NULL AND offset_id IS NULL) OR (kind = 'offset' AND account_id IS NULL AND offset_id IS NOT NULL AND interest = 0 AND discount = 0))`, plus an index on `offset_id`. Every existing row is a payment with an account, so it meets the check; dropping `NOT NULL` widens what is accepted and changes no row. The down migration refuses to run while any `offset` row exists.

## Decision 2: when the offset happens, and the transaction boundary

- **One hook:** `barter::offset(repositories, contract, &receivable, &mut changes)`, called wherever a sale's own receivable (`TitleOrigin::Sale`) is generated under a contract with a barter part: `ApplyMovementUseCase` (a delivery), and `sale update` when it prices a sale by setting its contract. It loads the contract's live offsets and the barter purchases' payables, runs `Offset::plan`, calls `Title::settle` on each side, and pushes the offset, its settlements, and the changed titles into the same `Changes`. So the receivable and its offset are born in one transaction; the receivable never exists unsettled in between (AC-4, AC-5).
- The rest of the receivable stays open, due by the contract's modality, as today (AC-5): the title generation doesn't change.
- **No permission of its own:** it runs with the actor of the usecase that priced the sale (`System` in a delivery, the member in `sale update`).
- **Audit:** `finance.offset.register` (entity `offset`, after: the offset with its settlements' ids and titles), `subject_ids` `[buyer]`. No personal field.
- **Events:** none. Nothing outside `finance` consumes offsets; `inventory` and `fiscal` don't change (AC-11).

## Decision 3: reversal (AC-6)

- **Estorno of either side:** `RemoveSettlementUseCase` on a settlement of kind `offset` reverses the whole offset: loads it with all its settlements, `Title::unsettle` on each title, marks the settlements and the offset removed, bumps the contract's version, in one commit. Permission `settlement:delete`, as today. Action `finance.offset.remove`.
- **Cancelling the sale, or the `Reversal` of its movement:** before today's `undo_title`, the sale's live offsets are reversed in the same transaction (helper `barter::undo_offsets(sale_id, &mut changes)`); then today's rule decides as before: no other settlement → receivable removed and sale `Canceled`; a manual payment left → sale `Reverted`.
- **Other changes to a title with an offset** (a sale update that revalues the receivable, an input purchase cancelled while its payable has an offset): the offset counts as a settlement, so today's `title_has_settlements` refusal applies; the user reverses the offset (estorno) first. No new rule.

## Decision 4: concurrency

- An offset is created or reversed inside a transaction that bumps the contract's version, so two deliveries, or a delivery and an estorno, of one contract never compute `left` from the same state.
- Every title the offset changes is saved with its `version` (`RepositoryError::Conflict` otherwise), in the order of the titles' ids, as the fixations' receivables are, so two writes never lock the same titles in opposite orders.
- A conflict in a delivery (a member settling the same payable at that moment) fails the event's transaction; the outbox delivers it again and the plan runs on the new state. In a user's request it answers 409 `conflict`.

## API contract (slice 1)

**Contract** (`POST /contracts`, `PATCH /contracts/{id}`): optional

```json
{ "barter": { "input_purchase_ids": ["0192…"] } }
```

`null` (or an empty list) on `PATCH` clears it. Only on a sale contract, `Fixed` (`pricing` 422, "A troca precisa de preço fixo no contrato."), with input purchases of the company, not canceled (404 otherwise), from the contract's buyer (`barter_supplier_not_buyer`), not in another contract (`barter_purchase_linked`); changeable only before any allocation (`contract_in_use`, Q-1 (a)); its quantity never above the contract's (`DomainError::Invalid` on field `barter`, "A troca passa da quantidade do contrato.", Q-2 (a)), and a contract `update` of the quantity below it is `contract_quantity_below_used`. Permission: the contract's own (`contract:create` / `contract:update`).

**Contract answer** (`GET`, `POST`, `PATCH /contracts`) adds:

```json
"barter": {
  "input_purchases": [ { "id": "0192…", "purchased_on": "2025-09-10", "invoice_number": "1234", "total": 12000000, "payable_open_amount": 4800000 } ],
  "value": 12000000,
  "quantity": 60000000,
  "offset_value": 7200000,
  "remaining_value": 4800000,
  "remaining_quantity": 24000000
}
```

`null` without a barter part. Money in cents, quantities in grams. The screen shows "Troca: 1.000 sacas (R$ 120.000,00)", "Em dinheiro: {quantity − barter.quantity}", and "Troca: faltam {remaining_quantity} sacas". Slice 2 adds `unpaid_at_closing_quantity` here.

**Settlements** (in `GET /settlements` and in a title's `settlements`), each adds:

```json
{ "kind": "offset", "account_id": null, "offset": { "id": "0192…", "contract_id": "0192…", "sale_id": "0192…" } }
```

`kind` is `payment` (with `account_id` and `offset: null`) or `offset`; the screen labels an offset "Compensado na troca". `GET /settlements?account_id=` never returns offsets.

**Estorno:** `DELETE /settlements/{id}` on either side of an offset reverses both and answers the removed settlement, as today.

**Input purchases picker:** `GET /input-purchases?supplier_id={buyer}&in_barter=false` (the new filter `in_barter`: whether the purchase is in a contract's barter part; the answer carries `barter_contract_id`, `null` when none).

**Errors:** `barter_supplier_not_buyer` 422, `barter_purchase_linked` 422 (both in `contracts.md`); the rest as today.

## Shared changes and sequencing

- `shared_kernel`: none. `app`: none beyond the integration task's regeneration of `openapi.json` (and the frontend's `schema.ts`).
- All the backend work is `finance`'s, one `backend-dev`: migration, `SettlementKind`, `Offset` + `plan` (unit tests first), the barter part on the contract, the hook, the reversal paths, the routes. The frontend can start from this contract once `openapi.json` is regenerated.
- Data export (`finance`'s `export_company`): `baixas.csv` adds `tipo` (`Pagamento` / `Compensação na troca`) and `compensacao_id`, with the account empty for an offset; new `trocas.csv` (contract id, input purchase id) and `compensacoes.csv` (id, contract id, sale id, amount, date, created at, removed at).

## Consequences

- Every reader of `Settlement::account_id` handles `None` (the settlement list's labels, the export, the title's answer); `finance`'s transactions and balances don't change.
- `has_settlements()` is true for an offset title, so every existing guard protects the offset with no new code.
- Slice 2 (AC-7) only reads: the contract's closing shows the remaining barter quantity; the payables stay open as they are.

## Validation expectations

- Unit tests of `Offset::plan`: AC-4 (600 sacas → R$ 72.000, R$ 48.000 left), AC-5 (700 sacas → R$ 48.000 offset, R$ 36.000 open), several payables and installments oldest first, payables already partly paid by hand.
- Usecase tests: delivery creates both sides and no transaction (AC-8); estorno from either side reverses both; sale cancel and movement reversal reverse the offset and reopen the payable (AC-6); a conflict writes nothing.
- A migration test on a copy with existing settlements: every row is `payment` with its account, and nothing else changed (AC-12).

## Decisions accepted (user, 2026-10-27)

- **Q-1 When the barter part can change:** (a) only before the contract's first allocation, like its price and modality (`contract_in_use`); no offset is ever recomputed. Rejected: (b) at any time.
- **Q-2 A barter worth more sacas than the contract:** (a) refused, `DomainError::Invalid` on field `barter`, "A troca passa da quantidade do contrato."; a quantity `update` below the barter's is `contract_quantity_below_used`. Rejected: (b) allowed.
- **Q-3 The offset's date:** (a) the sale's date (`sold_on`). Rejected: (b) the day it was recorded.
- The rest of this ADR, as written.
