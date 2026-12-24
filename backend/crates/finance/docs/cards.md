# Cards

A company's own cards (ADR 0053, #146). This release registers debit cards only; credit cards, bills, and paying with another company's card come later. An account of kind `card` (`docs/accounts-and-transactions.md`) is a separate thing and is not listed here.

## Entity

`Card`: `id`, `company_id`, `kind` (`debit`), `name`, `brand`, `last_digits`, `bank_account_id`, `version`, `created_at`, `deleted_at`.

- A debit card has no balance: what it pays leaves its bank account, on the payment's day.
- `bank_account_id` is an account of the company of kind `bank` (422 `invalid` on `bank_account_id`), live (404).
- `name` is unique in the company among the accounts and the cards not removed.
- `last_digits` is exactly 4 digits. The full number, the CVV, and the expiry date have no field, and an unknown field answers 400.
- A name or brand of a card, or the name of an account, that holds 13 to 19 digits in a row, spaces and dashes ignored, passing the card check digit, is refused (422 on the field) when it is written, never when it is read. The value is not in the message. A `PATCH` checks the name only when the body has it. The assistant refuses the same before its preview (`backend/mcp/src/enrichers.rs`).

## The card of a payment

A settlement may name the debit card it was paid with: `card_id` in `POST` and `PATCH /settlements`.

- `account_id` must be the account the card debits now: otherwise 409 `card_account_changed`. A removed or unknown card, another company's, or an account's id answers 404.
- Changing the card's account applies to new payments only.
- A correction without `card_id` keeps the card; `null` clears it; a new `account_id` without `card_id` clears it. Sending the card the payment already has, on the same account, keeps it without checking it again.
- `card` (`id`, `name`, `kind`, or `null`) comes in settlements and in transactions, also after the card was removed, and never with its last digits.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `account:create` | the rules above |
| get / list | owner or `account:read` | `list` is ordered by `name, id`, without the removed ones |
| update | owner or `account:update` | partial body, optional `version` (409 when stale); the kind never changes |
| remove | owner or `account:delete` | soft; the payments keep its name |

Audit: `finance.card.register`, `finance.card.update`, and `finance.card.remove` (entity `card`), with `/name` and `/last_digits` as personal fields. A settlement's audit carries `card_id` only when a card is involved.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `account_name_in_use` | 409 | Já existe uma conta com este nome nesta companhia. | a card or an account takes the name of another card or account not removed |
| `account_has_card` | 422 | Esta conta está ligada ao cartão {nome}. Troque a conta do cartão antes. | removing or changing the kind of an account a card debits; purging one that a card, removed ones included, points to |
| `card_account_changed` | 409 | Este cartão debita de outra conta agora. Escolha o cartão de novo. | a payment whose `account_id` isn't the one the card debits |

## Concurrency

- Names: whoever registers or renames an account or a card takes `pg_advisory_xact_lock(hashtextextended('finance-account-name:<company_id>', 0))` and reads both tables under it.
- A payment locks its card `FOR SHARE` before the title and compares the account under that lock. A card's change locks it `FOR UPDATE`.
- Registering a card, or moving it to another account, locks the account `FOR SHARE`; removing the account locks it `FOR UPDATE` and then looks for live cards.

## Tables

| Table | Description |
|---|---|
| `finance.cards` | cards; `(bank_account_id, company_id)` references `finance.accounts`; unique `(company_id, name)` among those not removed |
| `finance.transaction_cards` | the card of a bank transaction, 1:1, with the account it left; a trigger refuses a mark whose company or account isn't the transaction's |

The company's data export has `financeiro/cartoes.csv`, and `baixas.csv` ends with "Id do cartão". The company's purge deletes both tables.
