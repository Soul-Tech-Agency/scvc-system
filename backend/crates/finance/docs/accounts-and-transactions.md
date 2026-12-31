# Accounts and transactions

## Entities

### Account

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among accounts and cards not removed; never a full card number (`docs/cards.md`) |
| kind | `AccountKind` | `Bank`, `Cash` or `Card` |
| bank | `Option<BankDetails>` | required for `Bank`, absent for `Cash` and `Card`: `bank_code` (e.g., `001`), `branch`, and `number`, all required |
| opening_balance | `i64` | cents; can be negative |
| opening_on | `NaiveDate` | the date of the opening balance; no transaction before it |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove`, cleared by `restore` |

The balance is never stored: it is `opening_balance` plus the account's transactions not removed, computed in `get` and `list`.

Period close (#129): an account may be closed per month; while it has a closed month, no transaction, transfer side or settlement of it dated up to the end of its last closed month (earlier months included, Q-31) is created, changed or removed, its `opening_balance` and `opening_on` don't change, and no account opens in a closed month (`period_closed`; see The finance lock in `docs/period-close.md`).

### Transaction

Money in or out of an account.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| account_id | `Uuid` | an account of the company, not removed |
| direction | `CashDirection` | `In` or `Out` |
| amount | `i64` | cents; greater than 0 |
| occurred_on | `NaiveDate` | not before the account's `opening_on`, nor after today in Brasília, transfers included (`invalid`, "A data não pode ser depois de hoje."; FIN-P1, user 2026-12-29); checked as the date or the account is set, so a row saved before the rule keeps its date |
| description | `String` | required |
| origin | `TransactionOrigin` | `Manual(category_id)`: typed by the user, with an `Income` category for `In` or an `Expense` one for `Out`; `Settlement(settlement_id)`: created by a settlement, whose title carries the category; `Transfer(transfer_id)`: one side of a transfer between accounts, both sides with the same `transfer_id`; `Intercompany(payment_id)`: the `Out` of another company's payment with this company's offered account (ADR 0025), removed or corrected only through the payment (`transaction_from_intercompany_payment`, `docs/intercompany-payments.md`) |
| planting_id | `Option<Uuid>` | only on a manual `Out`: the `farming` plantio it is an expense of; set by `register` and by `update` (set, changed, or cleared; see `docs/planting-expenses.md`) |
| version | `i64` | concurrency token (ADR 0022): 0 when created, bumped by every changed write (a correction or a remove); a transfer's two sides are always bumped together |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove`: a reversed one stays in the statement, marked, and counts as zero |
| reversal_reason | `Option<String>` | why a person reversed it; `None` when nobody said |

### Value objects

- `AccountKind`: `Bank`, `Cash` or `Card` (Cartão, ADR 0025 S2). Stored as `bank` / `cash` / `card`. A card is an ordinary account: no bill, closing or due day (#47); it counts in the receiving capacity "Caixa" like any account; paying the bill is a transfer from a bank account to the card. Migration `20261111170000_allow_card_accounts` is forward-fix only once the first card row exists: its down refuses while any card exists (soft-removed included), and an older binary cannot decode `card`, so a rollback of the app means removing or fixing the card first.
- `CashDirection`: `In` or `Out`. Stored as `in` / `out`.
- `TransactionOrigin`: `Manual(category_id)`, `Settlement(settlement_id)`, `Transfer(transfer_id)`, `Intercompany(payment_id)`, or `CardBill(payment_id)` (either side of a card bill's payment, `docs/card-bills.md`). Stored as `origin` (`manual` / `settlement` / `transfer` / `intercompany` / `card_bill`), `origin_id` (`NULL` for `manual`), and `category_id` (only for `manual`).

## Usecases

### Account

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `account:create` | name unique within the company; bank details required for `Bank`, absent for `Cash` and `Card` (422 `invalid` on `bank`) |
| get / list | owner or `account:read` | with the balance; `list` is ordered by `name, id`, and `kind` keeps only the accounts of that kind, while `meta.totals` stays of the whole company |
| update | owner or `account:update` | the name and the bank details at any time; before the first transaction (`has_transactions`, removed rows included) also `kind`, `opening_balance`, and `opening_on`. After it (ADR 0022, S3), in this order: the `kind` never changes (`account_has_transactions`, `field: kind`); `opening_balance` or `opening_on` change by the owner only (403 `forbidden`, "Só o dono pode corrigir o saldo inicial ou a data de abertura de uma conta com lançamentos."); `opening_balance` takes any value under the cap (negative included) and every balance follows, no row changes; `opening_on` may move up to the first live transaction's date (`account_has_transactions`, `field: opening_on`, "A data de abertura não pode ficar depois do primeiro lançamento ({dd/mm/aaaa})."). The audit is `finance.account.update`, before and after. Under its `FOR UPDATE`, `write_account` refuses (409) a kind change when any row exists and a new `opening_on` after a live row (`EXISTS`); a new or moved transaction re-checks its account's `opening_on` under its `FOR SHARE`, so the two never cross |
| remove | owner or `account:delete` | only with a zero balance (`DomainError::Rule` with code `account_has_balance`) and with no card debiting it (`account_has_card`, `docs/cards.md`) |
| list removed | owner or `account:delete` | `GET /accounts/removed`: the removed accounts, the latest removed first, with the balance, the `version` the restore expects, and `shared` (it still has a live offer to another company, which the restore withdraws; never which company) |
| restore | owner or `account:delete` | `POST /accounts/{id}/restore` with `version` (required): clears `deleted_at` and sets `restored_at` (the account keeps taking no write that touches a transaction in a closed month of the company, as while it was removed, `docs/period-close.md`), so the account is back in every list and total with the transactions it had. Checks in order: permission; 404 for a live, unknown, or other company's account; a stale `version` answers 409 `conflict`; a live account or card with the same name answers 409 `account_name_in_use`. Any balance is accepted. The account comes back without sharing: its live offers to other companies are withdrawn in the same commit, so an integration key gets 403 when there is one (`docs/sharing-links.md`). No transaction changes, so it is free of the period lock, as `remove`. Audit `finance.account.restore`, before and after. Closed to the assistant |
| purge | owner only | only for an account without transactions; its offers to other companies, withdrawn ones included, are deleted in the same commit, before the account (`docs/sharing-links.md`) |
| transfer | owner or `transaction:create` | `TransferBetweenAccountsUseCase`: from one account to another of the company, with amount, date, and description; creates two transactions (`Out` and `In`) with origin `Transfer` and the same `transfer_id`; with an `Idempotency-Key`, the same request again answers the transfer it saved (see Routes) |

### Transaction

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `transaction:create` | a manual transaction, with its category, and, for an `Out`, optionally its plantio; with an `Idempotency-Key`, the same request again answers the transaction it saved (see Routes) |
| get / list | owner or `transaction:read` | `list` is ordered by `occurred_on DESC, created_at DESC, id DESC`; filters: `account_id`, a period, `direction`, `category_id`, `planting_id`; `include_reversed=true` also lists the reversed manual ones and transfers (`deleted_at` set, their `balance_after` the balance without them), those removed before FIN-P6 included; the entry of a reversed payment isn't listed (the payment shows in its bill); without `payroll:read`, the entry of a payroll payment between companies, or of a settlement of its debt, says "Pagamento de pessoal" (`docs/intercompany-payments.md`, Payroll texts); to who may not see each person's pay (#158), every payroll entry stays with only its date, amount, account and balance (`payroll_hidden`), isn't found by category or plantio, and by its id is `not_found` in `get`, `update` and `remove` (`docs/routes-and-permissions.md`) |
| remove | owner or `transaction:delete` | the reversal of a wrong entry (FIN-P6, user 2026-12-29: only reversed, with a reason, never erased from the statement): a manual one, or a transfer's side, which reverses both sides. The body's `reason` (10 characters or more, `invalid` on `reason`) stays with the entry, in the audit (`reversal_reason`, a personal field) and in the export. A call without it is refused, whoever makes it (`REVERSAL_REASON_REQUIRED`, `usecases/transaction/remove.rs`, on); an entry reversed while it was still optional may have none. Every balance, report, closing and reconciliation leaves a reversed entry out; one from a settlement is removed only with it (`DomainError::Rule` with code `transaction_from_settlement`); the entry of a live advance on a contract is neither removed nor given another category or a plantio (`transaction_of_contract_advance`, or `invalid` on `planting_id`, `docs/contracts.md`, Advances) |
| update | owner or `transaction:update` | `PATCH /transactions/{id}` with `version` (required) and the fields that change: `description`, `category_id` and `planting_id` (`null` clears) of a manual one, `description` of a transfer, addressed by either side (both rows change in one commit). **What moves a balance is never corrected (FIN-S7):** another account, amount, date or direction is 422 `transaction_edit_ended`, "Conta, valor, data e entrada ou saída de um lançamento não são mais corrigidos. Estorne o lançamento e registre outro."; the same value as the saved one is accepted, for screens of earlier versions that send the whole form. Checks in order: permission; 404 for a removed, unknown, or other company's row; a settlement's row answers `transaction_from_settlement` ("Este lançamento é de uma baixa: estorne a baixa e registre outra."); a stale `version` (a transfer: either side's) is 409; a field of the other shape is `invalid` ("Este campo não vale para este tipo de lançamento."); then the money; a new category must be the company's and live (404); `category_kind_mismatch`; description and plantio as `register`. A row on a removed account takes the same three fields. A body that changes nothing writes nothing. Closed to the assistant. Answers the side addressed, as `get` does, with the new `version`. Audit: `finance.transaction.update` (entity `transaction`) or one `finance.transfer.update` (entity `transfer`, the `transfer_id`), see `docs/integration.md`. Corrections made before FIN-S7, and their audit, stay as they are |

## Undoing on a removed account (user, 2026-12-26)

An entry of a removed account keeps the account's balance until the account is restored. Every write that removes a transaction of it answers 422 `invalid` on `account_id`, "A conta {nome} foi removida. Para desfazer este lançamento, restaure a conta antes.", and writes nothing: a manual transaction, a transfer when either side's account is removed, a settlement's estorno, the undoing of a card bill's payment made from it, and the reversal of a payment between companies (`docs/intercompany-payments.md`). Restoring the account allows it again. It is checked last, after a closed month (`period_lock::check_undone_accounts`), and again by the unit of work with the account's row locked `FOR SHARE`: a removal saved in between answers 409 `conflict`. A removed card keeps `card_removed` (`docs/card-bills.md`). A barter offset and a "Não cobrar" have no account and aren't refused by this.

## Routes

- `POST /transactions` takes an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): 200 for the same key and body again. A caller with `transaction:read` gets the transaction as it is now; without it, as it was registered (`Transaction::as_registered`), with `balance_after` `null`.
- `POST /accounts/{id}/transfer` takes an optional `Idempotency-Key` too, one for both sides: 200 for the same key, source account and body again. A caller with `transaction:read` gets both sides as they are now; without it, as they were registered, the name of an account purged since being `null`. A transfer removed since answers `idempotency_record_removed`.
- A transaction carries `balance_after`, the account's balance after it (the opening balance plus the account's transactions not removed up to it, by `occurred_on`, `created_at`, then `id`), `title_id` and `card` (`docs/cards.md`) for a settlement's transaction, and `counterpart_account_id` and `counterpart_account_name` for a transfer's side, and `version`. In the list, a reversed one also carries `reversal_reason`, absent when nobody said, and only for a user with `change_record:read`, never an integration key or the assistant. `account_name` and `counterpart_account_name` carry the name also when the account was removed (own company only; ADR 0022 Delta 3). A settlement's transaction carries its title's category as `category_id`, and the `category_id` filter finds it too. `POST /accounts/{id}/transfer` takes `to_account_id`, `amount`, `occurred_on`, and `description`, and answers both sides. An account carries its `balance` and `has_transactions`; `GET /accounts/{id}` and `PATCH /accounts/{id}` also carry `first_transaction_on`, the first live transaction's date (`null` when none; the latest allowed `opening_on`), and the list doesn't (DBA review of ADR 0022).
- For the assistant only (#111 AC-8c, Security F-5, user 2026-12-12), `GET /transactions` also answers `period_balances`: one `{ account_id, account_name, opening, closing }` per account not removed (only `account_id`'s when that filter is given), by name then id, in cents. `opening` is the account's balance before every transaction dated `from` (without `from`, its opening balance) and `closing` its balance after every transaction dated up to `to` (without `to`, all of them); both count every transaction not removed, payroll ones included, and `direction`, `category_id` and `planting_id` don't change them. The MCP drops every `balance_after` the assistant would get (consecutive ones would show each payroll transaction it hides), so these are the only balances of the listed period it sees. Only when the period covers whole calendar months (user 2026-12-13, Security L-1): `from` is the first day of a month, `to` the last day of a month, and `to` before today (São Paulo date; a month counts only from the day after its last day). For any other period (a missing `from` or `to`, a partial first or last month, a single day, a month not over yet) the assistant gets the transactions without `period_balances` (the field is absent): over a short period the closing minus the opening minus the visible rows would show the hidden payroll rows' net, and one employee's pay with it. Screens and integration keys never get `period_balances`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `account_name_in_use` | 409 | Já existe uma conta ou um cartão com este nome nesta companhia. | account `register`, `update` or `restore` with the name of another account not removed |
| `account_has_transactions` | 422 | O tipo da conta não pode mudar depois do primeiro lançamento. (`field: kind`) / A data de abertura não pode ficar depois do primeiro lançamento ({dd/mm/aaaa}). (`field: opening_on`) / A conta tem lançamentos e não pode ser apagada. | account `update` of the kind after a transaction, or of the opening date after the first live one; account `purge` of an account with transactions |
| `account_has_balance` | 422 | A conta ainda tem saldo. Zere o saldo antes de remover. | account `remove` with a balance |
| `account_has_closed_months` | 422 | Esta conta tem meses fechados até {mm/aaaa}. Só um dono pode removê-la, confirmando. | account `remove` or credit card removal with a live close, unless an owner sends `confirm_closed_months` (user, 2026-12-29) |
| `transaction_of_contract_advance` | 422 | Este lançamento é de um adiantamento. Estorne o adiantamento no contrato. | transaction `remove`, or `update` of the category, of the entry of a live advance |
| `transaction_from_settlement` | 422 | Este lançamento é de uma baixa: estorne a baixa para removê-lo. | transaction `remove` of a settlement's transaction |
| `invalid` (`field: reason`) | 422 | Escreva o motivo do estorno (pelo menos 10 caracteres). | transaction `remove` with a shorter reason (blank: "Informe o motivo do estorno.") |

## Tables

| Table | Description |
|---|---|
| `finance.accounts` | accounts; with `version`; unique `(company_id, name)` among those not removed |
| `finance.bank_accounts` | the bank details of each `bank` account, 1:1 (primary key `account_id`) |
| `finance.transactions` | transactions; `origin`, `origin_id`, and `category_id`, with a `CHECK` that `category_id` is set only for `manual`; indexes on `(account_id, occurred_on)` and `(origin, origin_id)` |
