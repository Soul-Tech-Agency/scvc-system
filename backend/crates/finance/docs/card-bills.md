# Credit cards and their bills

A credit card, its bills, what is bought with it, and paying a bill (ADR 0053, D2, D4, D7, D8, #146). **Not offered yet:** `POST /cards` refuses `kind: credit` (422 `invalid`) until labels and cards between companies are in the same release (`CREDIT_CARDS_OFFERED` in `usecases/card/mod.rs`); the tests call the usecase directly. An account of kind `card` without a `credit_cards` row behaves as before.

## Money

- **A purchase is one expense, on its date.** It settles its title in full with one settlement and one transaction on the card's account; the installments only say in which bills it falls.
- **Paying a bill is no expense.** It moves money from a bank or cash account to the card. The interest is one: a manual transaction with its own category, out of the same account, on the same day.
- **The bills are the balance.** The sum of what the card's bills have open, less the credit left, is minus the balance of the card's account.
- What the company owes on cards is `GET /payables` with the payable titles, and `meta.totals.cards_owed` of `GET /accounts`; the balance of a card with bills is not in the accounts' total balance.

## Bills

- A bill is named by the month it closes in. The closing and due days come from the terms in force in that month (`credit_card_terms`); a day the month doesn't have is its last one, and the due date is the first due day after the closing.
- A purchase enters the first bill that closes after its date, the installments one per month from there. The cents left over go to the first installment.
- A credit left in a bill reduces the next ones, in order.
- State: `open` until its closing day, then `closed`, `partially_paid`, `overdue` (after its due date with something open) or `paid`.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register a credit card | owner or `account:create` | creates its account of kind `card` with the same name; closing day, due day, the day the bills start (`controlled_from`), an optional limit, and what each bill already owed |
| change or remove it | owner or `account:update` / `account:delete` | only by `/cards`; new days start at the bill after the current one; removed only with nothing owed |
| receive a title on it | owner or `settlement:create` | `card_id` in `POST /settlements` of a receivable: an `In` on the card and an entry `credit` in the bill of its date, whole (no `installments`); the income counts once, by the settlement, with no row of `expense_refunds`; reversed only by its settlement, also when its surplus credit already lowered the payment of a later bill: that bill shows open again, as with a refund |
| record a lançamento on it | owner or `transaction:create` | `card_id` and `installments` in `POST /transactions`, only `out`: a purchase with its own category and no title; never corrected; reversed by `DELETE /card-entries/{id}`; refunded as any purchase |
| an input purchase or an employee payment already paid with it | owner or the permission of the register | `card_id` and `installments` in `paid_from`, with the rules of a payment |
| pay a title with it | owner or `settlement:create` | `card_id` with `installments` (1 to 99) in `POST /settlements`; never dated before `controlled_from`; reversed only while none of its bills has a payment, and never corrected |
| bills of a card, one bill | owner or `title:read` | `GET /cards/{id}/bills`, `GET /card-bills/{id}` with its lines and payments; without `payroll:read`, the line of a payroll title or category, of the debt of a payroll payment between companies, or of a refund of one of them, says "Pagamento de pessoal"; `payroll` marks these lines for everyone. For who may not see each person's pay (`hides_pay`, #158), it also comes with `title_id` and `settlement_id` `null` and without `intercompany`, which would open what answers 404 |
| payables | owner or `title:read` | `GET /payables`: titles and bills in one list, with the filters of `GET /titles` |
| pay a bill | owner or `settlement:create` | `POST /card-bills/{id}/payments`: all or part of what is open, from a bank or cash account; `expected_open_amount` is what the member saw |
| undo a payment | owner or `settlement:delete` | `DELETE /card-bill-payments/{id}`: takes both sides and the interest back; neither changes by itself; refused once the card is removed (whether to allow it waits for the user) |
| record a charge | owner or `transaction:create` | `POST /cards/{id}/charges`: an expense of its own on its date, in the bill of that date |
| record a refund | owner or `transaction:create` | `POST /cards/{id}/refunds`: see Refunds |
| move a purchase, a charge or a refund | owner or `settlement:update` | `POST /card-entries/{id}/move`: `shift` -1, 0 or 1 bill from the ones its date gives, all installments together; the same `shift` again writes nothing; refused when a bill it leaves has a payment; another company's purchase or refund too (`docs/intercompany-payments.md`). An entry whose line says "Pagamento de pessoal" answers 404 without `payroll:read`, another company's included |
| take the rest of a bill to the next ones | owner or `settlement:update` | `POST /card-bills/{id}/carry`: all that a closed bill has open (`expected_open_amount`), in 1 to 99 equal parts; no transaction and no expense |
| reverse an entry | owner or `transaction:delete` (lançamento, charge, refund) or `settlement:update` (the rest) | `DELETE /card-entries/{id}`: all its parts together, while none of its bills has a payment. What pays or receives a title is reversed by its settlement. An entry whose line says "Pagamento de pessoal" answers 404 without `payroll:read`, another company's included |
| bill to close | the owner's session | `GET /accounts/{id}/bill-to-close/{month}`: the total to compare with the printed bill, and what isn't in it |

Audit: `finance.card_bill.pay` and `finance.card_bill.undo_payment` (entity `card_bill_payment`); `finance.card_entry.charge`, `.refund`, `.move` and `.reverse`, and `finance.card_bill.carry` (entity `card_entry`).

## Refunds

- An `In` of origin `card_refund`, with no category, plus an entry `credit` in the bill of its date, plus a row of `finance.expense_refunds`. It is no income, and the title paid stays paid.
- It lowers an expense on the date of the refund, so a category may be negative in a month. The row points at the settlement or the manual transaction refunded and reads the category, the supplier and the planting from there; without a purchase in the system it points at the expense category chosen.
- Every report that counts paid expenses by date subtracts the live refunds: the CTE of `infra/database/expense_refunds.rs`, and the bills paid in a shareholder's name.
- Only a live purchase or charge of the same card is refunded (anything else is 404), up to what entered this card for it, less its live refunds, read under the card's lock, and never dated before it nor after today (422 on `refunded_on`). A lançamento, a charge and a payment of a bill are never dated after today either (FIN-P1). While it has one, it can't be reversed. Without `payroll:read` the purchase or charge of a payroll title or category is 404 before any other answer, and the refund of one is described as "Reembolso no cartão", never by the title. Without `payroll:read` a payroll category is an unknown one (404), in a charge and in a refund without a purchase.

## Before a purchase, and retries

- `GET /cards/{id}/purchase-bills` answers the bill of each installment (month, closing, due date, amount, and `open_amount`, what the whole bill has open after the purchase, less the credit it receives, `null` without `title:read`) before the purchase is saved, with `paid` (it holds something and nothing is open) and `closed` (checked against the printed bill). It builds the same `CardEntry::purchase` and asks the same `period_lock::first_closed` as `POST /settlements`, so `refused` is that register's `period_closed`. `reopened` lists the later bills, out of the purchase, that the credit passed on no longer pays (empty without `title:read`). Permission `settlement:create`, `transaction:create`, `input_purchase:create` or `employee_payment:create`; it writes and holds nothing. It is of a payment: no preview exists of what a receivable leaves in the bill.
- `POST /card-bills/{id}/payments` and `POST /cards` take an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): 200 for the same key and body again. A payment sent again answers the payment, whatever the bill has open now; one undone since answers `idempotency_record_removed`. Two equal parts of a bill are two payments, each with its own key. A card sent again is answered as it is now; without `account:read`, one changed or used since answers `idempotency_key_reused`.
- Charges and refunds require the `Idempotency-Key` (400 `bad_request` without it); taking the rest of a bill accepts it. The entry is answered as it is now; without `title:read`, one moved since answers `idempotency_key_reused`.
- The own account of a removed credit card isn't among the removed accounts and can't be restored.

## Documents

- A payment takes comprovante, recibo and outro, as a settlement does: `target: card_bill_payment` in `POST /documents` and in linking, with `settlement:create`; read with `settlement:read`. An undone payment keeps its documents and takes no new one (422 `card_bill_payment_reversed`).
- A document answers these links in `card_bill_payments`, apart from `links`, and `GET /documents` filters by `card_bill_payment_id`. The bill's payments say `missing_receipt`, and `documents_restricted` as a title does: a member without Folha has documents there they can't see, or wouldn't see a new one. The answer of a payment says it only to who has `title:read`.
- The document is restricted (Folha) when the bill ever had a purchase of a payroll title, or of the title of a payroll payment or refund between companies, a charge of a payroll category, a refund of one of them, also one by category, or what another company paid with the card, or was refunded, of a payroll title. The assistant never shows it. So that a document attached later is restricted too, a payroll title ever paid with a credit card can't be purged (422 `title_has_card_history`). Built as the safer behaviour; **awaiting the user's confirmation.**

## Closing the card's month

- The owner types the printed total; it must equal the bill's total less the credit it received (`compared_source: bill`). A month with no bill gets an empty one first. The card's balance isn't compared.
- After it, nothing enters, leaves or moves in that bill, and no purchase dated in that month is recorded or reversed. It can still be paid, and a payment undone, unless undoing would change the credit of a checked bill.

## Errors

| Code | Status | Message |
|---|---|---|
| `card_before_start` | 422 | Este cartão tem faturas a partir de {data}. Para acertar algo de antes, lance um encargo ou um reembolso na fatura. |
| `card_has_bills` | 422 | Este cartão tem faturas. Para usar o cartão, estorne e lance de novo escolhendo o cartão. |
| `card_has_bills` | 422 | Esta conta é de um cartão de crédito. Altere ou remova pelo cartão. |
| `invalid` on `card_id` | 422 | `POST /transactions` with `in` and a card, credit or debit: "Uma entrada de dinheiro não usa cartão. Escolha a conta que recebeu ou, no cartão de crédito, lance um reembolso ou pague a fatura." (proposed) |
| `card_has_balance` | 422 | O cartão ainda tem valor em fatura. Quite as faturas antes de remover. |
| `card_bill_has_payment` | 422 | A fatura que vence em {data} já tem pagamento. Estorne o pagamento da fatura antes. |
| `card_bill_overpaid` | 422 | O valor passa do que falta pagar desta fatura. |
| `card_credit_in_closed_bill` | 422 | Desfazer este pagamento muda a fatura já conferida em {mm/aaaa}. O dono precisa reabrir o cartão nesse mês antes. |
| `card_removed` | 422 | O cartão desta fatura foi removido. O pagamento não pode ser desfeito. |
| `card_removed` | 422 | O cartão desta fatura foi removido. Nada mais muda nela. (proposed) A charge and a refund answer it only to who has `account:read` or `title:read`; the others get 404 |
| `card_refund_over_purchase` | 422 | O reembolso passa do valor da compra. |
| `card_purchase_has_refund` | 422 | Esta compra tem reembolso. Estorne o reembolso antes. (proposed) |
| `card_bill_open` | 422 | Esta fatura ainda não fechou. Só o que falta de uma fatura fechada vai para a próxima. (proposed) |
| `transaction_on_card` | 422 | Este lançamento é de um cartão de crédito: estorne pela fatura para mudar ou remover. (proposed) |
| `transaction_of_card_bill` | 422 | Este lançamento é do pagamento de uma fatura: estorne o pagamento para mudar ou remover. |
| `counted_balance_differs` | 422 | O total da fatura ({valor}) difere do sistema ({valor}). Acerte a fatura antes de fechar. |
| `conflict` | 409 | O valor em aberto desta fatura mudou. Confira e tente de novo. |

## Concurrency

The lock order, after the company's month keys and the names' key: the rows between companies (`intercompany-payments.md`), the cards by `card_id` (`credit_cards FOR UPDATE`; a debit card `FOR SHARE`), then the salary month, titles, settlements, transactions and accounts. What a payment owes, the bills a purchase falls in, and the figure a closing compares are read again under the card's lock. The company's purge takes its inter-company payments and links, then its `credit_cards`, before the first `DELETE`.

## Today's card accounts: the preview (C6)

`POST /card-accounts/preview` answers what each card account with no bills would become (ADR 0053 D12, AC-37). **It only reads.** Converting waits for the user's own word on the preview: no route, usecase or query of it exists.

- An owner in their own session: never a member, an integration key or the assistant.
- The answers (`credit`, `other_person`, `keep`) stay in the request, in no table. An account with no answer, or with `other_person` or `keep`, comes with its figures and no `conversion`; with `other_person`, `purchases`, `payments` and `undecided` are `null` too, and only `movements` counts its entries. An `invalid` names the account in `field`: `cards.<account_id>.<field>`. What is done with someone else's card is open for the user.
- One `REPEATABLE READ, READ ONLY` transaction reads everything of `finance`. The usecase receives only the reader and `SavedDashboardCards`, nothing that writes.
- The bills start on the first day after the last month closed on the account, or on its opening date. What it owed before is `starting_debt`, which the owner splits by bill.
- From there on: what paid a title or an inter-company payment, and a manual outflow, is a purchase in 1 installment; a transfer from a bank or cash account pays the oldest bill that owes, whole. Everything else is `undecided`, never guessed. The lists of payments and of undecided movements answer the first 200; the counts have them all.
- `blockers`: `undecided`, `starting_credit` (the account started with money in it), `credit_left` (after the last bill) and `difference` (the bills don't add up to the balance).
- "Saldo das contas" and "A pagar em aberto" come as they are, and as they would be with only that account converted: with no blocker their difference stays the same.
- `dashboard_cards` counts the cards saved by current members that name the account, in a formula or a chart. No title or owner is shown.

## Export, purge, assistant

- Files, in `financeiro/`: `cartoes.csv` ends with the card's account, start and limit; `fechamento_dos_cartoes.csv`, `faturas_dos_cartoes.csv`, `lancamentos_das_faturas.csv`, `pagamentos_das_faturas.csv` `saldos_passados_entre_faturas.csv` and `reembolsos.csv`.
- The company's purge deletes the tables below, children first.
- **Waiting for the screens (slice 5):** while they hide credit cards, the assistant refuses, before the preview, to register one, to pay or receive with one, and to register someone else's card: "O cartão de crédito ainda não está disponível no sistema.". Debit cards are not affected. `CREDIT_CARDS_OFFERED` in `mcp/src/enrichers.rs`, turned on in the same change as the one in `usecases/card/mod.rs`.
- The assistant pays and receives with a card as with an account, and its preview names the card and the installments ("Cartão: {nome} · 3 parcelas"). An employee payment stays closed to it.
- The assistant reads bills and payables. A bill that restricts its documents (Folha) comes with `lines: null` and `lines_restricted: true`, and `finance_payable_list` follows the rules of `finance_title_list`. Paying, undoing, charges, refunds, moves and the rest of a bill stay closed to it until their previews exist.

## Tables

| Table | One row is | What may change |
|---|---|---|
| `finance.credit_cards` | the card's account, the day its bills start, the optional limit | `limit_amount` |
| `finance.credit_card_terms` | the closing and due days, from a month on | the days, while the month is in the future |
| `finance.card_bills` | one bill: card and month of closing | `closes_on` and `due_on`, while both the old and the new closing are in the future |
| `finance.card_entries` | a starting debt, purchase, charge, credit, or the rest of another bill | `reversed_at`, once; `shift` |
| `finance.card_installments` | the part of an entry in one bill | `bill_id` |
| `finance.card_carries` | the rest taken out of a bill | nothing |
| `finance.expense_refunds` | what a refund lowers: a settlement, a manual transaction or a category | `reversed_at`, once |
| `finance.card_bill_payments` | one payment of a bill | `reversed_at`, once |

`finance.card_bill_figures(card_id)` gives each bill's total, paid, taken, credit in and out, and open amount. `document_links` has a third target, `card_bill_payment`.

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
