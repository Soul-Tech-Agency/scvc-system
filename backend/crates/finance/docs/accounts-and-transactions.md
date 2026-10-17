# Accounts and transactions

## Entities

### Account

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among accounts not removed |
| kind | `AccountKind` | `Bank` or `Cash` |
| bank | `Option<BankDetails>` | required for `Bank`, absent for `Cash`: `bank_code` (e.g., `001`), `branch`, and `number`, all required |
| opening_balance | `i64` | cents; can be negative |
| opening_on | `NaiveDate` | the date of the opening balance; no transaction before it |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The balance is never stored: it is `opening_balance` plus the account's transactions not removed, computed in `get` and `list`.

### Transaction

Money in or out of an account.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| account_id | `Uuid` | an account of the company, not removed |
| direction | `CashDirection` | `In` or `Out` |
| amount | `i64` | cents; greater than 0 |
| occurred_on | `NaiveDate` | not before the account's `opening_on` |
| description | `String` | required |
| origin | `TransactionOrigin` | `Manual(category_id)`: typed by the user, with an `Income` category for `In` or an `Expense` one for `Out`; `Settlement(settlement_id)`: created by a settlement, whose title carries the category; `Transfer(transfer_id)`: one side of a transfer between accounts, both sides with the same `transfer_id` |
| planting_id | `Option<Uuid>` | only on a manual `Out`: the `farming` plantio it is an expense of; set by `register` (see `docs/planting-expenses.md`) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Value objects

- `AccountKind`: `Bank` or `Cash`. Stored as `bank` / `cash`.
- `CashDirection`: `In` or `Out`. Stored as `in` / `out`.
- `TransactionOrigin`: `Manual(category_id)`, `Settlement(settlement_id)`, or `Transfer(transfer_id)`. Stored as `origin` (`manual` / `settlement` / `transfer`), `origin_id` (`NULL` for `manual`), and `category_id` (only for `manual`).

## Usecases

### Account

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `account:create` | name unique within the company; bank details required for `Bank`, absent for `Cash` |
| get / list | owner or `account:read` | with the balance; `list` is ordered by `name, id` |
| update | owner or `account:update` | the name and the bank details; `kind`, `opening_balance`, and `opening_on` can't change after the first transaction |
| remove | owner or `account:delete` | only with a zero balance (`DomainError::Rule` with code `account_has_balance`) |
| purge | owner only | only for an account without transactions |
| transfer | owner or `transaction:create` | `TransferBetweenAccountsUseCase`: from one account to another of the company, with amount, date, and description; creates two transactions (`Out` and `In`) with origin `Transfer` and the same `transfer_id` |

### Transaction

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `transaction:create` | a manual transaction, with its category, and, for an `Out`, optionally its plantio |
| get / list | owner or `transaction:read` | `list` is ordered by `occurred_on DESC, created_at DESC, id DESC`; filters: `account_id`, a period, `direction`, `category_id`, `planting_id` |
| remove | owner or `transaction:delete` | a manual one, or a transfer's side, which removes both sides; one from a settlement is removed only with it (`DomainError::Rule` with code `transaction_from_settlement`) |

## Routes

- A transaction carries `balance_after`, the account's balance after it (the opening balance plus the account's transactions not removed up to it, by `occurred_on`, `created_at`, then `id`), `title_id` for a settlement's transaction, and `counterpart_account_id` and `counterpart_account_name` for a transfer's side. A settlement's transaction carries its title's category as `category_id`, and the `category_id` filter finds it too. `POST /accounts/{id}/transfer` takes `to_account_id`, `amount`, `occurred_on`, and `description`, and answers both sides. An account carries its `balance` and `has_transactions`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `account_name_in_use` | 409 | Já existe uma conta com este nome nesta companhia. | account `register` or `update` with the name of another account not removed |
| `account_has_transactions` | 422 | O tipo, o saldo inicial e a data de abertura não podem mudar depois do primeiro lançamento. / A conta tem lançamentos e não pode ser apagada. | account `update` of the kind or the opening after a transaction; account `purge` of an account with transactions |
| `account_has_balance` | 422 | A conta ainda tem saldo. Zere o saldo antes de remover. | account `remove` with a balance |
| `transaction_from_settlement` | 422 | Este lançamento é de uma baixa: estorne a baixa para removê-lo. | transaction `remove` of a settlement's transaction |

## Tables

| Table | Description |
|---|---|
| `finance.accounts` | accounts; with `version`; unique `(company_id, name)` among those not removed |
| `finance.bank_accounts` | the bank details of each `bank` account, 1:1 (primary key `account_id`) |
| `finance.transactions` | transactions; `origin`, `origin_id`, and `category_id`, with a `CHECK` that `category_id` is set only for `manual`; indexes on `(account_id, occurred_on)` and `(origin, origin_id)` |
