# Credit and debit cards, with bills (cartões e faturas)

**Status:** specified, waiting for the user's answers (Open questions) · **Backlog:** split from #47 (number: the Maestro) · **Track:** Full (money, period lock, two companies, migration) · **Modules:** `finance` (accounts, settlements, titles list, transactions, period close, inter-company payments, export); reads in `dashboard`; the assistant (`mcp`); frontend · **Company kinds:** `Farm`, `GrainMerchant` · **Next:** the Architect's ADR (data model, OpenAPI fragment, migration, additive only), then the DBA and security reviews, before any code

**Request:** item 4 of [improvement-round-2026-12-24](improvement-round-2026-12-24.md). Related: [purchase-requests-and-quotes, Expenses](purchase-requests-and-quotes.md#expenses-a-new-backlog-row) (#47), [shared-company-accounts](shared-company-accounts.md) (#78, ADR 0025), [period-close](period-close.md) (#129, ADR 0045), [finance-entry-correction](finance-entry-correction.md) (ADR 0022).

**Rules today:** [accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [inter-company payments](../../../backend/crates/finance/docs/intercompany-payments.md), [period close](../../../backend/crates/finance/docs/period-close.md), [receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md), [production data](../../../backend/docs/production-data.md). They change with the code of each slice, not with this spec.

Labels: **[D]** user decision · **[P]** proposal of this spec, following an existing rule; it stands unless someone objects · **[Q-n]** written on the recommended answer of an open question. Every name, date and amount in the examples is fictitious.

## Problem

> "se eu passei no crédito, a conta já foi paga, agora o valor fica pendente na fatura." (user, 2026-12-24)

A card today is an ordinary account with a negative balance (ADR 0025 S2). It doesn't know its bank account, its closing and due days, or its installments. Nobody sees in Contas a pagar how much falls due and when, and paying the bill is a transfer typed by hand.

- **The clerk** pays an account with a card and wants it to leave the list, with the amount waiting in the right bill.
- **The owner** wants to know what each bill will take from the bank, and to see each expense once.

## Decisions already made

| # | Decision | Source |
|---|---|---|
| D-1 | The registry is inside Contas e caixa. Credit and debit: name, brand, last 4 digits, bank account. Credit only: closing day, due day, optional limit. The full number, the CVV and the expiry date are never stored | round, item 4 |
| D-2 | Debit is paying from its bank account, on the same day, showing the card. No balance of its own | same |
| D-3 | Credit: the account becomes "Paga", with "No cartão {nome}"; no money leaves the bank; the amount enters the bill | same |
| D-4 | The bill comes from the purchase date and the closing day; the user can move a purchase to the next bill | same |
| D-5 | N installments go to the next N bills; the cents left over go on the first | same |
| D-6 | Bill states: Aberta, Fechada, Paga, Parcialmente paga, Vencida. One line per bill in Contas a pagar, with its due date and purchases | same |
| D-7 | Paying the bill takes the money from the bank and is never a new expense; the expense counts once, on the purchase, in its category | same; decisions 2026-12-24 |
| D-8 | Interest, annual fee and IOF are added to a bill, each with a category. A refund or reversal is a credit on the bill | same |
| D-9 | Receiving through a card machine is out of this round | same, confirmed by the user |
| D-10 | A card of someone else or of a sócio is a label only: no bill, no debt of the company | user, 2026-12-24 |
| D-11 | Money is append-only: a correction is a reversal plus a new entry | round, item 4 |
| D-12 | Today's card accounts are converted only after a read-only preview and the user's "pode aplicar" | same |

## What changes from earlier decisions

| Earlier | Now |
|---|---|
| #47 (2026-11): a card purchase becomes a payable to the **card's bank, registered as a partner** | The original account keeps its store as payee and is paid. The debt is the **bill**, which names the card. No partner is needed for the bank (D-1, D-3, D-6) |
| #47 (2026-11): "the bill is paid at once" | Partial payment exists (D-6) |
| #47 (2026-11, assumption): someone else's card is a label only | Confirmed (D-10); what the label does to the account is Q-4 |
| ADR 0025 S2: a card has no bank, bill, closing or due day, and its bill is paid by a transfer (#78 AC-15 to AC-17) | Replaced for new cards. Existing card accounts work as today until converted (D-12) |
| ADR 0025 U-2: cards count in "Caixa" | Kept [Q-6] |
| #129 Q-3 and decision 4: a card closes its month by a counted balance; "a card bill is never a statement" | A card still has no statement file or reconciliation. What the owner types to close it is Q-5 |
| ADR 0022: settlements and lançamentos are corrected in place | Not on a credit card: reversal plus a new entry (D-11). Bank and cash accounts keep the correction in place |

## Words

| pt-BR | Meaning |
|---|---|
| Cartão de crédito / de débito | a registered card of the company |
| Cartão de outra pessoa | a label only (D-10) |
| Compra no cartão | what a payment with a credit card creates: date, amount, installments, and the expense it pays |
| Fatura | one card's purchases, charges and credits between two closing dates, named by its due date: "Fatura {cartão}, vence 05/02/2026" |
| Encargo | interest, annual fee or IOF on a bill |
| Crédito | a refund on a bill |
| Total devido no cartão | everything not yet paid, future installments included |

## How a bill is found

**The example card**, used in every criterion: credit card "Cartão Exemplo", closes on day 25, due on day 5, paid from "Banco Exemplo".

1. A purchase goes to the first bill whose closing date is **after** the purchase date. A purchase made on the closing day goes to the next bill [Q-1].
2. The due date is in the same month as the closing when the due day is greater than the closing day, otherwise in the next month [P]. Closes 5, due 15: closing 05/03, due 15/03.
3. A day the month doesn't have becomes its last day [P]. Closes 30: 28/02 in 2026.
4. The due date is the one printed on the bill, weekends included, as in any account to pay [P].
5. Installment 1 goes to that bill and each following one to the next bill.

| Purchase | Installments | Bills due |
|---|---|---|
| 20/01, R$ 1.200,00 | 3 | 05/02, 05/03, 05/04: R$ 400,00 each |
| 24/01, R$ 50,00 | 1 | 05/02 |
| **25/01 (closing day)**, R$ 50,00 | 1 | 05/03 [Q-1] |
| 26/01, R$ 50,00 | 1 | 05/03 |
| 20/01, **R$ 100,00** | 3 | 05/02 R$ 33,34; 05/03 R$ 33,33; 05/04 R$ 33,33 |

### The bill's state

Computed when read, never stored by a job [P]. The first row that fits wins.

| State | When |
|---|---|
| Aberta | before its closing date; future bills that already hold installments too. A payment made early shows as "Pago R$ X" |
| Paga | nothing is owed |
| Vencida | the due date has passed and something is owed, even with a part paid: "Pago R$ 400,00 de R$ 1.000,00" |
| Parcialmente paga | a part was paid and the rest is still owed, or was taken to the next bill |
| Fechada | closed, not due yet, nothing paid |

A bill with a part taken to the next one (AC-20) owes nothing more itself: it stays Parcialmente paga, or Fechada when nothing was paid, and says where the rest went.

## Slices

Each is usable alone and goes out in this order. C2 is split into branches of up to a day by the Architect.

| Slice | Delivers | Criteria |
|---|---|---|
| C1 | the registry; paying with a debit card | AC-1 to AC-9 |
| C2 | paying with a credit card, installments, bills in Contas a pagar, paying and reversing, with the period lock and the month close | AC-10 to AC-19, AC-29 to AC-33, AC-39 to AC-43 |
| C3 | moving a purchase, the rest of a bill, charges, refunds | AC-20 to AC-25 |
| C4 | cards wherever the system asks "paid from which account"; receiving on a card; someone else's card | AC-26 to AC-28 |
| C5 | a card shared between two companies | AC-34 to AC-36 |
| C6 | the preview for today's card accounts, then the conversion after "pode aplicar" | AC-37, AC-38 |

The form offers "Cartão de crédito" only once C2 ships, since a credit card without bills would do nothing. Until C5, a new credit card can't be offered to another company; a card account not converted keeps its offers. The assistant gets each slice's operations with that slice (AC-42).

## User stories

- **US-1** As the clerk, I want to register the company's cards with their bank account and days, so that the system knows which bill each purchase falls in.
- **US-2** As the clerk, I want to pay an account with a card, in installments if needed, so that it leaves the list and waits in the right bills.
- **US-3** As the owner, I want each bill as one line in Contas a pagar, with its purchases inside, so that I know how much leaves the bank and when.
- **US-4** As the clerk, I want to pay a bill in full, in part or late, so that the system says what the bank says.
- **US-5** As the owner, I want each expense counted once, so that paying the bill doesn't double my costs.
- **US-6** As the clerk, I want to move a purchase, add a charge and record a refund, so that the bill's total matches the bank's.
- **US-7** As the owner of two companies, I want the farm's card to pay a cerealista expense, so that each company's figures stay right.
- **US-8** As the owner, I want to see how today's cards would look with bills before anything changes.

## Acceptance criteria

### The registry (C1)

- **AC-1 Register a credit card.** Given a member with `account:create`, when they save name, brand, last 4 digits, the bank account that pays the bill, closing day and due day, with an optional limit, then the card appears in Contas e caixa. Every field but the limit is required. The bank account is one of the company's, of kind Banco, not removed. Days go from 1 to 31. The name is unique among accounts and cards, as today (`account_name_in_use`).
- **AC-2 Register a debit card.** Given the same member, when they save name, brand, last 4 digits and its bank account, then it is saved with no days, limit or balance; the list shows "Débito em {conta}" in place of a balance.
- **AC-3 What is never stored.** The form and the API have no field for the full number, the CVV or the expiry date. The last digits take exactly 4 digits. A card name holding a full card number (13 to 19 digits in a row, spaces and dashes ignored, passing the card check digit) is refused, and the refused text goes to no log or audit record: "Não digite o número inteiro do cartão. Use só os 4 últimos dígitos.".
- **AC-4 Starting date and starting debt [P].** A credit card has the date it starts to be controlled, and no purchase is dated before it. What was already owed on that date is typed by bill ("Já devido nesta fatura"), and is not an expense, as an account's opening balance isn't. Given "Cartão Exemplo" starting on 01/01/2026 with R$ 150,00 already owed on the bill due 05/02, then that bill starts at R$ 150,00 and no category changes.
- **AC-5 Changing a card.** With `account:update`: name, brand, last 4 digits, limit and bank account at any time. A new closing or due day applies from the next bill on; the current bill, the earlier ones and the purchases already placed stay as they are. Credit and debit don't swap after the first purchase (as an account's kind). A debit card's new bank account applies to new payments only.
- **AC-6 Removing a card.** With `account:delete`, a credit card is removed only when nothing is owed and no credit is left on it: "O cartão ainda tem valor em fatura. Quite as faturas antes de remover.". Its past bills stay readable. A bank account linked to a card not removed can't be removed: "Esta conta está ligada ao cartão {nome}. Troque a conta do cartão antes." [P].
- **AC-7 Paying with a debit card.** Given R$ 200,00 to pay and the debit card of "Banco Exemplo", when it is paid with the card on 10/01, then R$ 200,00 leaves "Banco Exemplo" on 10/01, the account is Paga with "No cartão {nome}", and everything else (correction, reversal, reconciliation, period lock, comprovante) is that of a payment from "Banco Exemplo". The bank's statement line shows the card too.
- **AC-8 The list.** Contas e caixa shows each credit card with "Fatura atual", its due date, "Total devido", and, with a limit, "Limite disponível" (limit minus everything owed). Passing the limit warns and never blocks [P].
- **AC-9 Permissions.** No new permission: the registry follows `account:*`; paying with a card and paying a bill, `settlement:create`; undoing them, `settlement:delete`; a purchase without an account to pay, a charge or a refund, `transaction:create`, and undoing it, `transaction:delete`; moving a purchase or taking a bill's rest to the next, `settlement:update`; the bill's line, `title:read` [P].

### Paying with a credit card (C2)

- **AC-10 The request's example.** Given "Cartão Exemplo" and an account of R$ 1.200,00, when it is paid on 20/01 in 3 installments, then the account is Paga with "No cartão Cartão Exemplo, em 3 parcelas"; "Banco Exemplo" doesn't move; the bills due 05/02, 05/03 and 05/04 hold R$ 400,00 each. Paying the first takes R$ 400,00 from "Banco Exemplo". The expense over the whole period is R$ 1.200,00, once, in the account's category, on 20/01.
- **AC-11 Leftover cents.** R$ 100,00 in 3 gives R$ 33,34, R$ 33,33 and R$ 33,33. Every installment is at least R$ 0,01. The most installments accepted is the Architect's technical limit, never below 24.
- **AC-12 Interest and discount.** Given an account of R$ 500,00 paid on the card with R$ 10,00 of interest, then R$ 510,00 enters the bill and the expense is R$ 510,00, as any payment today.
- **AC-13 Part by card.** Given an account of R$ 1.000,00 with one installment, when R$ 600,00 is paid on the card in 2 installments on 20/01 and R$ 400,00 from "Banco Exemplo" on 22/01, then it is Paga; the bills due 05/02 and 05/03 hold R$ 300,00 each; the bank moves R$ 400,00; the title shows "R$ 600,00 no cartão Cartão Exemplo". With only the card's part, it stays "Parcial" with R$ 400,00 open. Two cards may pay parts of the same account.
- **AC-14 An account that already has installments.** Each installment is paid on its own, as today. The card's installments are another thing: an account's installment may itself be split on the card.
- **AC-15 Contas a pagar.** The list shows one line per bill that holds something: card, due date, total, open amount, state; opening it lists every purchase ("2 de 3"), charge, credit and payment. An account paid by card is no longer open. "Em aberto", "Vencido" and the dashboard's "A pagar em aberto" and "Vencidos a pagar" count the bills' open amounts, so the debt appears once. Aberta, Fechada and Parcialmente paga are found by the filter "em aberto", Vencida by "vencidas" too, Paga by "quitadas". A bill has no payee and no single category, so a filter by either leaves bills out.
- **AC-16 Paying a bill.** Given the bill of R$ 400,00 due 05/02, when it is paid on 05/02 from the card's bank account (suggested; another bank or cash account of the company may be chosen), then R$ 400,00 leaves it as "Pagamento da fatura {cartão}, vence 05/02/2026", with no category, in no expense figure; the bill is Paga. The outflow is matched with the bank's statement like any other, and takes a comprovante. An open bill may be paid early.
- **AC-17 Partial and late payment.** Given a bill of R$ 1.000,00 due 05/02, when R$ 400,00 is paid on 04/02, then it is Parcialmente paga; on 06/02 it is Vencida, "Pago R$ 400,00 de R$ 1.000,00", R$ 600,00 open. Several payments are accepted up to what is owed; above it: "O valor passa do que falta pagar desta fatura.". Interest paid together with a late bill is typed in the payment, with its expense category, and doesn't change the bill's total: given the whole R$ 1.000,00 paid on 08/02 with R$ 20,00 of interest, R$ 1.020,00 leaves the bank, the bill is Paga, and only the R$ 20,00 is a new expense, on 08/02. Interest the bank prints on the next bill is an encargo there (AC-22).
- **AC-18 Undoing.** Nothing on a card is edited or deleted. Reversing a purchase opens its account again and takes all its installments out of the bills; the line stays, marked "Estornada", outside the totals. Trying to edit it answers "Esta baixa foi feita no cartão e não pode ser editada. Estorne e registre de novo.". When any of its bills has a payment, the reversal is refused: "A fatura que vence em {dd/mm/aaaa} já tem pagamento. Estorne o pagamento da fatura antes.". Reversing a bill's payment gives the money back to the bank account and the bill owes again. A purchase the store really canceled is a refund (AC-23), not a reversal.
- **AC-19 A purchase recorded late.** Given the bill due 05/02 is Paga, when a purchase of 15/01 for R$ 80,00 is recorded, then the screen warns before saving that the bill was already paid; once saved, the bill owes R$ 80,00 and its state follows. The user may move the purchase (AC-21).

### Adjusting a bill (C3)

- **AC-20 The rest of a bill [Q-2].** Given R$ 600,00 still open on the bill due 05/02, when the clerk chooses "Levar para a próxima fatura", then the bill due 05/03 gains "Saldo da fatura de 05/02/2026", R$ 600,00, which is not an expense; the earlier bill owes nothing more and says "R$ 600,00 levados para a fatura de 05/03/2026". The total owed on the card doesn't change, nor does the earlier bill's total. It happens only by the clerk's choice, and is undone while the next bill has no payment.
- **AC-21 Moving a purchase.** Given a purchase of 24/01 in the bill due 05/02, when it is moved to the next bill, then it is in the one due 05/03; in 3 installments, all three move one bill (05/03, 05/04, 05/05). Its date, amount and expense don't change. A purchase can be at most one bill before or after the one the rule gives, so a move can be undone, and a bank that includes the closing day is followed too [P]. It is refused when a bill it leaves has a payment (AC-18's message). Every move is audited.
- **AC-22 Charges.** Given the bill due 05/03, when an encargo (Juros, Anuidade, IOF or Outro) of R$ 45,00 is added, dated 10/02, with an expense category, then that bill's total grows by R$ 45,00 and the expense counts in that category on 10/02. Its bill is found by its date, it can be moved, and it is undone by a reversal, all as a purchase.
- **AC-23 Refund [Q-3].** Given a purchase of R$ 300,00 in "Manutenção" on 10/01, when the store refunds R$ 100,00 on 28/01, then the bill of 28/01 (due 05/03) has a credit of R$ 100,00; "Manutenção" shows R$ 300,00 less R$ 100,00 in January; the account stays Paga. The refunds of a purchase never pass its amount. A credit with no purchase in the system takes an expense category chosen by the clerk.
- **AC-24 Refund after the bill is paid.** Given that purchase, its bill due 05/02 paid on 05/02, and a refund of R$ 100,00 on 10/02, then the paid bill doesn't change; the credit goes to the bill due 05/03, and "Manutenção" shows minus R$ 100,00 in February.
- **AC-25 A bill in credit.** Given the bill due 05/03 closes with only that credit, then it is Paga, nothing leaves the bank, and the bill due 05/04 starts with "Crédito da fatura de 05/03/2026", R$ 100,00, by itself. The same when an early payment and a later credit pass the bill's total. This credit is never income.

### The other places money is paid or received (C4)

- **AC-26 Purchases already paid.** Where the system asks which account paid (a lançamento, an input purchase or an employee payment "já pago"), the company's cards are offered beside the accounts, with the installments when it is a credit card. A lançamento on a credit card has its own category and enters the bill; it needs no account to pay. A manual entry of money or a transfer never uses a credit card: refund, credit and "Pagar fatura" replace them.
- **AC-27 Contas a receber [Q-8].** Given a store owes the company R$ 300,00, recorded in Contas a receber, when it is received on a debit card, then the money enters its bank account; on a credit card, it is a credit on the bill of that date. The account is "Quitada", with "No cartão {nome}", and the income counts once, in its category. The payment dialog and the receipt dialog show the same cards. A customer's card is out (D-9).
- **AC-28 Someone else's card [Q-4].** Given the label "Cartão de {nome}", when an account of R$ 90,00 is paid with it on 10/01, then the account is Paga with "Pago com cartão de outra pessoa: {rótulo}"; no account moves, no bill exists, the company owes nobody; the expense counts in its category, and the report by category says how much of the period was paid this way. The label has only a name, never digits, and it is personal data (audit, export, purge). It doesn't enter the sócio's position (#128). It is undone by a reversal.

### Period close (C2)

- **AC-29 A purchase in a closed month.** Given "Cartão Exemplo" closed for 01/2026, when a purchase dated 20/01 is recorded or reversed, then `period_closed` and nothing is written: "O cartão {nome} está fechado em {mm/aaaa}. Para lançar ou corrigir nesse mês, o dono precisa reabrir o cartão.". As with accounts, every earlier date is locked too (#129 Q-31). An encargo and a refund follow their own dates: a refund dated 10/02 of a purchase of 20/01 is accepted. The category of an account paid by card in a closed month doesn't change (as today).
- **AC-30 Paying a bill** follows only the bank account and the payment date. The bill due 05/02 is paid in February even with the card's January closed.
- **AC-31 A bill checked in a closed month doesn't change.** What makes a bill's total (purchases, charges, credits, amounts brought from the bill before) can't enter, leave or move when the bill's closing date is in a month closed on the card. Paying it, undoing the payment and taking its rest to the next bill stay free, since none changes its total: with January closed, the rest of the bill due 05/02 can still go to the one due 05/03.
- **AC-32 Closing the card's month [Q-5].** Given the bill that closed on 25/01 holds R$ 400,00, when the owner closes the card for 01/2026, then they type the total printed on that bill; if it equals R$ 400,00 the month closes, otherwise "O total da fatura ({valor}) difere do sistema ({valor}). Acerte a fatura antes de fechar.". Payments don't count in that total. With no bill closed in the month, it is R$ 0,00. Order, first month, reopening with a reason and the notice to the owners are those of #129.
- **AC-33 What the month requires.** A credit card counts among the accounts that must be closed for the company's month to close, as a card account does today. A debit card and a label don't: their money is in the bank account, or isn't the company's.

### A card shared between two companies (C5)

- **AC-34 Paying with the other company's credit card.** Given company A offers "Cartão Exemplo" to B under #78, when B pays an account of R$ 1.200,00 on 20/01 in 3 installments, then in one operation: B's account is Paga with "Paga com a conta Cartão Exemplo da {A}"; A's bills due 05/02, 05/03 and 05/04 gain R$ 400,00 each as "Pagamento da {B}: {descrição}"; A gets R$ 1.200,00 to receive from B, and B the same to pay A, one installment due on the payment date, as today [Q-7]. The expense counts only in B; A pays the bills with no expense. Permissions, the live check of a common owner, the audit in both companies and the write consent of the assistant on both stay as in #78.
- **AC-35 What B sees.** Only the card's name: never the last 4 digits, the days, the limit, the bills or the total. B chooses the number of installments but isn't told the bills' dates. A debit card isn't offered apart: B may use it only by its bank account being offered.
- **AC-36 Undoing and refunds.** The reversal follows #78 (B, or an owner of A) plus AC-18. When A's bill already has a payment, B reads only "Este pagamento não pode ser estornado agora. Fale com um dono da {A}.". A payment is refused when A's card is closed for its date or B's month is closed (#129). A refund of such a purchase isn't in this delivery: "O reembolso de uma compra de outra companhia ainda não pode ser lançado." [P].

### Today's card accounts (C6)

- **AC-37 The preview.** A read-only report for the owner, one block per card account not removed. The owner says what each one is: a credit card (bank account, days, brand, last digits), someone else's card, or leave it as it is. For a credit card it shows the current balance, the bills it would have, and how each entry would be read:

  | Today | Would become |
  |---|---|
  | opening balance | starting debt on the first bill (AC-4) |
  | payment of an account, manual outflow, payment for the other company | a purchase in 1 installment on its own date: the system never recorded installments, so none is invented |
  | transfer from a bank or cash account | payment of a bill, the oldest one owed first |
  | manual income, transfer out of the card, positive balance, an entry in a closed month | listed as "a decidir", never guessed |

  The total owed must equal today's balance to the cent, otherwise the block says the difference and can't be applied. Nothing is written, and the report is never committed to this repository.
- **AC-38 Applying.** Only card by card, after the user's "pode aplicar" on that card's preview, redone on the data of that moment. No balance, date, amount, category or paid account changes, and no closed month. A card account not converted works as today, with no deadline. The release itself converts nothing.

### In every slice

- **AC-39 Company isolation.** Cards, bills and purchases of another company answer as nonexistent (404), except the name of an offered card (AC-35).
- **AC-40 Figures that must agree.** For every credit card and at any moment: starting debt + purchases + charges − credits − payments (interest typed in them apart) = total owed = the sum of its bills' open amounts less any credit left. Two people paying, moving or reversing at once never break it: one succeeds, the other gets the usual 409.
- **AC-41 "Caixa" and "Saldo total" [Q-6].** The receiving capacity's "Caixa", the total in Contas e caixa and the dashboard's "Saldo das contas" subtract everything owed on the credit cards, future installments included, as a card account does today. Debit cards and labels never count.
- **AC-42 The assistant.** It reads cards and bills with the member's permissions, and writes with a preview that names the card, the installments and the bills. It never sees or asks for a full card number, never closes a month and never converts a card.
- **AC-43 Audit, export, purge.** Every write is audited. The company's export gains cards, bills, purchases with their installments, and bill payments. The company's purge deletes them.

## Open questions for the user

One list, each with the recommendation (★) this spec is written on. None stops the ADR from starting. Q-2, Q-4 and Q-5 change the data model the most.

1. **Q-1 Purchase on the closing day.** Card closes on 25 and you buy on 25: ★ (a) next bill; (b) the bill closing that day. Banks differ, and either way a purchase can be moved.
2. **Q-2 Bill not paid in full.** R$ 600,00 left of R$ 1.000,00: ★ (a) a button takes the rest to the next bill, as the bank does, so both totals match; (b) the rest stays in the old bill, overdue, until paid there.
3. **Q-3 Refund.** The store returns R$ 100,00 of a R$ 300,00 maintenance purchase: ★ (a) the maintenance expense falls by R$ 100,00 in the month of the refund; (b) the R$ 100,00 counts as income.
4. **Q-4 Card of a sócio or someone else.** An account paid with it: ★ (a) becomes Paga, the expense counts in its category, shown as paid with someone else's money, and no account moves; (b) becomes Paga but doesn't count as an expense of the company.
5. **Q-5 Closing the card's month.** ★ (a) the owner types the total of the bill that closed in that month, the number the bank prints; (b) the owner types everything owed on the last day, future installments included (today's rule, a number the bank doesn't print).
6. **Q-6 Caixa and the total balance.** They subtract: ★ (a) everything owed on the cards, future installments included, as today; (b) only bills already closed; (c) nothing, cards are shown apart.
7. **Q-7 Farm's card paying a cerealista expense in 3 installments.** The debt between the companies: ★ (a) one amount, due on the payment date, as today; (b) 3 monthly installments. Following the bill's own dates would show the card's days to the other company, which you decided sees only the name.
8. **Q-8 Card in Contas a receber.** Without the card machine, it serves for: ★ (a) money a store gives back: on debit it enters the bank account, on credit it lowers the bill; (b) nothing for now, cards appear only in Contas a pagar.

The card accounts' own data (days, bank account, whose card) is asked with the preview (C6), not now.

## Out of scope

- Receiving through a card machine, with fees and days to receive (D-9).
- Importing the bank's bill (PDF, OFX) or matching it line by line.
- Automatic payment of a bill: an automatic debit is recorded by the clerk.
- Installment plans the bank makes of a bill (parcelamento da fatura), foreign currency, points and cashback programs, additional cards with separate totals.
- Paying a bill from another company's account.
- The refund of a purchase made for another company (AC-36).
- The rest of #47: the list of payment means, boleto and fiado, the month's summary by payment means and person.

## New screen texts, for approval

One list; the designer may propose changes. Texts in quotes above that aren't here already exist.

| Where | Text |
|---|---|
| Contas e caixa | "Novo cartão" · "Cartão de crédito" · "Cartão de débito" · "Cartão de outra pessoa" · "Débito em {conta}" · "Fatura atual" · "Próximas faturas" · "Total devido" · "Limite disponível" |
| Card form | "Bandeira" · "4 últimos dígitos" · "Conta que paga a fatura" · "Conta do débito" · "Dia de fechamento" · "Dia de vencimento" · "Limite (opcional)" · "Controlar a partir de" · "Já devido nesta fatura" |
| Card form, help | "Nunca digite o número inteiro, o código de segurança nem a validade." · "Só um rótulo: não gera fatura nem dívida da companhia." |
| Paying a bill | "Juros e multa" · "Categoria dos juros" |
| Payment | "Pagar com" · "Parcelas no cartão" · "Entra na fatura que vence em {dd/mm/aaaa}." · "Esta fatura já foi paga. A compra vai deixar R$ {valor} em aberto nela." · "Esta compra passa do limite do cartão." |
| Title | "No cartão {nome}" · "No cartão {nome}, em {n} parcelas" · "R$ {valor} no cartão {nome}" · "Pago com cartão de outra pessoa: {rótulo}" |
| Bill | "Fatura {cartão}, vence {dd/mm/aaaa}" · "Aberta" · "Fechada" · "Paga" · "Parcialmente paga" · "Vencida" · "Pago R$ {valor} de R$ {total}" · "{n} de {total}" · "Estornada" |
| Bill, actions | "Pagar fatura" · "Mover para a próxima fatura" · "Mover para a fatura anterior" · "Levar para a próxima fatura" · "Adicionar encargo" · "Juros" · "Anuidade" · "IOF" · "Outro" · "Lançar reembolso" |
| Bill, lines | "Pagamento da fatura {cartão}, vence {dd/mm/aaaa}" · "Saldo da fatura de {dd/mm/aaaa}" · "R$ {valor} levados para a fatura de {dd/mm/aaaa}" · "Crédito da fatura de {dd/mm/aaaa}" |
| Report by category | "Pago com cartão de outra pessoa" |
| Closing the month | "Total da fatura que fechou em {mm/aaaa}" |
| Refusals | "Não digite o número inteiro do cartão. Use só os 4 últimos dígitos." |
| | "O cartão ainda tem valor em fatura. Quite as faturas antes de remover." |
| | "Esta conta está ligada ao cartão {nome}. Troque a conta do cartão antes." |
| | "O valor passa do que falta pagar desta fatura." |
| | "Esta baixa foi feita no cartão e não pode ser editada. Estorne e registre de novo." |
| | "A fatura que vence em {dd/mm/aaaa} já tem pagamento. Estorne o pagamento da fatura antes." |
| | "O reembolso passa do valor da compra." |
| | "O cartão {nome} está fechado em {mm/aaaa}. Para lançar ou corrigir nesse mês, o dono precisa reabrir o cartão." |
| | "O total da fatura ({valor}) difere do sistema ({valor}). Acerte a fatura antes de fechar." |
| | "Este pagamento não pode ser estornado agora. Fale com um dono da {companhia}." |
| | "O reembolso de uma compra de outra companhia ainda não pode ser lançado." |

## For the Architect

- **Additive only.** Existing `card` accounts, their entries, offers and closes keep reading as today, before and after the conversion. An older binary can't read new kinds: say in the ADR from which moment the release is forward-fix only.
- **Decide:** whether a credit card stays an account behind the scenes; how a bill reaches Contas a pagar and its totals without becoming an expense in any report; how the expense counts on the purchase date when no bank account moves; how AC-25 happens without a job.
- **Every place that reads settlements, transactions or titles** must be listed with what it does with a card purchase, a bill payment and a label: category report, expense report (its screen is being removed, its route is read by the assistant), receiving capacity, dashboard measures, comprovante indicators, reconciliation, writer catalog of the period lock, sócio's position ("Pago em nome do sócio" needs a paid account), plantio costs, purchase requests ("Pago"), inter-company payments, export, purge.
- **Period lock:** the card's writes join `docs/period-close.md`'s writer catalog, with the database guard behind them.
- **Security review:** AC-3 (nothing beyond the last 4 digits, refusals and logs included), AC-28 (a third person's name), AC-35 and AC-36 (what crosses to the other company), AC-42.
