# Period close: bank reconciliation, account close, month close (#129)

Decided by the user on 2026-12-10 (flow and decisions 1 to 6), 2026-12-14 (Q-1 to Q-20) and 2026-12-15 (Q-21 to Q-35, Q-D2, Q-D3; every recommendation accepted). Not built. Spec, stories and ACs: `docs/product/features/period-close.md`; design (locks, races, tables, routes, the full error list): `docs/adr/0045-period-close.md` (both at the repository root). Texts marked *proposed* are drafted by the designer and approved by the user (Q-20). Question codes that other specs also use carry the suffix "(fech.)" (user, 2026-12-15).

| Slice | Scope |
|---|---|
| 1 | statement (Sicredi OFX), reconciliation, close and reopen per account, the finance lock |
| 2 | month close and reopen, the locks of fiscal documents and Funrural competence, payroll, offsets (#126 and barter), intercompany. Ships before slice 2b, with the stock notice (Q-21) |
| 2b | the stock lock: `inventory` movements, `weighing` tickets, `farming` applications. Applies to every month already closed when it ships |
| ~~3~~ | ~~Sicredi CSV~~: withdrawn by the user 2026-12-15 (statements are OFX only) |
| 4 | "Lançar" a line missing in the system |

Dates are Brasília dates (America/Sao_Paulo). Money in cents.

## Statement (`BankStatement`, `StatementLine`)

| Rule | |
|---|---|
| Scope | one per (account, month M); only an account "com extrato" (see Accounts without a statement) |
| Formats | Sicredi OFX only (slice 1; user, 2026-12-15: there is no CSV). The user's full-month OFX (August 2026, 55 entries, BANKID 748, OFX 1.02 SGML, CHARSET 1252) is stored privately and never committed; any committed sample is masked as in `docs/adr/0045-samples/`. Other banks and bank APIs are out of scope; no upload through an integration key or the assistant |
| Limits | 2 MB, 5.000 lines, one account per file (Q-5); beyond them, or unreadable: refused, nothing stored |
| Identity | the OFX's bank, branch and account number must match the account's `BankDetails`; otherwise refused, nothing stored. The digit comparison (check digit, leading zeros) is fixed in ADR 0045 (`same_account`) on the user's full-month OFX |
| Period | the file covers the whole month; lines dated outside M are ignored for M |
| Balance compared | the OFX ledger balance when dated M's last day; otherwise the clerk types the balance printed for M's last day (Q-4); never inferred from the lines |
| Line | date, signed amount, the bank's line id (`FITID`), memo |
| Replace | while (account, M) is open, a new upload replaces the statement; manual matches whose line still exists (same `FITID`, date, amount) are kept, the others dropped and listed once. On a closed (account, M): `period_closed` |
| Retention (Q-13, Q-25) | the original file and its lines are kept 5 years counted from 1 January of the year after M (the kernel's counting for documents kept by law, CTN art. 173 I), then deleted by a daily retention job, audited (Q-19) |
| Personal data (Q-27) | memos carry third parties' names and CPFs (PIX): never in logs, never to the assistant, never in an audit's clear fields. A statement stays as the bank sent it until its retention ends: a partner's LGPD purge doesn't search or change memos, and the partner name review (#91) lists a memo that matches a purged partner's name as "Guarda obrigatória por lei" (legal basis: keeping bank records, CTN art. 173 I and 195). Exported memos go through the CSV formula guard |

## Reconciliation (`StatementMatch`)

- **System side:** every live transaction of the account with `occurred_on` in M: `Manual`, `Settlement`, each side of a `Transfer`, the `Out` of an `Intercompany` payment on an offered account. #126 and barter offsets have no account and never appear.
- **Automatic match (Q-1):** same direction and amount, dated within 3 days of the line, and the **only** candidate; a transaction takes at most one automatic match. Two or more candidates: none matched, they are suggested.
- **Manual match (Q-2, Q-29 (fech.)):** by the owner or `bank_statement:reconcile`: one line to one transaction, one line to several transactions, or several lines to one transaction. Lines and transactions may have different signs (a bank estorno, for example): the **signed** totals (`In` +, `Out` −) must be equal, otherwise "Os valores não batem: extrato {valor}, sistema {valor}." (*proposed*). Records who and when. Groups are never matched automatically.
- **Unmatch:** "Desfazer conciliação" while (account, M) is open.
- **Changes:** a matched transaction corrected (amount, date, account), removed, or whose settlement is reversed, while (account, M) is open, loses its match; both sides return to the lists.
- **The lists:** "Conciliados", "No extrato, falta no sistema", "No sistema, falta no extrato", each with count and signed total; "Saldo do extrato em {dd/mm/aaaa}", "Saldo do sistema em {dd/mm/aaaa}" and "Diferença" for M's last day. The system balance is `opening_balance` plus the live transactions up to M's last day, as `balance_after` computes it (`docs/accounts-and-transactions.md`).
- **"Lançar" (slice 4, Q-2b):** opens the new manual transaction prefilled (date, direction, amount, memo as description); saving is the normal `register` (category required) and the line matches it.
- **"Marcar como conferida"** (designer Q-D3): not now (user, 2026-12-15).

## Accounts without a statement and the first month (Q-3, Q-8, Q-D2, decision 4)

- **"Sem extrato"** is a per-account setting set by the owner only. Without a setting: `Cash` and `Card` are "sem extrato", `Bank` is "com extrato". The owner marks virtual accounts (e.g. "Sicredi - Marco Filho"). A card bill is never a statement.
- **Closing one:** the owner types the counted balance for M's last day; it must equal the system balance ("O saldo contado ({valor}) difere do saldo do sistema ({valor}). Acerte os lançamentos antes de fechar.", *proposed*).
- **First month to close:** chosen by the owner per account, in the account's settings, after the production corrections (ADR 0038, Dr. Marco, the inventory fixes). An account without one can't close (`first_close_month_missing`).
- **Changing them (Q-D2):** the "sem extrato" setting and the first month change only while the account has no closed month (`close_settings_locked`).

## Close per account (`AccountPeriodClose`, decision 1)

| Rule | |
|---|---|
| Who | the company owner only; any member, an integration key, and the assistant get 403 |
| Conditions (Q-6) | "com extrato": both "falta" lists empty **and** Diferença R$ 0,00; "sem extrato": counted balance = system balance. Otherwise `period_not_reconciled` |
| Order (Q-7) | (account, M) closes only when M is the account's first month or (account, M−1) is closed; otherwise `period_close_order` |
| Recorded | who, when, system balance, the statement's (or counted) balance, the statement used; never deleted |
| Close again | a reopened (account, M) closes again with the same checks on current data, reusing the stored statement and its still-valid matches |
| Event, audit | `AccountPeriodClosed`; `finance.account_period.close` |

## The finance lock (decision 1, Q-31)

**The horizon (Q-31):** an account with a closed month is locked for **every date up to the end of its last closed month**, the months before its first month to close included: a new lançamento in 08/2026 would change the closed balance of 10/2026. To write there, the owner reopens the account.

On a locked (account, date), every write that would create, change, or remove a transaction of that account dated there, or move one into or out of it, answers 422 `period_closed` and writes nothing:

- a manual transaction: `register`, `update` (ADR 0022 S1), `remove`;
- a transfer: `register`, `update`, `remove`, when either side's account is locked for that side's date;
- a settlement: `register`, `update` (ADR 0022 S2), `remove` (estorno), including the estorno a purchase, sale, withdrawal, fixation or service-statement undo needs;
- an intercompany payment and its reversal (see Intercompany);
- the account's `opening_balance` or `opening_on`, while any month of the account is closed;
- a statement upload or replace, a match or an unmatch of a closed (account, M);
- a title's `category_id` change, or its `planting_id` change (Q-34), while one of its live settlements has a transaction on a locked (account, date): a settlement's transaction shows its title's category and plantio.

**Stays free (AC-17, Q-22 (fech.)):** reading; attaching a comprovante or document to a settlement or title (a nota fiscal document that would move a Funrural competence: see Funrural); a title's description; titles with no settlement on a locked date (create, amounts, due dates, installments); contracts and fixations; the cancellation of a sale or withdrawal without a settlement; anything on an open date.

## Required accounts and the month (`MonthClose`)

- **Required for M (Q-9, Q-23 (fech.)):** the accounts with `opening_on` up to M's last day that are live (or were removed after M's last day), or were removed earlier with a live transaction in M; of those, only the ones whose first month to close is M or earlier, or not chosen yet (an account with no first month blocks the month, and the screen asks to choose it). An account whose first month is after M is not required for M.
- **New account:** a `register` (or an `opening_on` update) with `opening_on` in a closed month of the company answers `period_closed`. **Built now, with the finance lock (user, 2026-12-19, S1-C1 ruling 2)**, not deferred to slice 2 as ADR 0045 R8.3 (e) planned.
- **The month closes** in the same commit as the last required account close; `MonthClosed`; audit `finance.month_period.close`.
- **"Fechar mês" (Q-9b):** after a month was reopened alone, the owner closes it again by hand; every required account must still be closed.

## Month lock (decisions 1 and 5; user 2026-12-14 and 2026-12-15)

| What | Where the rule lives | Slice |
|---|---|---|
| Fiscal documents of M | `crates/fiscal/docs/period-close.md` | 2 |
| Funrural competence of M | Funrural, below; `docs/withholdings.md` | 2 |
| Payroll of competência M: runs, imports, guides, allocations | `crates/payroll/docs/period-close.md` | 2 |
| #126 offsets and barter offsets dated in M, and their reversal | Offsets, below | 2 |
| Intercompany, the paying company's side | Intercompany, below | 2 |
| Stock movements dated in M | `crates/inventory/docs/period-close.md`, `crates/weighing/docs/stock.md`, `crates/farming/docs/applications.md` | 2b |

- **Before slice 2b (Q-21):** the month close ships without the stock lock; a closed month's screens show "Neste mês o estoque ainda não fica travado." (*proposed*) until slice 2b ships.
- `period_closed` on a month: "O mês {mm/aaaa} está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês." (*proposed*).

### Funrural (decision 3, Q-11, Q-30 (fech.))

While M is closed:

- a purchase `register`, or the `update` that prices one, whose competence is M: `period_closed`;
- a purchase `update` that changes its taxes when its competence is M: `period_closed`;
- the undo of a purchase whose competence is M: `period_closed`; reopen first;
- a competence move into or out of M, from a live trigger, the startup replay, or the owner's recompute (forced or not), is never applied: the purchase is held with `competence_pending_reason` `held_period_closed`, "Mês fechado" (*proposed*). After the reopen it is applied only when the owner runs the recompute; a reopen never recomputes by itself.

A late NF of a closed month: reopen, launch, close again.

### Offsets

- **#126 encontro de contas:** no account, so the company month governs, by its agreement date. Registering or reversing one dated in a closed month: `period_closed` (#126 decisions of 2026-12-10 Q-4 and 2026-12-14 group D; spec `docs/product/features/offset-settlement.md`).
- **Barter offset (Q-22 (fech.)):** no account; locked by the month of its `settled_on` (the sale's date): creating or reversing one in a closed month is `period_closed` (`docs/titles-and-settlements.md`).

### Intercompany (Q-12b)

An intercompany payment, or its reversal, is refused when the offering company's account is locked for its date **or** the paying company's month of that date is closed: `period_closed` (`scope = intercompany`), "O mês {MM/AAAA} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas." (`docs/intercompany-payments.md`). `{MM/AAAA}` is the closed month and `{nome}` the company whose month (or account horizon) is closed; the same text for every user, on both sides (user, 2026-12-19; ADR 0045 R8.4). **Accepted risk (user, 2026-12-19):** a member of the paying company learns whether the other company's month is open or closed, never amounts.

**Title category and plantio (user, 2026-12-19, S1-C1 ruling 3):** an intercompany settlement with no account on the paying side still locks its title's category and plantio (Q-34), checked by the title's company and date (the month lock of the title's company). This overrides ADR 0045 R8.3 (c), which ignored such settlements.

## Reopen (decision 2)

| Rule | |
|---|---|
| Who | the owner only |
| Reason (Q-18) | required, trimmed, 10 to 200 characters, no control characters |
| Account | marks the close reopened (who, when, reason; never deleted), reopens every later closed month of that account (Q-7), and, if M or a later month that required the account was a closed month, reopens it in the same commit |
| Month alone (Q-9b, Q-28 (fech.)) | "Reabrir mês" reopens only M's month lock (fiscal, Funrural, payroll, stock); its accounts and every later month stay closed. While M is open, its stock and Funrural may change, and with them the cumulative positions shown for later closed months (stock balance on a date, Funrural to date); later months' own records stay locked. The dialog says so: "Os meses seguintes continuam fechados, mas o saldo de estoque e o Funrural acumulado que eles mostram podem mudar enquanto este mês estiver reaberto." (farm: "Os meses seguintes continuam fechados, mas o saldo de estoque que eles mostram pode mudar enquanto este mês estiver reaberto."; approved by the Maestro under the user's delegation of 2026-12-19) |
| Told (Q-14) | every reopen (account or month) e-mails and WhatsApps all the company's owners, with who and the reason; texts in Reopen notice below |
| Events, audit | `AccountPeriodReopened`, `MonthReopened`; `finance.account_period.reopen`, `finance.month_period.reopen` |

### Reopen notice (AC-36)

Approved by the Maestro under the user's delegation of 2026-12-19. Sent by `notification` (one notice per reopen: `AccountPeriodReopened`, and `MonthReopened` only with `cause = month_reopen`, ADR 0045 D7.1), plain UTF-8 text, as the module's other templates. Placeholders: `{company_name}`; `{reopened_by_name}`; `{date}` and `{time}` of the reopen (Brasília, `dd/mm/aaaa`, `HH:mm`); `{reason}` as typed (validated: no line breaks or control characters); `{account_name}` and `{month}` (`mm/aaaa`) of the account reopen; `{month}` of the month reopen; `{also}`, the other months the account reopen reopened (the event's later account months and company months), each as "{conta} em {mm/aaaa}" or "o mês {mm/aaaa}", joined by ", " and a final " e "; `{app_name}`.

| Notice | Channel | Text |
|---|---|---|
| Account reopen | e-mail | Subject: `Conta {account_name} reaberta em {month} — {company_name}`. Body, one line each: `{reopened_by_name} reabriu a conta {account_name} em {month} na companhia {company_name}, em {date} às {time}.` · `Motivo: {reason}` · `Também foram reabertos: {also}.` (left out when `{also}` is empty) · `Até a conta ser fechada de novo, os lançamentos dela nesse mês podem ser alterados. Veja no {app_name}.` |
| Month reopen | e-mail | Subject: `Mês {month} reaberto — {company_name}`. Body, one line each: `{reopened_by_name} reabriu o mês {month} no financeiro da companhia {company_name}, em {date} às {time}.` · `Motivo: {reason}` · `Até o mês ser fechado de novo, notas fiscais, Funrural, folha, encontros de contas e pagamentos entre companhias desse mês podem ser alterados. As contas continuam fechadas. Veja no {app_name}.` (farm: without "Funrural, "; once the stock lock is active, `locks.stock`: "…pagamentos entre companhias e estoque desse mês…") |
| Both | WhatsApp (short; fits a Meta utility template) | `Fechamento reaberto na companhia {{1}}: {{2}} reabriu {{3}} no dia {{4}}. Motivo: {{5}}. Veja os detalhes no {app_name}.` `{{1}}` company; `{{2}}` who reopened; `{{3}}` `a conta {account_name} em {mm/aaaa}` or `o mês {mm/aaaa}`; `{{4}}` `{dd/mm/aaaa} às {HH:mm}`; `{{5}}` the reason without a final period. `{app_name}` is fixed text when the template is registered. No variable at the start or the end, none with a line break (Meta's template rules). Example: "Fechamento reaberto na companhia Cerealista Exemplo: Marco reabriu o mês 11/2026 no dia 19/12/2026 às 14:30. Motivo: Chegou uma nota de novembro depois do fechamento. Veja os detalhes no SCVC." |

Who reopened is named as in `notification`'s other notices (a name not found follows that module's rule).

## A SEFAZ cancellation of a note of a closed month (Q-10, Q-26 (fech.))

Always recorded, the owners are told, and M's month close is marked "Alterado após o fechamento" (*proposed*). The mark belongs to that close: after a reopen and a new close, the new close has no mark, and the old one keeps it in the history.

## Who does what

| Action | Who |
|---|---|
| Upload or replace a statement | owner or `bank_statement:create` ("Enviar extrato") |
| Match, unmatch, read a reconciliation and its lines | owner or `bank_statement:reconcile` ("Conciliar extrato"); reading also with `bank_statement:create` |
| Read the months' and accounts' state | owner or `account:read` |
| Close, reopen, "Fechar mês", "Reabrir mês", the "sem extrato" setting, the first month | owner only |

- **Granting (Q-32):** only an owner grants `bank_statement:create` and `bank_statement:reconcile` (`OWNER_GRANTED_PERMISSIONS`); integration keys never hold them.
- **The assistant (Q-16):** reads only the state of months and accounts; never uploads, reads statement lines, closes, or reopens. Its previews of a write into a closed period show the refusal.
- **Purges (Q-19):** the mandatory purges (the statements' retention job, the LGPD purge of a partner, the company purge) keep running inside closed periods, audited. Nothing else writes a row whose governing date is in a closed period (decision 6).
- **Export:** closes, reopens (with reasons) and statements; a company purge deletes them.
- **Audit:** upload, replace, match, unmatch, close, reopen, month close and reopen. Memos are personal fields.

## Errors

The main codes; the full list and bodies are in ADR 0045.

| Code | Status | Message (*proposed*) | When |
|---|---|---|---|
| `period_closed` | 422 | A conta {conta} está fechada em {mm/aaaa}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta. / the month text above / the intercompany text (Intercompany) | a write on a locked (account, date) or in a closed month. On an account, {mm/aaaa} is **the month of the entry being written** (user, 2026-12-19, S1-C1 ruling 1); ADR 0045 R8.3 (a) keeps one exception: a change of `opening_balance` or `opening_on` names the account's last closed month |
| `period_not_reconciled` | 422 | Ainda há {n} diferenças. / O saldo do sistema difere do extrato em {valor}. | close with differences |
| `period_close_order` | 422 | Feche {mm/aaaa} desta conta antes. / with no month (M before the first month): Esta conta só fecha a partir do primeiro mês escolhido nas configurações. ¹ | M−1 open, or M before the first month |
| `period_not_ended` | 422 | O mês {mm/aaaa} ainda não terminou. ¹ | upload, close or "Fechar mês" of the current or a future month |
| `forbidden` (integration key) | 403 | Chaves de integração não enviam nem conciliam extratos. ¹ | an integration key on the statement upload or the match routes, whatever its permissions |
| `invalid` (match shape) | 422 | Escolha ao menos uma linha e um lançamento. / Escolha no máximo 50 linhas ou 50 lançamentos de cada vez. / Concilie uma linha com vários lançamentos, ou várias linhas com um lançamento. ¹ | a match with an empty side / more than 50 on a side / n:m |
| `already_matched` | 409 | Esta linha ou este lançamento já está conciliado. ¹ | a match with a line or transaction already in a manual match |
| `match_totals_differ` | 422 | Os valores não batem: extrato {valor}, sistema {valor}. | a match with unequal signed totals |
| `reconciliation_too_large` | 422 | Este mês tem lançamentos demais para conciliar de uma vez. ¹ | the system side above its cap |
| `first_close_month_missing` | 422 | Escolha o primeiro mês de fechamento desta conta. | close of an account with no first month |
| `close_settings_locked` | 422 | Não dá para mudar com meses fechados. Reabra a conta antes. | a settings change while the account has a closed month |
| `statement_wrong_account` | 422 | O extrato é de outra conta (banco {banco}, agência {agência}, conta {número}). | identity mismatch |
| `statement_incomplete_period` | 422 | O extrato não cobre o mês inteiro de {mm/aaaa}: vai de {dd/mm/aaaa} a {dd/mm/aaaa}. | period not covered |
| `statement_invalid` | 422 | Não foi possível ler o extrato: {motivo} ¹ | unreadable, over 2 MB, over 5.000 lines |

¹ Approved by the Maestro under the user's delegation of 2026-12-19, with the screens' "O mês ainda não terminou. O extrato e o fechamento ficam para depois de {dd/mm/aaaa}." (the current month; {dd/mm/aaaa} its last day) and the toasts "Conciliado." and "Saldo informado.".

## Tables

In ADR 0045 (D4 and its revisions). A close or month close is never deleted, only marked reopened.
