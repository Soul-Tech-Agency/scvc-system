# Period close: bank reconciliation, account close, month close (#129)

Decided by the user on 2026-12-10 (flow and decisions 1 to 6) and 2026-12-14 (answers Q-1 to Q-20). Not built. Spec, stories and ACs: `docs/product/features/period-close.md` (at the repository root). Entity, event, permission and error names are proposed: the Architect decides them. Texts marked *proposed* are drafted by the designer and approved by the user (Q-20).

| Slice | Scope | Status |
|---|---|---|
| 1 | statement (Sicredi OFX), reconciliation, close and reopen per account, the finance lock | decided |
| 2 | month close and reopen, the locks of fiscal documents and Funrural competence, payroll, #126 offsets, intercompany | decided; residual questions in Pending of `CLAUDE.md` |
| 2b | the stock lock: `inventory` movements, `weighing` tickets to review, `farming` applications | decided, built right after slice 2 (it does not fit slice 2: see `docs/product/features/period-close.md`, Slices) |
| 3 | Sicredi CSV | waits for the user's sample file |
| 4 | "Lançar" a line missing in the system | decided |

Dates are Brasília dates (America/Sao_Paulo). Money in cents.

## Statement (`BankStatement`, `StatementLine`)

| Rule | |
|---|---|
| Scope | one per (account, month M); only an account marked "com extrato" (see Accounts without a statement) |
| Formats | Sicredi OFX (slice 1); Sicredi CSV (slice 3), with the layout of the user's sample; a CSV has no account identity, so the clerk confirms the account, and has no balance, so it always takes the typed balance; other banks and bank APIs are out of scope |
| Limits | 2 MB, 5.000 lines, one account per file (user, 2026-12-14, Q-5); beyond them, or unreadable: refused, nothing stored |
| Identity | the OFX's bank, branch and account number must match the account's `BankDetails`; otherwise refused, nothing stored. How the digits are compared (check digit, leading zeros) is fixed on the user's sample OFX (Pending) |
| Period | the file must cover the whole month (start on or before the 1st, end on or after the last day); lines dated outside M are ignored for M |
| Balance compared | the OFX ledger balance when its date is M's last day; otherwise the clerk types the balance printed on the statement for M's last day (Q-4). Never inferred from the lines |
| Line | date, amount with sign, the bank's line id (`FITID`), memo |
| Replace | while (account, M) is open, a new upload replaces the statement; manual matches whose line still exists (same `FITID`, date and amount) are kept, the others dropped and listed once to the user. On a closed (account, M): `period_closed` |
| Storage (Q-13) | the original file and its lines, for 5 years (start of the count: Pending), then purged by a retention job, audited (Q-19) |
| Personal data | memos carry third parties' names and CPFs (PIX): never in logs, never to the assistant, never in an audit's clear fields |

## Reconciliation (`StatementMatch`)

- **System side:** every live transaction of the account with `occurred_on` in M: `Manual`, `Settlement`, each side of a `Transfer`, the `Out` of an `Intercompany` payment on an offered account. A #126 offset and a barter offset have no account and never appear.
- **Automatic match (Q-1):** a line matches a transaction of the system side with the same direction and amount, dated within 3 days before or after the line, when it is the **only** candidate; a transaction takes at most one automatic match. Two or more candidates: nothing is matched, the candidates are suggested.
- **Manual match (Q-2):** by a member with `bank_statement:reconcile`: one line to one transaction; one line to several transactions (a batch payment) or several lines to one transaction, only when the totals are equal ("Os valores não batem: extrato {valor}, sistema {valor}.", *proposed*). Records who and when. Never automatic for groups.
- **Unmatch:** "Desfazer conciliação" while (account, M) is open.
- **Changes:** a matched transaction corrected (amount, date, account), removed, or whose settlement is reversed, while (account, M) is open, loses its match; both sides return to the lists.
- **The lists:** "Conciliados", "No extrato, falta no sistema", "No sistema, falta no extrato", each with count and total; "Saldo do extrato em {dd/mm/aaaa}", "Saldo do sistema em {dd/mm/aaaa}" and "Diferença" for M's last day. The system balance is `opening_balance` plus the live transactions up to M's last day, as `balance_after` computes it (`docs/accounts-and-transactions.md`).
- **"Lançar" (slice 4, Q-2b):** on a line missing in the system, opens the new manual transaction prefilled (date, direction, amount, memo as description); saving is the normal `register` (category required) and the line matches the new transaction.

## Accounts without a statement (Q-3, decision 4)

- A per-account setting "sem extrato", set by the owner only. Default when the setting starts: `Cash` and `Card` "sem extrato", `Bank` "com extrato". The owner marks virtual bank accounts (e.g. "Sicredi - Marco Filho") himself. A card bill is never a statement.
- Closing it: the owner types the counted balance for M's last day; it must equal the system balance ("O saldo contado ({valor}) difere do saldo do sistema ({valor}). Acerte os lançamentos antes de fechar.", *proposed*).

## Close per account (`AccountPeriodClose`, decision 1)

| Rule | |
|---|---|
| Who | the company owner only; any member, an integration key, and the assistant get 403 |
| Conditions (Q-6) | "com extrato": both "falta" lists empty **and** Diferença R$ 0,00; "sem extrato": counted balance = system balance. Otherwise `period_not_reconciled` |
| Order (Q-7) | (account, M) closes only when (account, M−1) is closed, or M is the account's first month to close |
| First month (Q-8) | chosen by the owner per account, after the production corrections (ADR 0038 reclassification, Dr. Marco history, the inventory fixes of `manual-movement-reversal`) |
| Recorded | who, when, system balance, the statement's (or counted) balance, the statement used; never deleted |
| Close again | a reopened (account, M) closes again with the same checks on current data; the stored statement and its still-valid matches are reused |
| Event, audit | `AccountPeriodClosed`; `finance.account_period.close` |

## The finance lock (decision 1)

While (account, M) is closed, every write that would create, change, or remove a transaction of that account dated in M, or move one into or out of M, answers 422 `period_closed` and writes nothing:

- a manual transaction: `register`, `update` (ADR 0022 S1), `remove`;
- a transfer: `register`, `update`, `remove`, when either side's account is closed for that side's date;
- a settlement: `register`, `update` (ADR 0022 S2), `remove` (estorno), including the estorno a purchase, sale, withdrawal, fixation or service-statement undo would need;
- an intercompany payment and its reversal (see Intercompany);
- the account's `opening_balance` or `opening_on`, while any month of the account is closed;
- a statement upload or replace, a match or an unmatch of (account, M).

Follows from the same decision (a settlement's transaction shows its title's category, `docs/accounts-and-transactions.md`): a title's `category_id` change is refused while any of its live settlements has a transaction in a closed (account, month).

Stays allowed on a closed (account, M): reading; attaching a comprovante or document to a settlement or title (a nota fiscal document that would move a Funrural competence: see Funrural); a title's description; anything dated in an open month. Titles, contracts, fixations, sales and withdrawals that move no account are not locked by themselves (user, 2026-12-14, on Q-12: the 2026-12-10 rule stands); they are refused only when their write would change something locked here or under Month lock. The exact list is Pending (Q-22).

## Required accounts and the month (`MonthClose`)

- **Required for M (Q-9):** the accounts active on M's last day, plus the removed ones with a live transaction in M. Whether an account whose first month to close is after M is required for M: Pending (Q-23).
- **New account:** a `register` (or an `opening_on` update) with `opening_on` in a closed month of the company answers `period_closed`.
- **The month closes** in the same commit as the last required account close, with who and when; `MonthClosed`; audit `finance.month_period.close`.
- **"Fechar mês" (Q-9b):** after a month was reopened alone, the owner closes it again by hand; it needs every required account still closed.

## Month lock (decisions 1 and 5; user 2026-12-14: the month locks fiscal and Funrural, stock and payroll)

| What | Where the rule lives | Slice |
|---|---|---|
| Fiscal documents (received invoices of M, imports, `issued_on` moves) | `crates/fiscal/docs/period-close.md` | 2 |
| Funrural competence of M | Funrural, below, and `docs/withholdings.md` | 2 |
| Payroll runs of competência M | `crates/payroll/docs/period-close.md` | 2 |
| #126 offsets dated in M and their reversal | Offsets, below | 2 (with #126) |
| Intercompany, the paying company's side | Intercompany, below | 2 |
| Stock movements dated in M (and the purchases, input purchases and harvest closings that make them) | `crates/inventory/docs/period-close.md`, `crates/weighing/docs/stock.md` | 2b |

`period_closed` on a month: "O mês {mm/aaaa} está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês." (*proposed*).

### Funrural (decision 3)

While M is closed:

- a purchase `register`, or the `update` that prices one, whose competence is M: `period_closed`;
- a purchase `update` that changes its taxes when its competence is M: `period_closed`;
- the undo of a purchase whose competence is M (Q-11): `period_closed`; reopen first;
- a competence move into or out of M, from a live trigger, the startup replay, or the owner's recompute (forced or not), is never applied: the purchase is held with `competence_pending_reason` `held_period_closed`, label "Mês fechado" (*proposed*); only the recompute after the reopen applies it (`docs/withholdings.md`).

A late NF of a closed month: reopen, launch, close again.

### Offsets (#126)

An encontro de contas has no account: the company month governs, by its agreement date. Registering one dated in a closed month, or reversing one dated in a closed month, answers `period_closed` (#126 decisions of 2026-12-10, Q-4, and of 2026-12-14, group D; spec `docs/product/features/offset-settlement.md`).

### Intercompany (Q-12b)

An intercompany payment, or its reversal, is refused when the offering company's account is closed for the payment's date **or** the paying company's month of that date is closed: `period_closed`, "O período está fechado em uma das companhias." (`docs/intercompany-payments.md`).

## Reopen (decision 2)

| Rule | |
|---|---|
| Who | the owner only |
| Reason (Q-18) | required, trimmed, 10 to 200 characters, no control characters |
| Account | "Reabrir" marks the close reopened (who, when, reason; never deleted), lifts the finance lock, and also reopens every later closed month of that account (Q-7). If M was a closed month, M reopens in the same commit, and so does every later closed month of the company that required that account |
| Month alone (Q-9b) | "Reabrir mês" with a reason reopens only M's month lock (fiscal, Funrural, stock, payroll); its accounts stay closed; closed again by "Fechar mês" |
| Told (Q-14) | every reopen (account or month) e-mails and WhatsApps all the company's owners, with who and the reason, through `notification` |
| Events, audit | `AccountPeriodReopened`, `MonthReopened`; `finance.account_period.reopen`, `finance.month_period.reopen` |

## A SEFAZ cancellation of a note of a closed month (Q-10)

Always recorded (a cancellation answer is never refused), the owners are told, and the month's close is marked "Alterado após o fechamento" (*proposed*). Whether the mark clears on reopen and close again: Pending (Q-26).

## Who does what

| Action | Who |
|---|---|
| Upload or replace a statement | owner or `bank_statement:create` ("Enviar extrato") |
| Match, unmatch, read a reconciliation and its lines | owner or `bank_statement:reconcile` ("Conciliar extrato"); reading also with `bank_statement:create` (proposed) |
| Read the months' and accounts' state | owner or `account:read` |
| Close, reopen, "Fechar mês", "Reabrir mês", mark "sem extrato", choose the first month | owner only |

- **The assistant (Q-16):** reads only the state of months and accounts; never uploads, reads statement lines, closes, or reopens. Its previews of a write into a closed period show the refusal.
- **Purges (Q-19):** the mandatory purges (retention jobs, the LGPD purge of a partner, the company purge) keep running inside closed periods, outside the lock, audited. Nothing else writes a row whose governing date is in a closed period (decision 6).
- **Export:** the company export carries closes, reopens (with reasons) and the statements; a company purge deletes them.
- **Audit:** upload, replace, match, unmatch, close, reopen, month close and reopen. Memos are personal fields.

## Errors (proposed)

| Code | Status | Message (*proposed*) | When |
|---|---|---|---|
| `period_closed` | 422 | A conta {conta} está fechada em {mm/aaaa}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta. / the month text above | a write into a closed (account, month) or month |
| `period_not_reconciled` | 422 | Ainda há {n} diferenças. / O saldo do sistema difere do extrato em {valor}. | close with differences |
| `period_close_order` | 422 | Feche {mm/aaaa} desta conta antes. | close of M with M−1 open (not the first month) |
| `statement_wrong_account` | 422 | O extrato é de outra conta (banco {banco}, agência {agência}, conta {número}). | identity mismatch |
| `statement_incomplete_period` | 422 | O extrato não cobre o mês inteiro de {mm/aaaa}: vai de {dd/mm/aaaa} a {dd/mm/aaaa}. | period not covered |
| `statement_invalid` | 422 | Não foi possível ler o extrato: {motivo}. | unreadable, over 2 MB, over 5.000 lines |

## Tables (proposed)

`finance.bank_statements`, `finance.bank_statement_lines`, `finance.statement_matches`, `finance.account_period_closes` (reopen fields set together), `finance.month_closes`, and the account's "sem extrato" setting. Insert-mostly: a close or month close is never deleted, only marked reopened.
