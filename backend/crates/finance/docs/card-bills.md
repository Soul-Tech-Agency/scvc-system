# Card bills: the tables and their guards

The database of credit cards and their bills (ADR 0053, D4, D5 and D7, #146). No route, usecase or repository reads or writes these tables yet, and a credit card can't be registered. An account of kind `card` without a `credit_cards` row behaves as before.

## Tables

| Table | One row is | What may change |
|---|---|---|
| `finance.credit_cards` | the card's account, the day its bills start, the optional limit | `limit_amount` |
| `finance.credit_card_terms` | the closing and due days, from a month on | the days, while the month is in the future |
| `finance.card_bills` | one bill: card and month of closing | `closes_on` and `due_on`, while both the old and the new closing are in the future |
| `finance.card_entries` | a starting debt, purchase, charge, credit, or the rest of another bill | `reversed_at`, once; `shift` |
| `finance.card_installments` | the part of an entry in one bill | `bill_id` |
| `finance.card_carries` | the rest taken out of a bill | nothing |
| `finance.card_bill_payments` | one payment of a bill | `reversed_at`, once |

`finance.card_bill_figures(card_id)` gives each bill's total, paid, taken, credit in and out, and open amount. `document_links` has a third target, `card_bill_payment`; no code may save it before the views read it.

Only a card of kind `credit` on an account of kind `card` has a `credit_cards` row: its foreign keys carry both kinds, so neither changes afterwards.

## Guards

| SQLSTATE | Message | When |
|---|---|---|
| `SC001` | `period_closed` | something enters, leaves or moves in a bill whose month is closed with source `bill`; or a change moves the credit of such a bill (detail `card_credit:<card>:<yyyy-mm>`) |
| `SC002` | `append_only` | any other change of a row, any change after a reversal, a `DELETE` outside the company's purge, a `TRUNCATE` |
| `SC003` | `card_mismatch` | a row of another card, account or company, or a payment with a side in the wrong direction |
| `SC003` | `card_entry_missing`, `card_entry_sum` | at commit: a transaction on the card without exactly one live use equal to it, or installments that don't add up to their entry; or a standing payment whose interest is removed |
| `SC003` | `card_before_start` | a transaction dated before `controlled_from` is created, removed, or changed in its account, direction, amount or date |

- The card's side of a payment is recorded and undone even when the card's month is closed; the bank account's month still counts.
- The checks at commit run for every transaction written, on any account.
