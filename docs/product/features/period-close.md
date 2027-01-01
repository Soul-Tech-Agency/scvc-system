# Monthly bank reconciliation and period close

**Status:** **ready**: flow and decisions 1 to 6 by the user on 2026-12-10, Q-1 to Q-20 on 2026-12-14, Q-21 to Q-35, Q-D2, Q-D3 on 2026-12-15 (Decisions below); the open texts and the S1-C1 rulings on 2026-12-19 (Open questions); design in ADR 0045 (`docs/adr/0045-period-close.md`, approved). Slices 1, 2 and 2b are ready; statements are **OFX only** (user, 2026-12-15: there is no CSV; slice 3 and AC-30 withdrawn). The user delivered a full-month Sicredi OFX (Q-5), on which AC-2's account-digit comparison is fixed. · **Backlog:** #129 (the row is not on this branch: Maestro to add it to `backlog.md`) · **Track:** Full (money, locks across five modules, a new upload of personal data, owner-only actions) · **Modules:** `finance` (accounts, transactions, transfers, settlements, withholdings, intercompany payments, offsets), `fiscal` (invoices, import, cancellation), `inventory` (movements), `weighing` (late tickets, date changes), `farming` (applications, slice 2b), `payroll` (runs), `mcp` (the assistant), `notification`, `audit`, `data_export`, frontend · **Company kinds:** `Farm` and `GrainMerchant` (accounts are every company's money, [company kinds](../../../backend/crates/finance/docs/company-kinds.md)); the Funrural lock only matters to a grain merchant, the only kind that withholds

**Rules:** [finance period close](../../../backend/crates/finance/docs/period-close.md) (the statement, reconciliation, closes, reopens, finance lock, month lock, permissions, errors), and what the closed month locks in each module: [fiscal](../../../backend/crates/fiscal/docs/period-close.md), [inventory](../../../backend/crates/inventory/docs/period-close.md), [weighing](../../../backend/crates/weighing/docs/stock.md) (A closed month), [farming](../../../backend/crates/farming/docs/applications.md), [payroll](../../../backend/crates/payroll/docs/period-close.md), [withholdings](../../../backend/crates/finance/docs/withholdings.md) (`held_period_closed`), [intercompany payments](../../../backend/crates/finance/docs/intercompany-payments.md). This spec holds the stories, the acceptance criteria, the decisions and the questions; the ACs point to those sections.

## Problem

Today nothing stops a figure of a past month from changing. A lançamento, a baixa or its estorno, a transfer, or a correction in place (ADR 0022) can be dated in any month after the account's opening; a received NF can be attached with any issue date; the Funrural competence of a month already paid can still grow; a stock movement can be dated in the past; a payroll version can be recorded for any competence. ADR 0022 recorded "no date lock; a finance period close is a future idea" ([finance-entry-correction](finance-entry-correction.md), decision 5). Nobody checks the system's balances against the bank: errors (a baixa on the wrong account, a missing bank fee, a duplicated transfer) are found late, if at all, and the accountant receives figures that can still move after he declared them.

## Who

- **The owner**: wants each month's money to match the bank and stay fixed once it does; closes and reopens.
- **The finance clerk**: uploads the statements and resolves the differences.
- **The accountant** (outside the system): declares the month's Funrural, payroll and notes and needs them not to move afterwards.

## Terms

The glossary is in [finance glossary](../../../backend/crates/finance/docs/glossary.md) (Extrato, Conciliação, Conta sem extrato, Saldo contado, Conta fechada no mês, Mês fechado no financeiro, Reabrir mês, Alterado após o fechamento). "Mês fechado" here is the company's accounting month, not the time sheet's "mês fechado" (`staff`): screens say "Mês fechado no financeiro" wherever both could be confused.

## Decisions (user, 2026-12-10)

| # | Decision |
|---|---|
| F | **Flow.** After a month ends, the user uploads the statement of each account (Sicredi OFX only; the CSV fallback withdrawn by the user 2026-12-15); the system matches statement lines to transactions and settlements and shows three lists: matched, in the statement but missing in the system, in the system but missing in the statement; the system's closing balance must equal the statement's. |
| 1 | **Close per account.** Once an account reconciles, the owner closes it for the month; this locks every movement of that account dated in that month. When **all** accounts of the company are closed for a month, the **month** becomes closed and also locks: fiscal documents and Funrural competence, inventory movements, and payroll. |
| 2 | **Reopen**: only the company owner, mandatory reason, audit trail. Reopening any account of a closed month also reopens the month. |
| 3 | **A late NF of a closed month** (user, 2026-12-29, replaces "reopen, launch, close again"): it enters without a reopen, recorded in the current month with a remark; nothing of the closed month changes. Open with the user (FEC-Q1): the month of its Funrural. |
| 4 | **Accounts without a bank statement** (physical cash, virtual "Sicredi - Magno Filho"): the owner confirms the counted balance by hand to close. |
| 5 | **Locking covers** finance, fiscal, inventory and payroll, as in decision 1. |
| 6 | **Never delete or alter data of a closed period**; a correction after the close goes only through a reopen. |

## Decisions (user, 2026-12-14: every recommendation accepted, except Q-12)

| Q | Decision |
|---|---|
| Q-1 | Automatic match: same amount and direction, date within ±3 days, only when there is a single candidate. |
| Q-2 | One line to several transactions, or several lines to one, only by hand and only with equal totals. |
| Q-2b | "Lançar" on a line missing in the system, in slice 4. |
| Q-3 | "Sem extrato" is a per-account setting made by the owner; cash and card accounts start "sem extrato". |
| Q-4 | The OFX balance when it is of the month's last day; otherwise the clerk types the statement's balance. |
| Q-5 | 2 MB, 5.000 lines, one account per file, the bank, branch and account checked. **Sample (user, 2026-12-15): OFX only, no CSV.** Delivered: a full-month Sicredi OFX (August 2026, 55 entries, BANKID 748, OFX 1.02 SGML, CHARSET 1252), stored privately and never committed, because its memos carry third parties' names and CPFs; any sample in the repository is masked as in `docs/adr/0045-samples/`. |
| Q-6 | To close: no difference in the lists **and** equal balances. |
| Q-7 | In order: closing M needs M−1 closed; reopening M reopens the later months. |
| Q-8 | The first month to close is chosen by the owner per account, after the corrections (ADR 0038, the sócio account history, stock). |
| Q-9 | Required accounts: active at the month's end, plus removed ones with movement in the month; a new account opening in a closed month is refused. |
| Q-9b | "Reabrir mês" alone (fiscal, Funrural, stock, payroll) with a reason, and "Fechar mês" again, both by the owner. |
| Q-10 | A SEFAZ cancellation of a note of a closed month is always recorded; the owner is told; the month is marked "alterado após o fechamento". |
| Q-10b | A scale ticket dated in a closed month goes to the scale's review with "Mês fechado no financeiro" and enters after the reopen. |
| Q-11 | Undoing a purchase whose competence is closed is refused; reopen first. |
| Q-12 | **Not the recommendation.** The 2026-12-10 rule stands: when all accounts close, the month closes and locks fiscal/Funrural, **stock** and payroll, not only Funrural. If the stock lock does not fit v1, it is the next slice; the rule does not change. Titles and contracts that move no account follow what that rule implies (Q-22 (fech.) of 2026-12-15 decides the residue). Built so far: see [What the closed month locks today](#what-the-closed-month-locks-today). |
| Q-12b | Intercompany: refused when A's account is closed **or** B's month is closed. |
| Q-13 | The original file and the lines are kept 5 years; never in logs nor to the assistant. |
| Q-14 | Every reopen: e-mail and WhatsApp to all owners, with the reason. Built for the reopen of an account; reopening only the month tells nobody yet (AC-36). |
| Q-15 | New permissions to upload and to reconcile statements; close and reopen only by the owner. |
| Q-16 | The assistant only reads the months' and accounts' state; never uploads, reads lines, closes or reopens. |
| Q-17 | Payroll: the runs of the competência are locked; charge profiles and provisions stay open; the time clock keeps its own close. |
| Q-18 | Reopen reason: at least 10 characters, up to 5,000 (BAL-32, 2026-12-29; it was 200). |
| Q-19 | The mandatory purges (retention, LGPD, company deletion) keep running, audited, outside the lock. |
| Q-20 | Screen texts marked *proposed*: the designer proposes the final ones, the user approves. |

Also applies: #126 (user 2026-12-10 Q-4, and 2026-12-14 group D): an encontro de contas is never dated inside a closed period; it has no account, so the company month governs by its agreement date, and its reversal in a closed month is refused too. Not built (AC-40).

## Decisions (user, 2026-12-15: every recommendation accepted)

Codes that other specs also use carry the suffix "(fech.)" (user, 2026-12-15). Q-27 to Q-35, Q-D2 and Q-D3 come from ADR 0045 (`docs/adr/0045-period-close.md`, approved).

| Q | Decision |
|---|---|
| Q-21 | The month close ships before the stock lock, with the notice "Neste mês o estoque ainda não fica travado." until slice 2b ships; then 2b applies to every month already closed. |
| Q-22 (fech.) | In a closed month, titles without a settlement there, contracts, fixations, and the cancellation of a sale or withdrawal without a settlement stay free; the barter offset (no account) is locked by the closed month of its date. The barter lock is not built (AC-42). |
| Q-23 (fech.) | An account whose first month to close is after M is not required to close M. |
| Q-24 (fech.) | Attaching or replacing the accountant's PDF of a payroll of a closed month is allowed. |
| Q-25 | The statements' 5 years count from 1 January of the year after the statement's month (the kernel rule for documents kept by law). |
| Q-26 (fech.) | "Alterado após o fechamento" belongs to that close: a reopen and a new close start without it; the old close keeps it in the history. |
| Q-27 | Statements are kept as the bank sent them until the retention ends; in the partner name review they show as "Guarda obrigatória por lei" (a partner's LGPD purge doesn't change memos). |
| Q-28 (fech.) | "Reabrir mês" reopens only that month; later months stay closed. |
| Q-29 (fech.) | A manual match may join lines and transactions of different signs; the signed totals must be equal. |
| Q-30 (fech.) | Funrural held by "Mês fechado" is applied when the owner runs the recompute after the reopen; the reopen never recomputes by itself. |
| Q-31 | Once an account has a closed month, every earlier date of it is locked too, the months before its first month to close included. |
| Q-32 | Only an owner grants "Enviar extrato" and "Conciliar extrato". |
| Q-33 | Payroll guides and cost-center allocations of a closed month are locked too; the payroll import counts as recording runs. |
| Q-34 | A paid title's plantio doesn't change while its settlement is on a locked date (as the category). |
| Q-35 | Until the scale's review queue exists, a ticket of a closed month stays "recusado: mês fechado no financeiro", in a filter of its own with a notice, and is posted by itself when the month reopens (temporary). |
| Q-D2 | "Sem extrato" and the first month change only while the account has no closed month. |
| Q-D3 | "Marcar como conferida": not now. |

Together, Q-23 (fech.) and Q-31: an account starting to close later doesn't hold back the company's earlier months, and once it closes its first month, its earlier dates lock as well.

## Slices

| Slice | What the user gets | ACs |
|---|---|---|
| 1 | upload a Sicredi OFX, see the three lists, match by hand, close and reopen each account; the account's money up to its last closed month is locked | AC-1 to AC-19, AC-32 to AC-36, AC-44 |
| 2 | the month closes when every account is closed; notes, Funrural, payroll, offsets and intercompany of the month are locked; "Reabrir mês" / "Fechar mês"; SEFAZ cancellation marked; ships before 2b with the stock notice. See [What the closed month locks today](#what-the-closed-month-locks-today) | AC-20 to AC-22, AC-25 to AC-29, AC-37 to AC-40, AC-42, AC-43 |
| 2b | the stock of a closed month is locked: manual movements refused, late scale tickets held as "recusado: mês fechado no financeiro" and posted by themselves on reopen, field applications refused | AC-23, AC-24, AC-41 |
| ~~3~~ | ~~Sicredi CSV~~: withdrawn by the user 2026-12-15 (OFX only) | ~~AC-30~~ |
| 4 | "Lançar" a line missing in the system; specified in [post-from-statement.md](post-from-statement.md) (#177) | AC-31 |

**Why the stock lock is slice 2b, not v1 (slices 1 and 2).** The rule is unchanged; only its delivery is separate. The stock is written by five sources, three of them asynchronous (scale tickets from `weighing`, field applications from `farming`, and `finance`'s purchase, input-purchase and harvest-closing events), and a ticket of a closed month must not be lost but held and posted after the reopen (Q-10b, Q-35), which adds a refusal code, a filter and an automatic repost in `weighing`. Each of those writers takes the month's lock in its own transaction (ADR 0045; the harvest-closing race accepted in ADR 0032 D8 is not reused, because of decision 6). Fiscal, Funrural and payroll are synchronous writes and fit slice 2. Slice 2b is built right after slice 2; slice 2 ships first with the notice "Neste mês o estoque ainda não fica travado." (Q-21), and 2b, once shipped, applies to every month already closed.

## User stories

- **US-1** As the finance clerk, I want to upload the month's Sicredi OFX of an account, so that the system compares it with what was recorded.
- **US-2** As the finance clerk, I want to see what matched, what the bank has that the system lacks, and what the system has that the bank lacks, with the balance difference, so that I fix only the differences.
- **US-3** As the finance clerk, I want to match by hand a line the system could not match, and undo a wrong match, so that legitimate differences in date or grouping don't block the close.
- **US-4** As the owner, I want to close an account for a month once it matches the bank, so that nobody changes that month's money afterwards.
- **US-5** As the owner, I want to close a cash, card or virtual account by confirming its counted balance, so that accounts without a statement don't block the month.
- **US-6** As the owner, I want the month to close by itself when every account is closed, locking notes, Funrural, stock and payroll, so that what the accountant declared stays as declared.
- **US-7** As the owner, I want to reopen an account or only the month with a reason, so that a late NF or an error can still be fixed, with a trail of who did it and why, and the other owners told.
- **US-8** As any member, I want a clear message when something falls in a closed month, so that I know who can reopen it.

## Acceptance criteria

Texts users read are pt-BR; texts marked *proposed* are drafted by the designer and approved by the user (Q-20). Dates are Brasília dates. Money in cents. Section names refer to [finance period close](../../../backend/crates/finance/docs/period-close.md) unless another file is named.

### Slice 1: statement, reconciliation, close and reopen per account, finance lock

- **AC-1 Upload.** Given a member with `bank_statement:create` (or the owner) and an account marked "com extrato", when they upload a Sicredi OFX for month M, then the system reads its lines (date, signed amount, `FITID`, memo) and its ledger balance with its date, stores the file and the lines, and opens the reconciliation of (account, M). Given M is the current or a future month, then 422 `period_not_ended`, "O mês {mm/aaaa} ainda não terminou.", nothing stored; the current month's reconciliation and month page show "O mês ainda não terminou. O extrato e o fechamento ficam para depois de {dd/mm/aaaa}." ({dd/mm/aaaa} is M's last day). Given an integration key, whatever its permissions, then the upload and the match answer 403 "Chaves de integração não enviam nem conciliam extratos.". Rule: Statement; Errors.
- **AC-2 Wrong account.** Given an OFX whose bank, branch and account number differ from the account's bank details, then it is refused, nothing stored: "O extrato é de outra conta (banco {banco}, agência {agência}, conta {número})." (*proposed*). The digit comparison (check digit, leading zeros) is fixed on the user's sample OFX. Rule: Statement, Identity.
- **AC-3 Period.** Given an OFX that does not cover all of M, then it is refused: "O extrato não cobre o mês inteiro de {mm/aaaa}: vai de {dd/mm/aaaa} a {dd/mm/aaaa}." (*proposed*). Lines outside M are ignored for M. Rule: Statement, Period.
- **AC-4 Invalid file.** Given a file that is not a readable OFX, above 2 MB, or above 5.000 lines, then it is refused with "Não foi possível ler o extrato: {motivo}" (approved 2026-12-19), nothing stored. Rule: Statement, Limits.
- **AC-5 Replace.** Given (account, M) has a statement and is open, when a new one is uploaded, then it replaces it; manual matches whose line still exists (same `FITID`, date, amount) are kept, the others dropped and listed once. Given (account, M) closed, then `period_closed`. Rule: Statement, Replace.
- **AC-6 Automatic match.** Given a line and the live transactions of the account dated in M (manual, settlement, each transfer side, the `Out` of an intercompany payment on an offered account), when exactly one has the same direction and amount and a date within 3 days of the line, then they match; a transaction takes at most one automatic match; with two or more candidates nothing matches and they are suggested. A line with suggestions reads "Sugestão: {n} lançamentos" (singular "Sugestão: 1 lançamento", for a line whose one candidate another line also wants; ADR 0045 R7.4). A #126 or barter offset never appears. Given the system side above its cap, then 422 `reconciliation_too_large`, "Este mês tem lançamentos demais para conciliar de uma vez.". Rule: Reconciliation; Errors.
- **AC-7 The three lists.** The page shows "Conciliados", "No extrato, falta no sistema", "No sistema, falta no extrato", each with count and total, and "Saldo do extrato em {dd/mm/aaaa}", "Saldo do sistema em {dd/mm/aaaa}" and "Diferença" for M's last day; each system row shows date, description, partner or counterpart account, amount, and links to its lançamento, baixa or transfer. Rule: Reconciliation, The lists.
- **AC-8 Manual match.** Given a member with `bank_statement:reconcile`, when they match one line to one transaction, or one line to several transactions, or several lines to one transaction, then it is stored with who and when, only if the signed totals are equal (lines and transactions may have different signs, e.g. a bank estorno; Q-29 (fech.)); otherwise "Os valores não batem: extrato {valor}, sistema {valor}." (*proposed*). The API's other refusals: an empty side, "Escolha ao menos uma linha e um lançamento."; more than 50 on a side, "Escolha no máximo 50 linhas ou 50 lançamentos de cada vez."; n:m, "Concilie uma linha com vários lançamentos, ou várias linhas com um lançamento."; a line or transaction already in a manual match, 409 `already_matched`, "Esta linha ou este lançamento já está conciliado.". A match saved shows the toast "Conciliado.". "Desfazer conciliação" removes a match while (account, M) is open. Rule: Reconciliation, Manual match; Errors.
- **AC-9 Changes after matching.** Given a matched transaction corrected (amount, date, account), removed, or whose settlement is reversed, while (account, M) is open, then the match is dropped and both sides return to the lists. Rule: Reconciliation, Changes.
- **AC-10 Statement balance.** Given the OFX ledger balance is dated M's last day, then it is the statement's balance; otherwise the clerk types the balance printed for M's last day; never inferred from the lines. A typed balance saved shows the toast "Saldo informado.". Rule: Statement, Balance compared.
- **AC-11 Close a bank account.** Given (account, M) with both "falta" lists empty **and** Diferença R$ 0,00, when the owner chooses "Fechar {conta} em {mm/aaaa}" and confirms, then the close is recorded (owner, time, system balance, statement balance, statement), audited `finance.account_period.close`, and `AccountPeriodClosed` is published. Otherwise the button is disabled with the reason ("Ainda há {n} diferenças." / "O saldo do sistema difere do extrato em {valor}.", *proposed*) and the API answers `period_not_reconciled`. Rule: Close per account.
- **AC-12 Close an account without a statement.** Given an account "sem extrato", when the owner types the counted balance for M's last day and it equals the system balance, then it closes as in AC-11 with the counted balance; otherwise "O saldo contado ({valor}) difere do saldo do sistema ({valor}). Acerte os lançamentos antes de fechar." (*proposed*). Rule: Accounts without a statement.
- **AC-13 Order and first month.** Given (account, M−1) not closed and M not the account's first month to close, when the owner closes (account, M), then `period_close_order`: "Feche {mm/aaaa} desta conta antes." (*proposed*); given M is before the account's first month to close (no month to name), "Esta conta só fecha a partir do primeiro mês escolhido nas configurações.". Given the account has no first month chosen, then `first_close_month_missing`. The owner chooses each account's first month in its settings; that setting and "sem extrato" change only while the account has no closed month (`close_settings_locked`, Q-D2). Rule: Close per account, Order; Accounts without a statement and the first month.
- **AC-14 Only the owner** closes, reopens, marks "sem extrato" and chooses the first month: a member with any permissions, an integration key and the assistant get 403. Rule: Who does what.
- **AC-15 The finance lock.** Given an account whose last closed month is M, then every date of it up to M's last day is locked, the months before its first month to close included (Q-31), and every write that would create, change or remove a transaction of that account on a locked date, or move one into or out of it, answers 422 `period_closed` and writes nothing: manual lançamento (register, update, remove); transfer (either side's account closed for its date); settlement (register, update, estorno, including the estorno a purchase, sale, withdrawal, fixation or service-statement undo needs); the account's `opening_balance` or `opening_on` while any month of it is closed; a new account whose `opening_on` is in a closed month of the company (built now, in slice 1: user, 2026-12-19, S1-C1 ruling 2); a title's category or plantio change (Q-34) while one of its live settlements is on a locked (account, date), and also while an intercompany settlement of it with no account on the paying side falls in a closed month of the title's company, by the title's company and date (user, 2026-12-19, S1-C1 ruling 3). Rule: The finance lock; Required accounts, New account; Month lock, Intercompany.
- **AC-16 The message.** On an account: "A conta {conta} está fechada em {mm/aaaa}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta." On a month: "O mês {mm/aaaa} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês." (both *proposed*). On an account, {mm/aaaa} is the month of the entry being written, not the account's last closed month (user, 2026-12-19, S1-C1 ruling 1; a change of `opening_balance` or `opening_on` names the last closed month, ADR 0045 R8.3 (a)). The screens show the same text and disable the actions on rows of a closed period. Rule: Errors.
- **AC-17 What stays allowed** on a closed (account, M): reading; attaching a comprovante or document to a settlement or title (a nota fiscal document that moves a Funrural competence follows AC-21 (b)); a title's description; titles with no settlement on a locked date (create, amounts, due dates, installments); contracts and fixations; the cancellation of a sale or withdrawal without a settlement (Q-22 (fech.)); anything on an open date. Rule: The finance lock, Stays free.
- **AC-18 Reopen an account.** Given (account, M) closed, when the owner chooses "Reabrir" with a reason of 10 to 5,000 characters, then the close is marked reopened (who, when, reason; never deleted), audited `finance.account_period.reopen`, `AccountPeriodReopened` is published, the lock lifts, every later closed month of the account reopens, and if M (or a later month requiring the account) was a closed month, it reopens in the same commit. A shorter reason: "O motivo precisa ter pelo menos 10 caracteres."; a longer one: "O motivo é grande demais para guardar." (*proposed*). Rule: Reopen.
- **AC-19 Close again.** Given a reopened (account, M), then closing it again runs AC-11's or AC-12's checks on current data, reusing the stored statement and its still-valid matches. Rule: Close per account, Close again.
- **AC-32 Audit and personal data.** Upload, replace, match, unmatch, close, reopen, month close and month reopen are audited; statement memos are personal data and never go to logs or to an audit's clear fields. Rule: Who does what, Audit; Statement, Personal data.
- **AC-33 Export, retention and purge.** The company export carries the closes and reopens (with reasons) and the statements; the original file and lines are kept as the bank sent them for 5 years counted from 1 January of the year after M (Q-25) and then deleted by a daily job, audited; a company purge deletes them. A partner's LGPD purge doesn't change memos, and the partner name review lists a matching memo as "Guarda obrigatória por lei" (Q-27). Rule: Statement, Retention and Personal data; Who does what, Export.
- **AC-34 The assistant.** The assistant reads only the state of months and accounts; its previews of a write into a closed period show the refusal; it never uploads, reads statement lines, closes or reopens. Rule: Who does what, The assistant.
- **AC-35 "Sem extrato" setting.** Given the release, then `Cash` and `Card` accounts start "sem extrato" and `Bank` accounts "com extrato"; the owner changes the setting per account (e.g. "Sicredi - Magno Filho" to "sem extrato"); a statement is never uploaded to an account "sem extrato". Rule: Accounts without a statement.
- **AC-36 Reopen notice.** **Built for the account only:** reopening an account sends the notice; reopening only the month sends nothing and tells nobody (`MonthReopened` is not published), it only records who reopened and the reason. Decided: given any reopen (account or month), then every owner of the company receives an e-mail and a WhatsApp with who reopened, what, when and the reason, in the texts of [finance period close](../../../backend/crates/finance/docs/period-close.md), Reopen notice (approved by the Maestro under the user's delegation of 2026-12-19). For example, a month reopen by e-mail: subject "Mês 11/2026 reaberto — {companhia}", body "{nome} reabriu o mês 11/2026 no financeiro da companhia {companhia}, em 19/12/2026 às 14:30." / "Motivo: {motivo}" / "Até o mês ser fechado de novo, notas fiscais, Funrural, folha, encontros de contas e pagamentos entre companhias desse mês podem ser alterados. As contas continuam fechadas. Veja no {app}."; by WhatsApp: "Fechamento reaberto na companhia {companhia}: {nome} reabriu o mês 11/2026 no dia 19/12/2026 às 14:30. Motivo: {motivo}. Veja os detalhes no {app}.". Rule: Reopen, Told; Reopen notice.
- **AC-44 Granting the statement permissions.** Given a member who is not an owner, when they try to grant "Enviar extrato" or "Conciliar extrato", then it is refused; an owner grants them; integration keys never hold them (Q-32). Rule: Who does what, Granting.

### Slice 2: the month close and the locks of fiscal, Funrural, payroll, offsets and intercompany

#### What the closed month locks today

The user's rule (2026-12-29): once a month is closed, everything of that month's finance is locked. A closed month refuses:

- "Não cobrar" and its reversal, also between companies (a closed month of either one);
- a title paid by another person, and its undo;
- a payment between companies and its reversal (a closed month of either one); with a credit card, also its refund and the refund's undo (the paying company's month);
- the category and the plantio of a title paid by another company or by another person in that month;
- a new account, or a new opening date, in that month or before it;
- a write on a transaction of a removed or restored account in that month;
- the payroll of that competência: runs, imports, corrections, reversals, guides and allocations (AC-25);
- a received nota fiscal of the month; a new one that arrives late enters as late (AC-22);
- a grain purchase or an input purchase dated in it, its price, its taxes and its undoing, and the undoing of a purchase whose Funrural is in it (AC-21);
- the price, the buyer, the load and the canceling of a sale dated in it; the lousa of a day of it; a fixation of a day of it, or that prices a sale of it;
- a payment of a purchase, of a freight or of a Funrural guide dated in it, whatever the account;
- a bill typed by hand and a freight's bill due in it, created, changed or removed without a payment; the due date of any bill, into it or out of it; the bill's description stays free;
- the bill made from a nota fiscal of it, or with an installment due in it; a late note counts in the month it was recorded in;
- the fee of a withdrawal dated in it, and the withdrawal's cancellation;
- a salary of that competência: typed, canceled, its additions, deductions (the ones that repeat every month too) and advances; paying it stays free;
- a service statement issued in it, and its reversal;
- a broker's commission earned in it, when the contract's brokerage changes or the contract is removed;
- the due date of its Funrural guide, when the tax's settings change: the guide keeps its date;
- a barter offset dated in it, and its reversal (AC-42);
- the stock (slice 2b).

A change that comes by itself is never lost: a Funrural move is held as "Mês fechado", a waiting load stays without a price, a ticket stays in "Mês fechado", the automatic salary stays "Não lançado", and the Funrural of a purchase undone just after the close stays in the month ("Compra desfeita"), all in sight until the month is reopened.

Other transactions, transfers, settlements and card entries are locked by the close of their **account** (slice 1), not by the month. That includes an employee's salary: paying it is held by the account's close. **Not built:** encontros de contas (AC-40).

- **AC-20 The month closes.** Given every required account closed for M (active on M's last day, plus removed ones with a live transaction in M; an account whose first month to close is after M is not required, Q-23 (fech.); one with no first month chosen is required and blocks), then M closes in the same commit as the last account close, with who and when; `MonthClosed` is published (not built: only the audit is written); the page shows "{mm/aaaa}: mês fechado no financeiro". Rule: Required accounts and the month.
- **AC-21 Funrural competence locked.** Given M closed, then: (a) a purchase register or pricing whose competence is M is refused with `period_closed`; (b) a competence move into or out of M (live trigger, startup replay, recompute forced or not) is held with `held_period_closed`, "Mês fechado" (*proposed*), and applied only when the owner runs the recompute after the reopen, never by the reopen itself (Q-30 (fech.)); (c) a purchase update changing its taxes when its competence is M is refused; (d) undoing a purchase whose competence is M is refused. Rule: Month lock, Funrural; [withholdings](../../../backend/crates/finance/docs/withholdings.md) Competence.
- **AC-22 Fiscal documents locked.** Given M closed, then a new received note of M enters as late, in the current month; and attaching or importing onto an existing one (screen, assistant, integration key), updating, removing or purging a received invoice of M (a late one is of the month it was recorded in), or moving an invoice's `issued_on` into or out of M, is refused with `period_closed`; an import batch refuses only those notes and reports each one. Issuing an NF-e is dated today and is not affected. Rule: [fiscal period close](../../../backend/crates/fiscal/docs/period-close.md).
- **AC-25 Payroll locked.** Given M closed, then recording or importing a run, a correction version or a reversal version for competência M, recording, changing or removing a guide of M, and setting, clearing or snapshotting a cost-center allocation of M (Q-33) are refused with `period_closed`; charge-profile versions and provision openings are not locked; attaching or replacing the accountant's PDF is allowed (Q-24 (fech.)); the time sheet keeps its own close. Rule: [payroll period close](../../../backend/crates/payroll/docs/period-close.md).
- **AC-26 Reopen through an account.** Given M closed, when the owner reopens any account of M, then M reopens (decision 2) and AC-21, AC-22, AC-25 (and AC-23, AC-24 from slice 2b) lift; once every required account is closed again, M closes again by itself (AC-20). Rule: Reopen, Account.
- **AC-27 Intercompany.** Given an intercompany payment (or its reversal) whose date is in a closed (account, month) of the offering company's account **or** in a closed month of the paying company, then it is refused with `period_closed` (`scope = intercompany`), "O mês {MM/AAAA} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas." ({nome}: the company whose month or account is closed), the same text for every user and on both sides (user's own text, 2026-12-19; ADR 0045 R8.4). Accepted risk (user, 2026-12-19): a member of the paying company learns whether the other company's month is open or closed, never amounts. Rule: Month lock, Intercompany.
- **AC-28 Nothing of a closed period is deleted or altered.** No usecase, job, subscriber or migration writes a row whose governing date is in a closed period of its scope, except the close and reopen records themselves and the mandatory purges (retention jobs, a partner's LGPD purge, the company purge), which keep running and are audited. Rule: Who does what, Purges.
- **AC-29 Status read.** A read lists, per month, each required account with its state (aberta, conciliada, fechada, reaberta) and the month's state (aberto, fechado, reaberto, alterado após o fechamento); the finance home shows the last closed month. Readable by the owner or `account:read`, and by the assistant. Reports do not change their figures. Rule: Who does what.
- **AC-37 Reopen the month alone.** Given M closed, when the owner chooses "Reabrir mês" with a reason (10 to 5,000 characters), then only M's month lock lifts (fiscal, Funrural, payroll, and stock from slice 2b), its accounts and every later month stay closed (Q-28 (fech.)), the dialog warns that the cumulative figures shown for later closed months (stock balance, Funrural to date) may change while M is open ("Os meses seguintes continuam fechados, mas o saldo de estoque e o Funrural acumulado que eles mostram podem mudar enquanto este mês estiver reaberto."; farm: "Os meses seguintes continuam fechados, mas o saldo de estoque que eles mostram pode mudar enquanto este mês estiver reaberto."; approved by the Maestro under the user's delegation of 2026-12-19), the reopen is recorded and audited `finance.month_period.reopen`, `MonthReopened` is published, and the owners are told (AC-36). Not built: the event and the notice; and today the month lock that lifts is only the one in [What the closed month locks today](#what-the-closed-month-locks-today). Rule: Reopen, Month alone.
- **AC-38 Close the month again.** Given M reopened alone and every required account still closed, when the owner chooses "Fechar mês", then M closes again (AC-20's record, event and audit); with any required account open, the button is disabled and names the open accounts. Rule: Required accounts, "Fechar mês".
- **AC-39 SEFAZ cancellation in a closed month.** Given a note issued in closed M, when its SEFAZ cancellation answer arrives (or the user cancels it), then the cancellation is recorded, every owner is told, and M's close shows "Alterado após o fechamento" (*proposed*); after a reopen and a new close, the new close has no mark and the old one keeps it in the history (Q-26 (fech.)). Rule: A SEFAZ cancellation; [fiscal period close](../../../backend/crates/fiscal/docs/period-close.md).
- **AC-40 Offsets (#126).** Not built. Given M closed, then registering an encontro de contas whose agreement date is in M, or reversing one dated in M, is refused with `period_closed`. Rule: Month lock, Offsets; spec [offset-settlement](offset-settlement.md) (on its branch).
- **AC-42 Barter offset.** Given M closed, then creating or reversing a barter offset whose date (the sale's) is in M is refused with `period_closed` (Q-22 (fech.)). Rule: Month lock, Offsets.
- **AC-43 Stock notice before slice 2b.** Given slice 2b is not shipped and M is closed, then M's screens say that the stock is not locked yet. The text: "O mês fechado ainda não trava o estoque." Once slice 2b ships, the text goes away and the stock lock applies to every closed month (Q-21). Rule: Month lock, Before slice 2b.

### Slice 2b: the stock lock

- **AC-23 Inventory movements locked.** Given M closed in a company, then a manual movement (single, batch, batch preview) whose `occurred_at` (Brasília) is in M, or a transfer between companies whose origin or destination company has M closed, is refused with `period_closed`, nothing written (a batch names the item). A grain purchase, an input purchase, or a harvest closing dated in M is refused by `finance` before it asks the stock; one accepted while M was open enters the stock once, with its own date, even when M closes before the stock handles it. A reversal takes the date of the movement it undoes (user, 2026-12-29), so in M it is refused too; the reversal of a purchase's transfer also follows AC-21 (d). Rule: [inventory period close](../../../backend/crates/inventory/docs/period-close.md).
- **AC-24 Scale tickets.** Given M closed, then a ticket whose weighing date is in M (a late ticket, or a date corrected into M) is not posted: it shows "Recusado: mês fechado no financeiro" (*proposed*), in a filter of its own in the ticket list with a notice, and when the owner reopens M it is posted by itself; if M closed again before that, it waits for the next reopen; nothing is lost. Temporary (Q-35): once the scale's review queue (ADR 0008 Delta 1) exists, these tickets are listed there. Rule: [weighing stock](../../../backend/crates/weighing/docs/stock.md), A closed month.
- **AC-41 Field applications.** Given M closed, then an application whose exits fall in M ends `Rejected` with `period_closed` and is sent again ("Lançar de novo") after the reopen. Rule: [farming applications](../../../backend/crates/farming/docs/applications.md).

### Slice 4: launch from a line

- ~~**AC-30 CSV.**~~ **Withdrawn by the user on 2026-12-15**: statements are OFX only; there is no Sicredi CSV. The number is not reused.
- **AC-31 Launch a missing line.** Given a line "No extrato, falta no sistema", when the clerk chooses "Lançar", then a window opens with the line's date, direction and amount and its text as description, the category is required, and the lançamento is saved already matched to the line. Detailed in [post-from-statement.md](post-from-statement.md) (#177). Rule: Reconciliation, "Lançar".

## Rollout and production data

- The release adds tables and checks only; no existing row changes ([production data](../../../backend/docs/production-data.md)).
- Before the first close of a month, these must be applied in production, or later only through an authorized reopen: the ADR 0038 reclassification of the partner sales and its settlement title; a sócio's history in the sócio current account (#128, P-2: his old bills, the grain bought from him included); the inventory fixes of [manual-movement-reversal](manual-movement-reversal.md) (a correction transfer **dated in a month** is refused once that month is closed, from slice 2b on; the transfer's weight and date are a decision kept by the owner).
- The scale tickets 2148 to 2156 (2026-12-04 to 12-10) enter before 12/2026 is closed.
- Each account's first month to close is the owner's choice (Q-8).

## For later

- The month's page warns before the close while the review tab "Mês fechado" is not empty, so a reopened month is not closed again before its tickets enter.

## Out of scope

- Other banks' formats and Open Finance / bank APIs.
- Card bills (fatura) as statements: a card account closes by its counted balance.
- The harvest close ([harvest-close](harvest-close.md), separate) and the employee time sheet (`staff`, separate close).
- Rewriting reports to mark closed months; the expense report's "último mês fechado" default keeps meaning the last ended calendar month.
- Automatic categorization of missing lines.
- Uploading statements through an integration key or the assistant.

## Open questions

Every rule question is answered (2026-12-15). The user delivered the Sicredi OFX (Q-5; OFX only, no CSV); AC-2's account-digit comparison is fixed on it, with any committed sample masked as in `docs/adr/0045-samples/`.

**Texts of 2026-12-19.** The user delegated the open texts to the Maestro, who approved: AC-1's `period_not_ended`, current-month state and integration-key refusal; AC-4's `statement_invalid`; AC-6's suggestion singular and `reconciliation_too_large`; AC-8's match refusals and the toast "Conciliado."; AC-10's toast "Saldo informado."; AC-13's month-less `period_close_order`. The user wrote AC-27's intercompany text himself and ruled S1-C1 (1) to (3) (AC-15, AC-16). The Maestro, under the same delegation, approved the PO's drafts of AC-36's reopen notice and AC-37's warning.

Still open (not decided here):
- Paging the "sem extrato" account's list of the month's movements beyond 50 (`reconciliation.md`, Layout: sem extrato).
- Recipients of the reopen notice: Q-14 and AC-36 say every owner; whether the company's accountant also receives it is not decided, nor how `notification` would find the accountant's contact (its `RecipientDirectory` reads members and owners).
