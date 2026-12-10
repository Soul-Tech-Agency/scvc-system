# Monthly bank reconciliation and period close

**Status:** **specified**: the flow and decisions 1 to 5 decided by the user on 2026-12-10 (Decisions below); the open questions block the build · **Backlog:** #<next> (row proposed in the PO report) · **Track:** Full (money, locks across four modules, a new upload of personal data, owner-only actions) · **Modules:** `finance` (accounts, transactions, transfers, settlements, withholdings, intercompany payments), `fiscal` (invoices, import), `inventory` (movements), `weighing` (late tickets, date changes), `payroll` (runs), `mcp` (the assistant), `notification`, `audit`, `data_export`, frontend · **Company kinds:** `Farm` and `GrainMerchant` (accounts are every company's money, [company kinds](../../../backend/crates/finance/docs/company-kinds.md)); the Funrural lock only matters to a grain merchant, which is the only kind that withholds

The rules will live in the module docs once the questions are answered: `finance` (a new topic file, proposed `docs/period-close.md`, plus [accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [withholdings](../../../backend/crates/finance/docs/withholdings.md), [intercompany payments](../../../backend/crates/finance/docs/intercompany-payments.md)), [`fiscal`](../../../backend/crates/fiscal/CLAUDE.md), [`inventory`](../../../backend/crates/inventory/CLAUDE.md), [`payroll`](../../../backend/crates/payroll/CLAUDE.md). This spec holds the stories, the acceptance criteria, the decisions and the questions.

## Problem

Today nothing stops a figure of a past month from changing. A lançamento, a baixa or its estorno, a transfer, or a correction in place (ADR 0022) can be dated in any month after the account's opening; a received NF can be attached with any issue date; the Funrural competence of a month already paid can still grow; a stock movement can be dated in the past; a payroll version can be recorded for any competence. ADR 0022 recorded "no date lock; a finance period close is a future idea" ([finance-entry-correction](finance-entry-correction.md), decision 5). Nobody checks the system's balances against the bank: errors (a baixa on the wrong account, a missing bank fee, a duplicated transfer) are found late, if at all, and the accountant receives figures that can still move after he declared them.

## Who

- **The owner**: wants each month's money to match the bank and stay fixed once it does; closes and reopens.
- **The finance clerk**: uploads the statements and resolves the differences.
- **The accountant** (outside the system): declares the month's Funrural, payroll and notes and needs them not to move afterwards.

## Terms

| Term (pt-BR) | Meaning | Name proposed (Architect decides) |
|---|---|---|
| Extrato | the bank statement of one account for one month, uploaded as a Sicredi OFX (first) or a CSV (fallback) | `BankStatement`, `StatementLine` |
| Conciliação | matching each statement line to the account's transactions of the month | `StatementMatch` |
| Conciliado | a statement line matched to one or more transactions | |
| No extrato, falta no sistema | a statement line with no transaction | |
| No sistema, falta no extrato | a live transaction of the account dated in the month with no statement line | |
| Saldo do sistema no fim do mês | the account's `opening_balance` plus its live transactions with `occurred_on` up to the month's last day (as `balance_after` computes it, [accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md)) | |
| Conta fechada no mês | an account the owner closed for a month (decision 1) | `AccountPeriodClose` |
| Mês fechado | a month in which every required account of the company is closed (decision 1) | `MonthClose` |
| Conta sem extrato | an account closed by the owner's confirmation of a counted balance (physical cash, the virtual "Sicredi - Marco Filho"; decision 4) | per-account setting, Q-3 |
| Reabrir | the owner undoing a close, with a reason (decision 2) | |

"Mês fechado" here is the company's accounting month. It is not the time sheet's "mês fechado" of an employee (`staff`, [time clock](../../../backend/crates/staff/docs/time-clock.md)), which keeps its own close (Q-17). Screens must say "Mês fechado no financeiro" wherever both could be confused.

## Decisions (user, 2026-12-10)

| # | Decision |
|---|---|
| F | **Flow.** After a month ends, the user uploads the statement of each account (Sicredi OFX first, CSV as fallback); the system matches statement lines to transactions and settlements and shows three lists: matched, in the statement but missing in the system, in the system but missing in the statement; the system's closing balance must equal the statement's. |
| 1 | **Close per account.** Once an account reconciles, the owner closes it for the month; this locks every movement of that account dated in that month (settlements, transfers, manual lançamentos, #126 offsets). When **all** accounts of the company are closed for a month, the **month** becomes closed and also locks: fiscal documents and Funrural competence, inventory movements, and payroll. |
| 2 | **Reopen**: only the company owner, mandatory reason, audit trail. Reopening any account of a closed month also reopens the month. |
| 3 | **A late NF of a closed month**: reopen, launch, close again (keeps the Funrural competence correct). |
| 4 | **Accounts without a bank statement** (physical cash, virtual "Sicredi - Marco Filho"): the owner confirms the counted balance by hand to close. |
| 5 | **Locking covers** finance, fiscal, inventory and payroll, as in decision 1. |
| 6 | **Never delete or alter data of a closed period**; a correction after the close goes only through a reopen. (Stated with the decisions; see Q-19 for the purge jobs.) |

## User stories

- **US-1** As the finance clerk, I want to upload the month's Sicredi OFX of an account, so that the system compares it with what was recorded.
- **US-2** As the finance clerk, I want to see what matched, what the bank has that the system lacks, and what the system has that the bank lacks, with the balance difference, so that I fix only the differences.
- **US-3** As the finance clerk, I want to match by hand a line the system could not match, and undo a wrong match, so that legitimate differences in date or grouping don't block the close.
- **US-4** As the owner, I want to close an account for a month once it matches the bank, so that nobody changes that month's money afterwards.
- **US-5** As the owner, I want to close a cash or virtual account by confirming its counted balance, so that accounts without a statement don't block the month.
- **US-6** As the owner, I want the month to close by itself when every account is closed, locking notes, Funrural, stock and payroll, so that what the accountant declared stays as declared.
- **US-7** As the owner, I want to reopen an account or a month with a reason, so that a late NF or an error can still be fixed, with a trail of who did it and why.
- **US-8** As any member, I want a clear message when something falls in a closed month, so that I know who can reopen it.

## Acceptance criteria

Texts users read are pt-BR; texts marked *proposed* need the user's approval (Q-20). Dates are Brasília dates (America/Sao_Paulo): a transaction's `occurred_on`, a settlement's `settled_on`, a movement's `occurred_at` converted to Brasília, an invoice's `issued_on`, a payroll run's competência. Money in cents.

### Slice 1: statement upload and reconciliation (reads and match records only)

- **AC-1 Upload.** Given a member with the reconciliation permission (Q-15) and a `Bank` account, when they upload a Sicredi OFX for month M of that account, then the system reads its lines (date, amount with sign, bank id of the line `FITID`, memo) and its ledger balance with its date, stores them (Q-13) and opens the reconciliation of (account, M). Rule: proposed finance `docs/period-close.md`, Statement.
- **AC-2 Wrong account.** Given an OFX whose bank, branch and account number differ from the account's bank details ([Account](../../../backend/crates/finance/docs/accounts-and-transactions.md), `bank_code`, `branch`, `number`), then it is refused and nothing is stored: "O extrato é de outra conta (banco {banco}, agência {agência}, conta {número})." (*proposed*). How the digits are compared (check digit, leading zeros) is Q-5.
- **AC-3 Period.** Given an OFX that does not cover the whole month M (its start after the 1st or its end before the last day), then it is refused: "O extrato não cobre o mês inteiro de {mm/aaaa}: vai de {dd/mm/aaaa} a {dd/mm/aaaa}." (*proposed*). Lines dated outside M are ignored for the reconciliation of M.
- **AC-4 Invalid file.** Given a file that is not a readable OFX (or CSV, slice 3), above the size limit, or above the line limit (limits Q-5), then it is refused with "Não foi possível ler o extrato: {motivo}." (*proposed*) and nothing is stored.
- **AC-5 Replace.** Given (account, M) already has a statement and is not closed, when a new one is uploaded, then it replaces the previous one; the manual matches whose line still exists (same `FITID`, date and amount) are kept, the others dropped and listed once to the user. Given (account, M) closed, the upload is refused with `period_closed` (AC-16).
- **AC-6 Automatic matching.** Then each statement line is matched to a live transaction of the account dated in M with the same direction and amount, under the date rule of Q-1; each transaction matches at most one line automatically; when two or more candidates fit, nothing is matched automatically and the candidates are suggested. The system side is every live transaction of the account: manual, settlement (`Settlement`), each side of a transfer (`Transfer`), the `Out` of an intercompany payment on an offered account (`Intercompany`, ADR 0025), and #126 offsets that move an account. A barter offset (ADR 0003) never appears: it has no account.
- **AC-7 The three lists.** The reconciliation page shows "Conciliados", "No extrato, falta no sistema" and "No sistema, falta no extrato", each with its count and total, and, side by side, "Saldo do extrato em {dd/mm/aaaa}" and "Saldo do sistema em {dd/mm/aaaa}" with "Diferença" (last day of M). Each system row shows date, description, partner or counterpart account, amount, and links to its lançamento, baixa or transfer.
- **AC-8 Manual match.** Given a line and transactions of the account in M not matched, when the member matches them, then the match is stored with who and when; one line to one transaction always; one line to several transactions (a batch payment) or several lines to one transaction only per Q-2, and only when the totals are equal: "Os valores não batem: extrato {valor}, sistema {valor}." (*proposed*). "Desfazer conciliação" removes a match while (account, M) is open.
- **AC-9 Changes after matching.** Given a matched transaction later corrected (amount, date, account) or removed, or its settlement reversed, while (account, M) is open, then its match is dropped and both sides return to the lists.
- **AC-10 Statement balance.** The statement's closing balance is the OFX ledger balance when its date is the last day of M; otherwise the clerk types the balance printed on the statement for the last day of M (Q-4). It is never inferred from the lines alone.

### Slice 1 (cont.): close and reopen per account, finance lock

- **AC-11 Close a bank account.** Given (account, M) with both "falta" lists empty and "Diferença" R$ 0,00 (Q-6), when the owner chooses "Fechar {conta} em {mm/aaaa}" and confirms, then the close is recorded with the owner, the time, the system balance, the statement's balance and the statement it used; the audit records `finance.account_period.close` (name proposed); the event `AccountPeriodClosed` (proposed) is published. Otherwise the button is disabled with the reason ("Ainda há {n} diferenças." / "O saldo do sistema difere do extrato em {valor}.", *proposed*), and the API refuses with `period_not_reconciled` (proposed).
- **AC-12 Close an account without a statement (decision 4).** Given an account marked "sem extrato" (Q-3), when the owner types the counted balance for the last day of M and it equals the system balance, then it closes as in AC-11 with the counted balance recorded; when it differs, it is refused: "O saldo contado ({valor}) difere do saldo do sistema ({valor}). Acerte os lançamentos antes de fechar." (*proposed*).
- **AC-13 Order.** Closing (account, M) follows Q-7 (recommended: only when (account, M−1) is closed or M is the account's first month to close, Q-8).
- **AC-14 Only the owner** closes and reopens (decisions 1 and 2): a member with any permissions, an integration key, and the assistant get 403 (Q-16 for the assistant).
- **AC-15 The finance lock (decision 1).** Given (account, M) closed, then every write that would create, change, or remove a transaction of that account dated in M, or move one into or out of M, is refused with 422 `period_closed` and nothing is written:
  - a manual lançamento: register, update (ADR 0022 S1), remove;
  - a transfer between accounts: register, update, remove, when either side's account is closed for its date;
  - a settlement (baixa): register, update (ADR 0022 S2), remove (estorno), including the estorno that a purchase, sale, withdrawal or fixation undo would need;
  - an intercompany payment on an offered account that is closed for its date, and its reversal (and see AC-27);
  - a #126 offset dated in M on that account;
  - the account's `opening_balance` or `opening_on` (owner-only correction today), which would change every closed balance: refused while any month of the account is closed (conflict C-2);
  - a new account whose `opening_on` falls in a closed month of the company: refused (Q-9).
- **AC-16 The message.** `period_closed` on an account: "A conta {conta} está fechada em {mm/aaaa}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta." (*proposed*). On a month (AC-20 to AC-24): "O mês {mm/aaaa} está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês." (*proposed*). The screens show the same text and disable the actions on rows of a closed period (state, not permission).
- **AC-17 What stays allowed** on a closed account month: reading; attaching a comprovante or document to a settlement or title (it changes no amount; a nota fiscal document that moves a Funrural competence follows AC-21); editing a title's description; anything dated in an open month. Whether a title's category may change when its settlements are in a closed month is Q-12.
- **AC-18 Reopen (decision 2).** Given (account, M) closed, when the owner chooses "Reabrir" and gives a reason (Q-18 for length), then the close is marked reopened with who, when and the reason (never deleted), the audit records `finance.account_period.reopen`, `AccountPeriodReopened` is published, and the lock of AC-15 lifts. If M was a closed month, it is reopened in the same commit (AC-23). Reopening M also reopens every later month of the account under Q-7's order. The owners are told per Q-14.
- **AC-19 Close again.** Given a reopened (account, M), then closing it again needs AC-11's or AC-12's checks on the current data; the stored statement and its still-valid matches are reused (AC-9).

### Slice 2: the month close and the locks in other modules

- **AC-20 The month closes.** Given every required account of the company (Q-9) closed for M, then M becomes closed in the same commit as the last account close, with who and when; `MonthClosed` (proposed) is published; the page shows "{mm/aaaa}: mês fechado no financeiro".
- **AC-21 Funrural competence locked.** Given M closed, then: (a) a purchase register or the pricing of a purchase whose competence is M (which grows M's withheld payable, [withholdings](../../../backend/crates/finance/docs/withholdings.md), When it is resolved) is refused with `period_closed` (decision 3); (b) a competence move into or out of M, from a live trigger, the startup replay, or the owner's recompute (forced or not), is held with a new pending reason `held_period_closed`, label "Mês fechado" (*proposed*), and is applied only by the recompute after the reopen; (c) a purchase update changing its taxes when its competence is M is refused; (d) the undo of a purchase whose competence is M follows Q-11.
- **AC-22 Fiscal documents locked.** Given M closed, then attaching, importing (screen, assistant, integration key), updating, removing or purging a received invoice whose `issued_on` is in M, or changing an invoice's `issued_on` into or out of M, is refused with `period_closed` (decision 3: reopen, launch, close again); an import batch refuses only those notes and reports each one with the message. Issuing a new NF-e is dated today and never falls in a closed month. A SEFAZ cancellation answer of a note issued in M follows Q-10.
- **AC-23 Inventory movements locked.** Given M closed, then registering a movement whose `occurred_at` (Brasília) is in M is refused with `period_closed`: manual movements, purchase transfers, input-purchase entries, field applications, harvest-closing adjustments. Reversals keep `occurred_at` = now ([transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md)), so a reversal of a movement of M is dated in the open month and is allowed, except the finance consequences of Q-11.
- **AC-24 Scale tickets.** Given M closed, then a ticket whose weighing date is in M (a late ticket, or a date corrected into M) goes to the scale's review queue with the reason "Mês fechado no financeiro" (*proposed*) instead of being posted; nothing is lost (Q-10b). This activates "closed month" in the scale decisions (ticket-correction answer 4, SA-44 (a), ADR 0008 Q-R5 (a)).
- **AC-25 Payroll locked.** Given M closed, then recording a run, a correction version or a reversal version for competência M is refused with `period_closed`; whether charge-profile versions with `valid_from` in M, provision openings with `as_of` in M, and the accountant's PDF are locked is Q-17.
- **AC-26 Reopen the month.** Reopening any account of M reopens M (decision 2). Whether the owner may also reopen the month alone, keeping its accounts closed, for decision 3's late NF, is Q-9b. A reopened month lifts AC-21 to AC-25; it closes again per Q-9b.
- **AC-27 Intercompany (ADR 0025, AC-24 of [shared-company-accounts](shared-company-accounts.md)).** An intercompany payment (or its reversal) dated in a period closed in either company is refused with the existing `period_closed` "O período está fechado em uma das companhias."; which closes count on each side (A's offered account closed for the date, B's month closed, or B's paying account) is Q-12b.
- **AC-28 Nothing of a closed period is deleted or altered (decision 6).** No usecase, job, subscriber or migration writes a row whose governing date is in a closed period of its scope, except the reopen record itself and the exceptions the user decides in Q-19.
- **AC-29 Status read.** A read lists, per month, each required account with its state (aberta, conciliada, fechada, reaberta) and the month's state; the finance home shows the last closed month. Reports do not change their figures; whether they mark closed months is out of scope.

### Slice 3: CSV fallback · Slice 4: launch from a line (both subject to Q-5 and Q-2b)

- **AC-30 CSV.** Given a Sicredi CSV (layout from a sample the user sends, Q-5) for an account and month, then it is read as in AC-1 to AC-5; a CSV without a balance always takes the typed balance of AC-10, and a CSV has no account identity, so the clerk confirms the account.
- **AC-31 Launch a missing line (Q-2b).** Given a line "No extrato, falta no sistema", when the clerk chooses "Lançar", then the new-lançamento form opens prefilled with date, direction, amount and memo as description; saving goes through the normal register (category required) and the line matches the new transaction.

### Cross-cutting

- **AC-32 Audit.** Upload, replace, manual match and unmatch, close, reopen and month close are audited; the statement lines' memos are personal data (third parties' names and documents in PIX memos) and never go to logs.
- **AC-33 Export and purge.** The company export carries the closes and reopens (with reasons) and the statements per Q-13; a company purge deletes them with the company.
- **AC-34 The assistant.** The assistant's previews of a write into a closed period show the refusal; it never closes or reopens, and never reads statement lines (Q-16).

## Rollout and production data (impacts stated by the user)

- Release adds tables and checks only; no existing row changes ([production data](../../../backend/docs/production-data.md)).
- Before the first close of a month, these must be applied in production, or later only through an authorized reopen: the ADR 0038 reclassification of contracts 015 and 006 and its settlement title; the Dr. Marco history in the sócio current account; the inventory fixes of [manual-movement-reversal](manual-movement-reversal.md) (reversal of adjustment `01a1f139-…`, then the correction transfer Marco Antônio → Marco Filho of 75.926,04 kg **dated 29/09/2026**, which AC-23 would refuse once 09/2026 is closed).
- #126's offset date can never fall in a closed period (AC-15).
- The first month to close per account is Q-8.

## Out of scope

- Other banks' formats and Open Finance / bank APIs (Sicredi OFX and CSV only).
- Card bills (fatura) as statements (Q-3).
- Locking titles, purchases, sales, withdrawals and contracts that move no account (Q-12), the harvest close ([harvest-close](harvest-close.md), separate), and the employee time sheet (`staff`, separate close).
- Rewriting reports to mark closed months; the expense report's "último mês fechado" default keeps meaning the last ended calendar month (C-5).
- Automatic categorization of missing lines.

## Open questions

See the PO report (Q-1 to Q-20); each, once answered, goes into the module topic file and this spec.

1. Q-1 Matching date window. 2. Q-2 one-to-many / many-to-one; Q-2b launch from a line. 3. Q-3 which accounts are "sem extrato"; card accounts. 4. Q-4 statement balance date. 5. Q-5 OFX/CSV limits, identity check, sample files. 6. Q-6 close needs zero differences or only equal balance. 7. Q-7 sequential close. 8. Q-8 first month to close. 9. Q-9 required accounts; Q-9b reopen the month alone and re-close. 10. Q-10 SEFAZ cancellation in a closed month; Q-10b late scale tickets. 11. Q-11 purchase undo touching a closed competence. 12. Q-12 non-cash items and title category; Q-12b intercompany sides. 13. Q-13 statement storage and retention (LGPD). 14. Q-14 notifications. 15. Q-15 permissions besides owner. 16. Q-16 the assistant. 17. Q-17 payroll scope and time sheet. 18. Q-18 reopen reason rules. 19. Q-19 purge jobs vs decision 6. 20. Q-20 screen texts.
