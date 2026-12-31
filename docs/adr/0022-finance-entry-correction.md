# ADR 0022: Correcting finance entries in place (lançamentos, transfers, settlements)

**Status:** **proposed** (2026-11-09). Not accepted, not built.
**Deltas:** Delta 1 (2026-11-09): the DBA's review is **approved with conditions C1 to C5** (`inbox/reports/dba-review-adr-0022.md`). The conditions are binding on E1 and are folded into Decisions 4 and 10. `first_transaction_on` is only in `GET /accounts/{id}`. See "Delta 1" at the end. Delta 2 (2026-11-09): the user's decisions Q-1 (a) (rows on a removed account) and Q-2 (a) (the assistant's due-date line). See "Delta 2". Delta 3 (2026-11-09, additive, asked by the frontend): account names are returned for removed accounts too. See "Delta 3". Delta 4 (2026-11-09, as implemented in E1/S3): `first_transaction_on` is also in the `PATCH /accounts/{id}` answer, and two additive `shared_kernel` error variants carry Decision 10's 403 and 422. See "Delta 4". Delta 5 (2026-11-10): S4 batch rules (the title-id line of every correction block, bound by the hash; pending after a non-`done` item of the same title; offset and duplicates refused at the preview; no mixing; §15.1 as display contract). See "Delta 5".
**Ended in part (FIN-S7, 2026-12-29):** a settlement is never corrected (`settlement_edit_ended`), and a lançamento or transfer takes only description, category and plantio (`transaction_edit_ended`). Whoever needs another account, amount or date reverses (or removes) and registers again. The rules in force are in `titles-and-settlements.md` and `accounts-and-transactions.md`; Decisions below about correcting money, and S2 and S4 of the assistant, are history.
**Spec:** `docs/product/features/finance-entry-correction.md` on `build/po-finance-entry-correction`. As of the PO's d478504e (spec v3): S1 (AC-1 to AC-11, plus AC-34 for a removed saved account), S2 (AC-12 to AC-24, plus AC-35), S3 (AC-25 to AC-27) and S4 (AC-28 to AC-33, plus AC-36 for the due-date line). AC-34 to AC-36 carry Q-1 and Q-2.
**User decisions:** `docs/delivery/decisions.md`, 2026-11-09, "todas ★" (spec, Decisions 1 to 7). Q-A (a) and Q-B (a) plus the payment-date warning were added the same day.
**Design:** `frontend/docs/design/screens/finance/transaction-edit.md` and `settlement-edit-dialog.md` on `wt/design-finance-entry-correction` (not committed). This ADR answers their open points (Decision 9).
**Contract:** `docs/adr/0022-finance-entry-correction.openapi.yaml` (OpenAPI 3.1 fragment with examples, for the backend and for MSW).
**Schema change:** yes, one additive column, `finance.transactions.version` (Decision 4). **Database Architect review needed** before E1, covering:
- the migration;
- the widened `UPDATE`s and the account locks (Decision 4);
- the opening re-checks (Decisions 4 and 10);
- `first_transaction_on` (Decision 10; Delta 1: by id only, not in `select_accounts`; Delta 4: the get and the PATCH answer).
**Topic docs (rules linked, not copied):** `backend/crates/finance/docs/accounts-and-transactions.md`, `titles-and-settlements.md`, `integration.md` (Concurrency, Audit), `documents.md`, `planting-expenses.md`, `expense-report.md`, `categories-and-report.md`; ADR 0003 (barter offset); ADR 0004/0005 (assistant writes).

## Context

Facts from the code (`build/first-round` @ ffdcf5c8):

1. **Balances are never stored.** An account's balance and each `balance_after` are computed at read time from `finance.transactions` (`transaction_repository.rs`, the `ledger` window). The category report, the expense report, the document indicators (`missing_receipt`, `receipt_mismatch`) and the title's `settled`/`status`/`overdue` are read-time views or are recomputed by `Title` from its settlements. So changing a row fixes every figure at once. No event and no stored aggregate must follow.
2. **The write path only knows remove.** `write_transaction` and `write_settlement` handle `Stored::Changed` with `UPDATE ... SET deleted_at = $3`. No other column is ever updated.
3. **`finance.transactions` has no `version`.** Titles have one. `Settlement` has no version either: every write that touches a settlement (register, remove, offset) saves its `Title`, and that bumps the title's version.
4. **A new transaction locks its account** `FOR SHARE` and refuses a removed one. It also locks a manual one's category. Removing an account locks it `FOR UPDATE` and refuses a non-zero balance.
5. **The settlement's transaction** has `amount = settlement.net()`, `occurred_on = settled_on`, `account_id = settlement.account_id`, and `description = title.description()`. Its `direction` comes from the title's kind.
6. **A transfer** is two rows with origin `transfer` and the same `origin_id` (`transfer_id`). Its register audit is one record, `finance.account.transfer` (entity `account`, the origin account), with `/out/description` and `/in/description` marked personal. Its remove writes one `finance.transaction.remove` record per side.
7. **`TransactionData` already carries** `origin_id`, `counterpart_account_id` and `counterpart_account_name`, in `GET /transactions/{id}` and in the list. `origin_id` is the `transfer_id` of a transfer's side and the `settlement_id` of a settlement's transaction.
8. **`GET /titles/{id}`** settlements (`TitleSettlementData`) already carry `kind` (`payment` / `offset`), `offset`, `documents_count` and `receipt_missing`.
9. **Permissions.** The catalog is each module's `PERMISSIONS`, served as codes by `GET /permissions`. The pt-BR labels live in `frontend/src/lib/permissions.ts`, as a resource × action matrix (`transaction` = "Lançamentos", `settlement` = "Baixas", `update` = "Editar"). Owner always passes `actor.require`.
10. **Assistant.** The operations are classed in `backend/assistant-operations.txt` (mirrored in `backend/mcp`). Their permission requirements are in `app/src/fixtures/assistant-requirements.txt`, and the sensitive list is in `app/src/assistant_operations.rs`. A sensitive write without an enricher stays `closed` until its enricher exists. `finance_account_transfer`, `finance_settlement_register` and `finance_settlement_remove` are sensitive. A settlement batch is allowed (up to 100 items).

## Decision 1: routes

| Slice | Route | Operation id | Permission |
|---|---|---|---|
| S1 | `PATCH /transactions/{id}` | `finance_transaction_update` | owner or `transaction:update` |
| S2 | `PATCH /settlements/{id}` | `finance_settlement_update` | owner or `settlement:update` |
| S3 | `PATCH /accounts/{id}` (existing; rules relaxed, Decision 10) | `finance_account_update` | `account:update`; the opening fields once the account has lançamentos: owner only |
| S4 | no new route: batches of `finance_settlement_update` through the assistant (Decision 11) | — | `settlement:update` per item |

- **One route for both a manual lançamento and a transfer.** `{id}` may be either side of a transfer (AC-5): the screen edits "from either side", and the extrato only knows row ids. No `/transfers` resource exists, and creating one only for its PATCH would add a second id space for the clients. The body says which shape applies (Decision 2).
- **Partial bodies** (only the fields that change, plus `version`), as every finance `PATCH`. Unknown field: 400 `bad_request`. An update that changes nothing writes nothing (no audit, no version bump) and answers 200 with the current row.
- Responses: `PATCH /transactions/{id}` answers `TransactionBody` for the side addressed, with `balance_after`, names, the counterpart and the new `version`, as `GET` does. `PATCH /settlements/{id}` answers `SettlementBody`, as `POST /settlements` does. The screen reads the title again, as designed.

## Decision 2: payloads and checks

### `PATCH /transactions/{id}`

```
UpdateTransactionBody = {
  version:          int64,          // required (Decision 4)
  direction?:       "in" | "out",   // accepted only to refuse a change (AC-3)
  amount?:          int64,          // cents
  occurred_on?:     date,
  description?:     string,
  // manual lançamento only
  account_id?:      uuid,
  category_id?:     uuid,
  planting_id?:     uuid | null,    // null clears
  // transfer only (always in the transfer's direction, whichever side {id} is)
  from_account_id?: uuid,           // the Out side's account
  to_account_id?:   uuid            // the In side's account
}
```

The usecase is `UpdateTransactionUseCase`. Its checks run in this order (first failure answers):

| # | Check | Answer |
|---|---|---|
| 1 | not owner and no `transaction:update` (`:create`/`:delete` do not count) | 403 `forbidden` |
| 2 | no such row in the actor's company, or removed | 404 `not_found` (AC-7). Read with `company_id` from the `Actor` only |
| 3 | origin `settlement` | 422 `transaction_from_settlement`, "Este lançamento é de uma baixa: corrija a baixa." (AC-6). The **remove** message stays as today |
| 4 | `version` ≠ the row's (a transfer: either side's) | 409 `conflict` (AC-8) |
| 5 | a field of the other shape (`account_id`, `category_id`, `planting_id` on a transfer; `from_account_id`, `to_account_id` on a manual one) | 422 `invalid` on that field, "Este campo não vale para este tipo de lançamento." |
| 6 | `direction` present and ≠ the row's (a transfer side: its own direction) | 422 `invalid` on `direction`, "Não é possível trocar entrada por saída. Remova o lançamento e lance de novo." |
| 7 | `amount` ≤ 0 or above the cap; `description` empty, over 200 characters, or with a control character | 422 `invalid` on the field (the `register`/`transfer` messages) |
| 8 | new account not in the company or removed; category not in the company or removed | 404 `not_found` (as `register`) |
| 8a | **the saved account is removed** (a transfer: either side's) and the body changes `amount` or an account (`account_id`; for a transfer, **either** `from_account_id` or `to_account_id`, both sides locked, spec AC-34) | 422 `invalid` on `account_id`, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." with the removed account's name (Delta 2, Q-1 (a)). A transfer answers on `account_id` too. Date, description, category and plantio stay correctable |
| 9 | category of the other kind | 422 `category_kind_mismatch` (as `register`) |
| 10 | `planting_id` set on an `In`, or a plantio `PlantingDirectory` refuses | 422 `invalid` on `planting_id` (as `register`, AC-2) |
| 11 | `from_account_id` = `to_account_id` after applying the body | 422 `invalid` on `to_account_id`, "Escolha uma conta de destino diferente da de origem." (as `transfer`) |
| 12 | the resulting `occurred_on` before the resulting account's `opening_on` (a transfer: before either account's) | 422 `invalid` on `occurred_on` (the existing `check_date` message) |

Checks 8 to 12 apply to the **resulting** values: the body merged over the saved row. So changing only the account to one opened later than the saved date fails on `occurred_on`.

**A transfer** changes both rows in one commit, with the same ids and the same `transfer_id` (AC-5). `amount`, `occurred_on` and `description` are copied to both. `from_account_id` goes to the Out row and `to_account_id` to the In row.

### `PATCH /settlements/{id}`

```
UpdateSettlementBody = {
  version?:     int64,   // the TITLE's version (AC-19); the screen always sends it
  account_id?:  uuid,
  amount?:      int64,   // cents, > 0
  interest?:    int64,   // >= 0
  discount?:    int64,   // >= 0
  settled_on?:  date
}
```

`title_id` and `installment_number` are not fields. Sending them is an unknown field (400). Moving a payment means a reversal plus a new settlement (AC-15, out of scope).

The usecase is `UpdateSettlementUseCase`. Its checks run in this order:

| # | Check | Answer |
|---|---|---|
| 1 | not owner and no `settlement:update` | 403 `forbidden` (AC-22) |
| 2 | no such settlement in the company, or reversed (`deleted_at`) | 404 `not_found` (AC-21) |
| 3 | `kind = offset` | 422 `settlement_is_offset`, "Esta baixa é uma compensação da troca e não pode ser editada. Estorne a compensação para refazê-la." (AC-18) |
| 4 | `version` present and ≠ the title's | 409 `conflict` (AC-19) |
| 5 | amounts negative, above the cap, `amount` ≤ 0 | 422 `invalid` on the field |
| 6 | resulting `amount + interest − discount` ≤ 0 | 422 `invalid` (the existing `Settlement::new` rule and message, AC-13) |
| 6a | **the saved account is removed** and the body changes `account_id` or `amount`, or the resulting `amount + interest − discount` differs from the saved net | 422 `invalid` on `account_id`, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." (Delta 2, Q-1 (a)). Date always; interest/discount only when the net stays the same |
| 7 | resulting account not in the company or removed (when it changes) | 404 `not_found` (as `register`, AC-16) |
| 8 | resulting `settled_on` before the resulting account's `opening_on` | 422 `invalid` on `settled_on` (AC-16) |
| 9 | resulting `amount` > installment `amount − (settled − saved amount)` | 422 `settlement_exceeds_installment`, the existing message (AC-14). Nothing changes |

A **generated title** (AC-17) goes through the same path. Neither `title_total_fixed` nor `title_has_settlements` is touched, because the installments' amounts never change here.

**Why `version` is optional here and required on transactions.** Here it is the title's token, the same field as `POST /settlements` (AC-19 says "like"). The server always saves the title against the version it read, so two requests at the same moment never mix, even without it. The assistant also needs it optional to correct two settlements of one title in one batch (Decision 7). On `PATCH /transactions` the token is new, and no client predates it. Without it, a stale form sending only its changed fields would silently merge with another person's correction, which is exactly what AC-8 forbids.

## Decision 3: domain changes (enterprise / application)

- `Transaction::correct(TransactionCorrection { account_id, amount, occurred_on, description, category_id, planting_id })` for `Manual`. It keeps `direction` and `origin` kind, validates as `new` does, and holds the plantio rule. `Transaction::correct_transfer_side(account_id, amount, occurred_on, description)` for `Transfer`. `Transaction::follow_settlement(account_id, amount, occurred_on)` for `Settlement`, used only by the settlement usecase. Each returns whether anything changed.
- `Settlement::correct(account_id, amount, interest, discount, settled_on)` refuses `Offset` (`DomainError::Rule` `settlement_is_offset`) and re-checks `net() > 0`.
- `Title::resettle(number, old_amount, new_amount)` does in memory `unsettle(old)` then `settle(new)`, and fails with `settlement_exceeds_installment` without changing the title. The installment's status, `open`, overdue and the title's figures follow, because they are computed (AC-12, AC-14).
- `UpdateSettlementUseCase` loads the settlement, the title and the settlement's transaction (by `(origin, origin_id)`). It saves all three in one `Changes`: the title `Changed` **always**, even when only the date or the account changes, so its version bump serializes every write on that title's settlements. The settlement and the transaction are saved `Changed` too. The transaction's `description` stays the title's.
- No new port, query or event. `farming` keeps reading plantio expenses through its query (`planting-expenses.md`); the correction only changes the rows it reads.

## Decision 4: concurrency (AC-8, AC-19) — schema change

**Migration (Database Architect review):**

```sql
-- finance/migrations/<ts>_add_transactions_version.up.sql   (<ts> > 20261109100000)
SET LOCAL lock_timeout = '3s';
ALTER TABLE finance.transactions ADD COLUMN version BIGINT NOT NULL DEFAULT 0;
-- down (only after the code is rolled back)
SET LOCAL lock_timeout = '3s';
ALTER TABLE finance.transactions DROP COLUMN version;
```

The migration is additive, with a constant default: on PostgreSQL 11 and later it is a catalog change with no table rewrite. It needs no backfill, adds no index, and keeps the existing `CHECK`s. The down migration loses only the counters.

**C1.** The risk is lock queueing: the `ACCESS EXCLUSIVE` lock waits behind any open transaction on the table and blocks everything while it waits. So the migration starts with `SET LOCAL lock_timeout = '3s'` (sqlx runs the file in one transaction), and the deploy retries on `55P03`. Run it in a low-traffic window. The migration is compatible with the old code both ways, so migrate first, then deploy the code.

**Infra write path (`unit_of_work.rs`):**

- `write_transaction`, `Stored::Changed`:
  ```sql
  UPDATE finance.transactions
     SET account_id = $3, amount = $4, occurred_on = $5, description = $6,
         category_id = $7, planting_id = $8, deleted_at = $9, version = version + 1
   WHERE id = $1 AND company_id = $2 AND version = $10 AND deleted_at IS NULL
  ```
  Zero rows means `RepositoryError::Conflict` (409), and the whole commit is rolled back. `direction`, `origin` and `origin_id` are never in the `SET`. The `remove` paths use the same statement: they read the row in the same usecase, so they keep working, and a remove racing a correction gets 409 instead of overwriting it.
- Before the `UPDATE` (when not removing), lock `FOR SHARE` the **saved and the new** account, in id order, and refuse a removed new account (`Conflict`, as `Stored::New`). Locking the saved account too keeps `account remove` (which takes `FOR UPDATE` and checks a zero balance) from deciding on a balance this correction is moving. With a changed `category_id`, call `require_live_category`.
- **Opening date re-check (for S3; C5).** Fold `opening_on` into the same `SELECT deleted_at, opening_on … FOR SHARE`, so it costs no extra round trip. Under that lock, refuse `occurred_on < opening_on` with `Conflict`, but **only** when the row is `New` or when its `occurred_on` or `account_id` changes. Never on a description-, category- or plantio-only edit, and never on a remove. Otherwise a legacy row already earlier than its account's opening (possible today, because `check_date` runs unlocked) could never be edited. The usecase's `check_date` follows the same rule. Without this re-check, a new or corrected row could land before an opening date that S3 moved later in the meantime.
- **C2. Single writer.** `write_transaction` stays the only production `UPDATE finance.transactions`; the company purge's `DELETE` is the only other writer. A test or grep guard fails the build if another `UPDATE finance.transactions` appears outside it and outside test fixtures.
- **C3. A transfer's two rows, in id order.** The usecase puts both sides in `Changes` ordered by `id`, whichever side `{id}` is. Before any `UPDATE`, `write_transaction` locks both with `SELECT … FOR UPDATE … ORDER BY id`. Two corrections started from opposite sides then meet on the same first row: one gets 200, the other 409, never a deadlock. As a backstop, the unit of work maps `40P01` (deadlock) and `55P03` (lock timeout) to `RepositoryError::Conflict` (409).
- **C4. One lock order for every settlement write** (register, remove, offset, correct): title (version `UPDATE`), then settlement(s), then transaction(s) by id, then account locks (taken inside `write_transaction`). The order of `Changes` in the usecase *is* the lock order, so `UpdateSettlementUseCase` pushes title, then settlement, then transaction, as `register` already does. `integration.md` (Concurrency) records this order.
- `write_settlement`, `Stored::Changed`: also `SET account_id, amount, interest, discount, settled_on`. Concurrency is the title's `version` (fact 3). No version column on settlements.
- **A transfer's version.** Both sides start at 0, and every write bumps both in one commit, so they are always equal. The usecase checks `version` against both rows, and the `UPDATE` of each row carries `version = $v`.
- `TransactionData` gains **`version`** (required, `int64`). That covers the get, the list (the extrato), and the register, transfer and remove answers. The change is additive for clients.

## Decision 5: effect on balances and indicators

Nothing is stored, so nothing is recomputed by a job:

| Figure | Why it follows |
|---|---|
| account balance, `balance_after` of every row from the earliest affected date | `ledger` window over live rows (AC-1, AC-5, AC-12) |
| installment `settled`/`open`/`status`/`overdue`, title `open_amount`, `status`, `has_settlements`, list `totals` | `Title` aggregate, saved in the same commit (AC-12, AC-14) |
| category report, expense report "Pago" (by `settled_on`), plantio expenses | read-time queries over transactions/settlements (AC-1, AC-20) |
| `receipt_mismatch` ("Divergência de valor"), `missing_receipt` | set-shaped views over settlements' `net` (`documents.md`); document links are by `settlement_id`, which never changes (AC-20) |
| receiving capacity, harvest position balances | read-time over balances |

Backend QA verifies each row of this table against the spec's examples (Validation).

## Decision 6: audit (AC-10, AC-23)

| Change | Action | Entity / id | before / after | Personal fields | Subjects |
|---|---|---|---|---|---|
| manual lançamento | `finance.transaction.update` | `transaction` / its id | `transaction_json` of the row | `/description` | none (fact: transactions are about no partner) |
| transfer (one record, AC-10) | `finance.transfer.update` | `transfer` / `transfer_id` | `{ transfer_id, out: transaction_json, in: transaction_json }` | `/out/description`, `/in/description` | none |
| settlement | `finance.settlement.update` | `settlement` / its id | `{ settlement: settlement_json, transaction: transaction_json }` | `/transaction/description` | the title's partner, none for a payee-less title |

- Before and after are full snapshots. The audit screen diffs them, which gives "before and after of every changed field" with one shape for all.
- No reason field and no "corrigido" mark (decision 6).
- An update that changes nothing records nothing.
- The transfer record uses entity `transfer` with the `transfer_id`, because one record must be found from either side. The screen's "Ver histórico" for a transfer links to `entidade=transfer&registro={origin_id}`. A manual lançamento links to `entidade=transaction&registro={id}`.
- **Frontend shared change:** `features/audit/lib/audit-labels.ts` gains `transfer: "Transferência"`, `"finance.transaction.update": "Correção de lançamento"`, `"finance.transfer.update": "Correção de transferência"` and `"finance.settlement.update": "Correção de baixa"`. These labels are proposals; the Designer may reword them.

## Decision 7: assistant (MCP) (AC-11, AC-24)

| Operation | Class | Label (preview) | Requirement (`assistant-requirements.txt`) |
|---|---|---|---|
| `finance_transaction_update` | `write_s` | Corrigir lançamento | `finance_transaction_update transaction:update` |
| `finance_settlement_update` | `write_s` | Corrigir baixa | `finance_settlement_update settlement:update` |

- Both go into `SENSITIVE` (`app/src/assistant_operations.rs`). They stay **`closed`** in `assistant-operations.txt` (with label) until the MCP enricher lands, by the catalog's own rule. So the backend and the screens can ship first.
- **Why sensitive.** `finance_transaction_update` can be a transfer correction, and creating a transfer is already sensitive. A settlement correction moves money like `register`.
- **Batches.** `finance_settlement_update` joins the existing exception for settlements: settlements may go together, up to 100 items, and each item counts as a write (AC-24). `finance_transaction_update` goes alone, as other sensitive writes do.
- **Enricher lines** (`backend/mcp/src/enrichers.rs`, MCP owner):
  - Lançamento: before → after of each changed field with names (account, category, plantio). Then the accounts affected, e.g. "Sicredi PJ: +R$ 850,00 · Caixa: −R$ 580,00". A transfer side shows the whole transfer, origin → destination (AC-11).
  - Settlement: partner (or "Sem favorecido"), title, installment, before → after of date, account, amount, interest and discount, and the installment's open amount after (AC-24). The enricher reads `GET /titles/{title_id}` for these and binds the title's `version` in the body. For two items of the **same title** in one batch, it binds `version` only on that title's first item and omits it on the others, because the first item's apply bumps the version. The confirmation hash still binds every body.
- Usecases do not know about the assistant. The assistant's `Actor` goes through the same permission checks.

## Decision 8: permissions

- Add `transaction:update` and `settlement:update` to `finance::PERMISSIONS`, next to their resources (lib.rs and the test `exports_exactly_the_permissions_the_module_doc_lists`), and to the module `CLAUDE.md`.
- **No data migration.** Decision 7 says "the owner's by default, grantable to members". The owner passes `require` already. Existing members get nothing until an owner grants it. No role or integration-key backfill is needed.
- **Labels.** None needed: `permissions.ts` composes "Editar" × "Lançamentos" / "Baixas", which reads "Editar lançamentos" / "Editar baixas" in the members screen. The frontend only adds `useCan("transaction:update")` / `useCan("settlement:update")`.
- Integration keys may carry the new permissions like any catalog entry. There is no special rule, because the money rules are the usecase's.

## Decision 9: answers to the design's open points

| # | Point (Moldura) | Answer |
|---|---|---|
| 1 | `GET /transactions/{id}` of a transfer side needs `transfer_id` and the counterpart account id | **Already there** (fact 7): `origin_id` is the `transfer_id`, and `counterpart_account_id` and `_name` are present on a transfer side. The form sets "Sai da conta" from the side with `direction = out` (its `account_id`, or the `counterpart_account_id` when `{id}` is the In side). `version` is added (Decision 4) |
| 2 | Routes, partial or whole body, concurrency token | `PATCH /transactions/{id}` and `PATCH /settlements/{id}`, **partial**. The token is the transaction's `version` (required) and the title's `version` (optional, always sent by the screen). 409 `conflict` as designed. The transfer accounts are `from_account_id` / `to_account_id` |
| 3 | The extrato row must give the settlement's id | **Already there:** `origin_id` is the `settlement_id` when `origin = settlement` (and `title_id` is present) |
| 4 | Title settlements: offset or not, and whether receipts are attached | **Already there** (fact 8): `kind` (`offset` means no "Editar"), and `documents_count` (> 0 shows "Os comprovantes continuam ligados…"). `documents_count` is `null` when the title's documents are restricted for the caller: then the line is not shown |
| 5 | Names `transaction:update` / `settlement:update`, labels | Kept as proposed. The labels come out of the existing matrix (Decision 8) |

| 6 | (S3, `account-form.md`) The first lançamento's date in `GET /accounts/{id}` | **Added (Delta 1):** `first_transaction_on` (date or `null`), in `GET /accounts/{id}` (`AccountDetailData`, Decision 10) and, since Delta 4, in the `PATCH /accounts/{id}` answer. The helper "Pode ir até {data}…" uses it. The member's 403 and the owner's 422 states match Decision 10's checks 4 and 6 |

Two additions for the design. The "Ver histórico" link of a transfer uses `entidade=transfer&registro={origin_id}` (Decision 6). Q-1 (a) (Delta 2) changes the "Conta removida" state of the settlement dialog and of the lançamento edit page. The account can't be changed and the value fields can't move the net; the page explains instead of forcing a new account. The Designer revises it.

## Decision 10: S3, correcting an account's opening (AC-25 to AC-27)

**Route.** The existing `PATCH /accounts/{id}` (`UpdateAccountBody`) gets no new field. Only the rules of `UpdateAccountUseCase` change.

**Definitions.**
- *Has lançamentos* is the existing `has_transactions`: any row ever on the account, removed ones included. It is the same flag the screen already reads, and it already locks the kind.
- *First lançamento* is the earliest `occurred_on` among the account's **live** rows. A removed row constrains nothing.

**Checks, in order:**

| # | Check | Answer |
|---|---|---|
| 1 | not owner and no `account:update` | 403 `forbidden` (as today) |
| 2 | no such account in the company | 404 `not_found` (as today; a removed account stays as today) |
| 3 | `kind` changes and the account has lançamentos | 422 `account_has_transactions`, "O tipo da conta não pode mudar depois do primeiro lançamento." (AC-26; the message narrows to the kind) |
| 4 | `opening_balance` or `opening_on` changes, the account has lançamentos, and the actor is not the owner | 403 `forbidden`, "Só o dono pode corrigir o saldo inicial ou a data de abertura de uma conta com lançamentos." (AC-27) |
| 5 | `opening_balance` above the cap | 422 `invalid` on `opening_balance` (as today) |
| 6 | the new `opening_on` is after the first lançamento | 422 `account_has_transactions` with `field: "opening_on"`, "A data de abertura não pode ficar depois do primeiro lançamento ({dd/mm/aaaa})." (AC-26) |

- Before the first lançamento, everything works as today with `account:update`.
- The `opening_balance` can be corrected at any time to any value, negative included (it is already allowed to be negative). No lançamento, settlement or title changes. The balance and every `balance_after` shift by the difference because they are computed (AC-25).
- The audit is the existing `finance.account.update` record, with `account_json` before and after (AC-27). Nothing new is needed.

**Infra (`write_account`, `Stored::Changed`).** It keeps its `FOR UPDATE` lock and its version check. It replaces "reshaped and has transactions → `Conflict`" with:
- kind changed and any row exists (`EXISTS`, no longer `count(*)`) → `Conflict`;
- `opening_on` changed and `EXISTS (SELECT 1 FROM finance.transactions WHERE account_id = $1 AND deleted_at IS NULL AND occurred_on < $new)` → `Conflict`. This uses `transactions_account_idx` and stops at the first hit; prefer it to `MIN`.

The `opening_balance` alone needs no row check, and the `SUM` scan runs only for a kind change, an `opening_on` change, or a remove. `FOR UPDATE` here and the `FOR SHARE` taken by every new or corrected transaction (Decision 4, with its opening-date re-check) serialize the two. So a correction can't place a row before the new opening date, and the opening can't move past a row being written.

**Response field (Delta 1).** `first_transaction_on: date | null` is the first live lançamento's date: `(SELECT MIN(occurred_on) FROM finance.transactions WHERE account_id = $id AND deleted_at IS NULL)`.
- It appears in **`GET /accounts/{id}` and in the `PATCH /accounts/{id}` answer** (Delta 4, as implemented), as the schema `AccountDetailData` (= `AccountData` + `first_transaction_on`) in `AccountDetailBody`.
- The list, register and remove answers keep `AccountData` unchanged, and `select_accounts` gets no subquery.
- The only consumer is the account form (`account-form.md`), which opens with `GET /accounts/{id}` and uses it for the helper "Pode ir até {data}." and its own check. The API's 422 stays the authority.
- `has_transactions` keeps its meaning.
- No new index. A partial index `(account_id, occurred_on) WHERE deleted_at IS NULL` is added only on measured evidence (DBA §6).

**Assistant.** `finance_account_update` stays `write`. Its requirement stays `account:update`, and the owner-only part is checked by the usecase (the gate checks only the unconditional part; see fact 10). Enricher (MCP owner, recommended): when `opening_balance` changes on an account with lançamentos, the preview adds "O saldo da conta e de todos os lançamentos muda em {+/−R$ diferença}."

**Concurrency.** `PATCH /accounts/{id}` takes no client `version`, as today. Two owner corrections at the same moment are serialized by the account's version (the second gets 409). A stale form overwriting a newer opening balance is accepted as today's behaviour for accounts, because only the owner can make the change. Adding an optional `version` is a later, additive option.

## Decision 11: S4, many settlements through the assistant (AC-28 to AC-33)

**No new API route and no batch screen** (AC-33). The batch is the assistant's existing confirmation batch, with one `finance_settlement_update` item per settlement, each through `UpdateSettlementUseCase` (S2) with all its checks (AC-30).

| Rule | How |
|---|---|
| ≤ 100 items per batch (AC-29) | the existing limit (`assistant-confirmations.md`: more than 100 answers 429, nothing registered). The tool's description tells the model to split larger sets into several previews |
| settlements together | `finance_settlement_update` joins the settlements' exception to "sensitive writes go alone". **A batch of corrections holds only `finance_settlement_update` items** (Delta 5): it is never mixed with `finance_settlement_register` or `_remove`. A mixed batch is refused at the preview, and nothing is registered. The register and remove batches stay as they are |
| each item a write (AC-29) | the existing per-item write counting |
| per-item result (AC-30) | `apply_confirmed` already answers each item `done` / `failed` / `unconfirmed` / `pending`. A refused item (`settlement_exceeds_installment`, `settlement_is_offset`, 409 `conflict`, `invalid` on `settled_on`) is `failed` with the API's message, and the others go on. Items are separate commits: there is no all-or-nothing, as AC-30 asks |
| permission (AC-31) | the gate checks `settlement:update` per item from the requirements fixture, and the usecase checks it again |
| audit (AC-31) | one `finance.settlement.update` per item, with the assistant mark the confirmation header already adds (as for every assistant write) |
| two items on one title | the enricher binds the title `version` on the first item of each title only (Decision 7). They apply in order, so a later item sees the first item's result |
| the title of each item (Delta 5) | every correction block of the preview ends with the line "Id da conta a pagar/receber: {title_id}". It is part of the summary the confirmation hash binds, so the apply reads the title from the confirmed summary, not from the model. A changed or missing line changes the hash, and the API refuses the confirmation. **Fail-closed:** an apply item `PATCH /settlements/{id}` whose summary has no such line refuses the whole batch ("O lote mudou depois da prévia. Gere uma nova prévia."), with nothing sent |
| an earlier item of the same title did not end `done` (Delta 5) | every later item of that title is **`pending`** (it can be sent again), never applied, with the reason "Parou: a correção anterior deste título não foi aplicada". An item without the bound `version` is applied only after its title's first item answered `done` in this apply, so a correction never reaches a title without the version check. Sent again, the batch resumes from the first non-`done` item with the same confirmation, as `pending` items are today |
| the same settlement twice in a batch (Delta 5) | refused at the preview ("Item {n}: Esta baixa aparece mais de uma vez no lote. Junte as mudanças dela num item só."), nothing registered |
| an offset settlement in the batch (Delta 5) | refused **at the preview**. The enricher sees `kind = offset` in the `GET /titles/{id}` it already reads, and the whole batch preview is blocked (`ready: false`, `check: { code: "settlement_is_offset", message }` with the API's text naming the parcela; `apply: null`; nothing registered). The member asks again without it. At the apply, `settlement_is_offset` (a race) stays `failed` |

**Preview (AC-28), in the MCP enricher for `finance_settlement_update`:**
- Per item: partner (or "Sem favorecido"), title, installment, before → after of each changed field among "Data do pagamento", account, amount, interest and discount, and the installment's open amount after.
- Batch lines: the number of settlements. For each account touched, the net change of its balance: the old account loses the saved `net` (signed by the title's direction) and the new one gains the new `net`. When only the date changes, the line says the balance at the end doesn't change. These lines are computed by the MCP from the reads it already makes (`GET /titles/{id}` per distinct title and `GET /settlements/{id}`), with no new API read.
- The "open amount after" of items of the same installment is computed in sequence in the preview, so the total matches what the apply will give.
- The last line of each block is "Id da conta a pagar/receber: {title_id}" (Delta 5). It is what binds the item to its title at the apply.

## Decision 12: the payment-date warning (AC-32)

This applies to the register **and** the correction of a settlement, for one item or many:

**The wording source** is `frontend/docs/design/system/assistant-texts.md`, section 15.1, by the Designer (design worktree, 2026-11-09). This ADR fixes only where each text lives:

- **OpenAPI (backend, finance `infra/http`).** The `settled_on` description in `RegisterSettlementBody` and `UpdateSettlementBody` is the guidance of §15.1 verbatim: English, plus the quoted pt-BR sentence the model must say. The operation descriptions of `finance_settlement_register` and `finance_settlement_update` each add §15.1's one sentence. The MCP catalog reads these descriptions (`backend/mcp/src/catalog.rs`). This is a description-only change to `openapi.json`, and clients are unaffected.
- **MCP (`backend/mcp/src/enrichers.rs`).** These are the preview lines and labels of §15.1:
  - the register line "Dá baixa de {valor} na parcela {n} de {parceiro} · Data do pagamento: {data} · Conta: {conta}";
  - the correction block, with only the changed fields and "Falta na parcela depois";
  - the batch header "Corrige {n} baixas" / "Dá baixa em {n} parcelas" and the per-account lines "{conta}: o saldo sobe/cai R$ …" (Decision 11);
  - the post-apply "Corrigidas: {n}" / "Não corrigidas: {n}", with each refused item's parcela and API message.
- **Display contract (Delta 5).** The final texts of §15.1 (design worktree, as committed) are the **display contract** of the assistant's settlement previews and results. The MCP uses them verbatim. A change of wording is a design change through the Designer, not an MCP choice, and the MCP's tests assert them. The title-id line "Id da conta a pagar/receber: {title_id}" was added by the MCP without a design text (the Designer was told by CR): its label may change through the Designer, as long as the line keeps the id the apply reads.
- The screens keep "Data da baixa". Both labels mean `settled_on`.
- **Due-date line (Delta 2, Q-2 (a), MCP only).** When an item's resulting `settled_on` equals its installment's `due_on`, the preview of `finance_settlement_register` and `finance_settlement_update` (single and batch) adds under that item §15.1's non-blocking line: "Atenção: a data do pagamento é igual ao vencimento da parcela. Confira no extrato do banco." It is computed from the title the enricher already reads. It blocks nothing and has no API change. The note's issue date is not checked.
- No API behaviour changes: the server can't tell a note date from a payment date.

## Affected modules and files (owners)

| Area | Change | Owner |
|---|---|---|
| `backend/crates/finance` | enterprise methods, two usecases, two routes, the write paths, the migration, `TransactionData.version`, `AccountDetailData.first_transaction_on` (get and PATCH by id, Delta 4), the account update rules (S3), the `settled_on` descriptions (Decision 12), `PERMISSIONS`, docs (`accounts-and-transactions.md`, `titles-and-settlements.md`, `integration.md` Concurrency/Audit, `CLAUDE.md` permissions) | backend-dev (finance) |
| `backend/app`, `backend/assistant-operations.txt`, `openapi.json` | requirements fixture, `SENSITIVE`, catalog lines (`closed` first), OpenAPI regen | backend integration |
| `backend/mcp` | enrichers (correction previews, batch lines of S4, the opening-balance line of S3, "Data do pagamento" in register and correction, the due-date line of Delta 2), the settlements' batch exception extended to `_update`, catalog copy, `write_s` switch | MCP owner (after the backend) |
| `frontend/src/features/finance` | edit page, settlement dialog, extrato menu, title page, account form (opening fields for the owner once the account has lançamentos, S3) | frontend-dev (finance) |
| `frontend/src/features/audit/lib/audit-labels.ts`, `src/lib/api/schema.ts` | labels (Decision 6), regen | frontend integration |

**Sequencing and parallel work.** This contract is the meeting point:

- E0: the DBA reviews Decision 4.
- E1 (backend, finance) and F1 (frontend, MSW from the YAML) run in parallel. S1, S2 and S3 are independent in behaviour. They all touch `unit_of_work.rs` (the write paths and the locks of Decision 4), so they run as tasks of one finance owner, one after the other. The user's priority order is S2, S3, S1.
- S4 has no backend code of its own beyond S2 and Decision 12's OpenAPI texts. It is the MCP owner's task after S2 lands.
- The backend integration then lands `openapi.json`, the catalog lines, and the requirements.
- The frontend integration regenerates `schema.ts` and swaps MSW for the real API.
- The MCP enricher comes last.

## Validation expectations

- **Usecase tests (fakes).** Every row of both check tables, and the spec's examples AC-1, AC-5, AC-12 and AC-14 with balances and statuses asserted. A transfer is corrected from its In side. No-change bodies write nothing. Audit shapes and personal paths follow Decision 6. Owner vs member for each permission, and `:create`/`:delete` alone are refused. Removed saved account (Delta 2): date, description, category and plantio pass; amount or account fails; a settlement's interest/discount passes only with the same net. A transfer with one removed side refuses the amount and **both** sides' accounts, and accepts only date and description.
- **Postgres tests.** A stale `version` gives 409 and nothing written. Two concurrent corrections of one row give one 200 and one 409. A correction racing `account remove` either fails, or the remove sees the new balance. A settlement correction racing a title update gives 409. The `CHECK`s still hold. `balance_after` is right after a date move across other rows.
- **DBA (C3, C5, §9).** Two concurrent corrections of one transfer from opposite sides give one 200, one 409 and zero `40P01`. The opening-date race is tested. A legacy row earlier than its account's opening still accepts a description-only edit and a remove. A guard test ensures no other `UPDATE finance.transactions` exists (C2). After deploy, `SELECT count(*) FROM finance.transactions WHERE version <> 0` = 0.
- **S3.** AC-25 with 168 rows: the balance and every `balance_after` shift, and no other row changes. The opening date can move to the first live row's date and fails a day later with the date in the message. The kind stays locked. A member with `account:update` gets 403 on the opening fields with lançamentos and keeps working without them. An opening date racing a new transaction or a correction ends with one 409 and no row before the opening.
- **S4 (MCP tests).** A batch of 30 with different dates and accounts. The per-account lines are checked. 101 items are refused. One failed item leaves the items of **other** titles done, and the later items of its own title `pending` (Delta 5). Two items of one title both apply when the first ends `done`. Every block carries the title-id line, and an apply item without it sends nothing. An offset, a duplicated settlement, and a batch mixed with register or remove are refused at the preview. The "Data do pagamento" wording appears in register and correction previews. The due-date line appears only when `settled_on` = `due_on`, in single and batch previews, and never blocks.
- **HTTP.** The OpenAPI matches the YAML (names, required fields, error codes). Unknown fields give 400.
- **Frontend.** MSW handlers from the YAML examples, covering 200, 409, 422 (each code) and 404.
- **Security QA.** Company isolation on every read: transaction, counterpart, settlement, title, accounts, category, plantio. Permission gates. The audit marks typed text.

## Business questions (decided 2026-11-09)

- **Q-1. A row whose saved account was removed:** user chose **(a)**. See Delta 2 and checks 8a / 6a.
- **Q-2. The assistant's due-date line:** user chose **(a)**. See Decision 12 and Delta 2.
- **Q-3 (confirmation, no decision needed).** Moving a manual lançamento's date or account changes plantio expenses and reports retroactively, as AC-1/AC-2 intend. There is no `finance` or `farming` period close today (decision 5).

## Consequences

- Corrections are in place and cheap, and every figure follows, because nothing is stored.
- `finance.transactions` gets a `version`, and its write path now updates columns. Every existing `Changed` writer (removes) goes through a version check: a remove racing a correction gets 409 instead of a lost update.
- Settlement writes on one title serialize on the title's version, so an unrelated title edit can collide with a settlement correction (409, retry). Titles already accept this for `POST /settlements`.
- The assistant's settlement batches correct many settlements (S4) without a new route. A screen batch remains a later, additive option: a `POST /settlements/corrections` running each item through `UpdateSettlementUseCase` with per-item results.
- S3 makes the opening date a moving lower bound. Every transaction write re-checks it under the account lock (Decision 4), which costs one extra column read per write.

## Delta 1 (2026-11-09): Database Architect review (approved with conditions)

Source: `inbox/reports/dba-review-adr-0022.md` (review of 6401df1b). None of the conditions changes the design. All of them are binding on E1 and are folded into the decisions above:

| Cond. | What | Where |
|---|---|---|
| C1 | `SET LOCAL lock_timeout = '3s'` at the start of the up and down migrations; the deploy retries on `55P03`; low-traffic window; migrate before the code; timestamp > 20261109100000 | Decision 4, Migration |
| C2 | `write_transaction` stays the only production `UPDATE finance.transactions`, with a guard test | Decision 4 |
| C3 | a transfer's two rows locked `FOR UPDATE` and updated in id order; `40P01` and `55P03` mapped to 409 | Decision 4 |
| C4 | one lock order: title → settlement(s) → transaction(s) by id → accounts, for register, remove, offset and correct; recorded in `integration.md` | Decision 4 |
| C5 | (a) the opening re-check only for a new row or a changed date or account, never for other edits or a remove; folded into the same `FOR SHARE` select. (b) **Before S3 ships**, run read-only on a production replica: `SELECT count(*) FROM finance.transactions t JOIN finance.accounts a ON a.id = t.account_id WHERE t.deleted_at IS NULL AND t.occurred_on < a.opening_on;`. Expect 0; if > 0, the PO decides before S3 is enabled (needs the user's authorization to read production) | Decisions 4 and 10 |

Other changes taken from the review:
- `write_account` uses `EXISTS` for both checks and skips the `SUM` scan when only the opening balance changes.
- `first_transaction_on` is only in `GET /accounts/{id}` (`AccountDetailData`); Delta 4 adds the `PATCH /accounts/{id}` answer. The list and the other account answers are unchanged, and `select_accounts` gets no subquery. Reason: the account form, its only consumer, reads by id. This costs nothing on the list, which already scans every account's rows.

Contract: `0022-finance-entry-correction.openapi.yaml` was updated to match (`AccountDetailData` / `AccountDetailBody` on `GET /accounts/{id}`; `AccountData` unchanged).

## Delta 2 (2026-11-09): the user's decisions Q-1 (a) and Q-2 (a)

**Q-1 (a): a row whose saved account was removed.** An account is removed only with zero balance, and its rows stay. A correction must never leave a removed account with a balance.

| Row | Allowed | Refused: 422 `invalid` on `account_id`, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." |
|---|---|---|
| manual lançamento | `occurred_on`, `description`, `category_id`, `planting_id` | `account_id` or `amount` changes |
| transfer (one or both sides on a removed account) | `occurred_on`, `description` | `amount`, or **either** side's account (`from_account_id` / `to_account_id`) changes: both sides are locked (spec AC-34, canonical; design) |
| settlement | `settled_on`; `interest` / `discount` when the net stays the same | `account_id` or `amount` changes, or the net changes |

- **Where it is checked.** The usecase checks it after loading the saved account with `find_any` (it includes removed accounts), as checks 8a / 6a. `{nome}` is the removed account's name.
- **Infra backstop** in `write_transaction`: the saved account is already locked `FOR SHARE` (Decision 4). If it is removed and the row's `account_id` or `amount` changes, answer `Conflict`. For a transfer, the usecase refuses an account or amount change on **both** rows when either side's saved account is removed. The backstop sees only each row's own saved account. It therefore catches an amount change, which touches both rows, and an account change on the removed side. An account change on the live side alone is refused by the usecase only.
- **Correction (2026-11-09, aligned to spec AC-34 and the design).** The first text of this Delta allowed the live side's account to change in a transfer with a removed side. That was wrong. Both sides' account and the amount are locked; only `occurred_on` and `description` change.
- **The opening re-check** (C5) still applies when the date changes.
- **Screens (Designer to revise).** The edit page and the settlement dialog show the removed account as a `LabeledValue` "{nome} (removida)". Account and value are locked, with the message above as help. Other fields stay editable. For a settlement, interest/discount may change only when the net stays the same: the screen can pre-check this, and the API is the authority.
- **Contract:** the 422 example `removed_account` was added to both PATCH routes in the YAML. The routes and bodies did not change.

**Q-2 (a): the due-date line.** This is MCP-only; Decision 12 holds the text and the condition. No backend or frontend change.

## Delta 3 (2026-11-09): names of removed accounts (additive, asked by the frontend)

The Q-1 (a) message and the "{nome} (removida)" state need the saved account's name even when it was removed.

**Contract.** `account_name` in `SettlementData` (and so in `TitleSettlementData`), and `account_name` and `counterpart_account_name` in `TransactionData` (in `TransactionBody`), carry the account's name **also when the account is removed**. They are `null` only when no account with that id exists in the company. The guarantee holds wherever these schemas appear:
- `GET`, `POST` and `PATCH` of transactions and settlements;
- the transaction and settlement lists;
- the settlements in `GET /titles/{id}`.

They share one label loader, so one rule applies everywhere. Field names, types and nullability are unchanged. The frontend tells a removed account from a live one by its absence from `GET /accounts` (live accounts only), as the design already does. No new flag is added.

**Code.** [fact, @ ffdcf5c8] `AccountRepository::names` (`SELECT id, name FROM finance.accounts WHERE company_id = $1 AND id = ANY($2)`) has no `deleted_at` filter. So the Postgres path probably already behaves this way.

The change is to make it contractual:
- `load_labels` must not filter removed accounts;
- the fake repository must match;
- usecase and HTTP tests assert the name for a removed account, for a settlement, a manual lançamento, and a transfer side whose counterpart is removed;
- the OpenAPI field descriptions say it.

The transfer answer built by `TransactionData::transfer_side` uses live accounts only, so nothing changes there.

**Q-1 message.** The 422 `{nome}` is the removed account's name, read with `find_any` in the usecase (Delta 2). It is the same name the screen now shows.

## Delta 4 (2026-11-09): as implemented in E1/S3 (`wt/be-finance-entry-correction`)

**`first_transaction_on` in the PATCH answer.**
- `PATCH /accounts/{id}` answers `AccountDetailBody` (`AccountData` plus `first_transaction_on`), like `GET /accounts/{id}`. This is additive: the existing fields are unchanged.
- The Maestro decided to keep it, which closes CR L2 by recording it here. The frontend still re-reads the detail (`GET /accounts/{id}`) after the PATCH, and the PATCH answer carries the same value.
- Cost: one `MIN(occurred_on)` over one account's live rows, per update, in the same request. The list (`select_accounts`) is still untouched.
- The YAML fragment is updated to match.

**`shared_kernel` error variants (additive; reviewed in `inbox/reports/prancheta-shared-kernel-review.md`).** Decision 10's errors are carried by two new `UseCaseError` variants. Their bodies are exactly what this ADR already specified.
- **Check 3** (the kind) and **check 6** (`opening_on` after the first lançamento): `UseCaseError::FieldRule { code: "account_has_transactions", field, message }`, giving 422 `{ code, message, field }`. `field` is `kind` or `opening_on`.
  - It is built with `UseCaseError::from(rule).on_field(…)`, so the entity keeps returning `DomainError::Rule` and the usecase names the field.
- **Check 4** (opening fields, a member who is not the owner): `UseCaseError::ForbiddenBecause { permission: "owner", message }`, giving 403 `forbidden` with Decision 10's message instead of the generic one.
- `DomainError`, `DomainError::Rule` and `UseCaseError::Forbidden` keep their shape and bodies. `ErrorBody` (`field` was already optional) does not change.
- The rule from now on:
  - `Invalid` is for a malformed value.
  - `FieldRule` is for a business rule tied to one input field, with its own code.
  - `ForbiddenBecause` is for a refusal the screen must explain.
  - The kernel docs (`errors-and-http.md`, `backend/docs/http.md`) are the reference.

## Delta 5 (2026-11-10): S4 batch rules (Decisions 7, 11 and 12)

1. **Same title, an earlier item not `done`.** For a title with several items in one batch, only the first one carries the title's `version` (Decision 7). If that item, or any earlier item of the same title, ends `failed`, `unconfirmed` or `pending`, every later item of that title answers **`pending`** ("Parou: a correção anterior deste título não foi aplicada"). It can be sent again with the same confirmation and is never applied. An item without the `version` is applied only after its title's first item answered `done`. A correction therefore never runs without the concurrency check. Items of other titles go on.
   - **How the apply knows the title:** every correction block of the preview ends with "Id da conta a pagar/receber: {title_id}", a line of the summary the confirmation hash binds. The apply reads the id from the confirmed summary, so the model can't alter it without changing the hash. **Fail-closed:** an apply item `PATCH /settlements/{id}` without that line refuses the whole batch ("O lote mudou depois da prévia. Gere uma nova prévia."), nothing sent.
2. **Offset in a batch.** An offset settlement (`kind = offset`) is refused **at the preview**, and it blocks the whole batch preview (`ready: false`, `settlement_is_offset`, `apply: null`, nothing registered). The member asks again without it. At the apply, a race still gives `failed` for that item.
3. **No mixing.** A batch of `finance_settlement_update` items holds no `finance_settlement_register` or `_remove` item. A mixed batch is refused at the preview. This replaces Decision 11's earlier "may be mixed".
4. **§15.1 as display contract.** The final texts of `assistant-texts.md` §15.1 are the contract for the assistant's settlement previews and results, used verbatim and asserted in the MCP's tests. The title-id line of item 1 has no design text yet: its label may change through the Designer, the id stays.
5. **The same settlement twice in a batch** is refused at the preview ("Item {n}: Esta baixa aparece mais de uma vez no lote. Junte as mudanças dela num item só."), so the sequence of "Falta na parcela depois" stays unambiguous.

Owner: the MCP developer (`corrections.rs` / `writes.rs`, with tests for 1, 2, 3 and 5). No API change. As built and reviewed in `wt/mcp-finance-correction` (`inbox/reports/cinzel-mcp-finance-correction.md`, QA BE and CR deltas of 2026-11-10).
