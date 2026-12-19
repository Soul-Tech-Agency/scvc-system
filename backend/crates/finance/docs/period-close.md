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

### Reading the OFX (slice 1, S1-A)

- **In-house reader, no new libraries.** The parser (`enterprise::statement::ofx`) has its own SGML/XML tokenizer and its own decoders, in place of the `quick-xml`, `encoding_rs` and `proptest` named in ADR 0045 D5.2 and R2.9. Windows-1252 (also used for `ISO-8859-1`) is a 32-entry table over Latin-1, and UTF-8 is decoded strictly. In XML, a `<!DOCTYPE>`, any `<!…>` declaration and any entity other than the 5 predefined ones and numeric references are refused; comments and processing instructions are skipped. In SGML, an element is an aggregate only when its name is in the reader's list of known OFX aggregates (`OFX`, `STMTRS`, `STMTTRN`, `LEDGERBAL`…); any other element with no value is an empty leaf (`<MEMO>` with nothing after it). Text is NFC-normalized (`unicode-normalization`), and control, `Cf`, `Zl` and `Zp` characters are removed.
- **FITID.** A `FITID` above 255 characters is refused (`statement_invalid`, "identificador com mais de 255 caracteres na linha {n}"). It is never cut, so two different ids never collapse into one dedupe key.
- **Tests.** The R4.2 tests P1 to P17 run on the Sicredi sample (`crates/finance/tests/fixtures/ofx/`). P17 uses a deterministic in-crate mutator (a seeded xorshift generator: arbitrary bytes, byte flips, deletions, insertions of markup bytes, truncations, duplicated slices) seeded with the sample and its open-leaf and CRLF forms, in place of `proptest`. The `cargo fuzz` target is `crates/finance/fuzz` (`cargo +nightly fuzz run ofx fuzz/seeds/ofx`).
- **What the limits count.** The 2 MB limit applies to the file's bytes, and the 5.000 limit to the file's `<STMTTRN>` elements, before anything is dropped. `line_count_file` stores every `<STMTTRN>` of the file, including zero amounts, repeated ones and lines dated outside M; only the lines dated in M, without zeros and repeats, are stored (`lines_read`).
- **Line numbers.** "na linha {n}" is the line of the file where the value (or the transaction's first field) is written.

## Reconciliation (`StatementMatch`)

- **System side:** every live transaction of the account with `occurred_on` in M: `Manual`, `Settlement`, each side of a `Transfer`, the `Out` of an `Intercompany` payment on an offered account. #126 and barter offsets have no account and never appear.
- **Automatic match (Q-1):** same direction and amount, dated within 3 days of the line, and the **only** candidate; a transaction takes at most one automatic match. Two or more candidates: none matched, they are suggested.
- **Manual match (Q-2, Q-29 (fech.)):** by the owner or `bank_statement:reconcile`: one line to one transaction, one line to several transactions, or several lines to one transaction. Lines and transactions may have different signs (a bank estorno, for example): the **signed** totals (`In` +, `Out` −) must be equal, otherwise "Os valores não batem: extrato {valor}, sistema {valor}." (*proposed*). Records who and when. Groups are never matched automatically.
- **Unmatch:** "Desfazer conciliação" while (account, M) is open.
- **Changes:** a matched transaction corrected (amount, date, account), removed, or whose settlement is reversed, while (account, M) is open, loses its match; both sides return to the lists.
- **The lists:** "Conciliados", "No extrato, falta no sistema", "No sistema, falta no extrato", each with count and signed total; "Saldo do extrato em {dd/mm/aaaa}", "Saldo do sistema em {dd/mm/aaaa}" and "Diferença" for M's last day. The system balance is `opening_balance` plus the live transactions up to M's last day, as `balance_after` computes it (`docs/accounts-and-transactions.md`).
- **"Lançar" (slice 4, Q-2b):** opens the new manual transaction prefilled (date, direction, amount, memo as description); saving is the normal `register` (category required) and the line matches it.
- **"Marcar como conferida"** (designer Q-D3): not now (user, 2026-12-15).

### How it is built (slice 1, S1-B)

- **`enterprise::statement::reconcile`** is pure. Manual matches leave the pool first (by id; an item already taken is skipped). The rest is bucketed by signed amount and searched within ±3 days; the automatic match needs mutual uniqueness. An unmatched line with candidates lists up to 10 of them, closest date first (`suggestions_truncated` beyond); a transaction wanted by two lines is suggested to both. Over 10.000 system rows or 50.000 candidate pairs: `reconciliation_too_large`. `matched_total.count` counts the matched lines. Tests: the ADR's D13.4 properties on 400 seeded cases (xorshift, no `proptest`).
- **A manual match** may take a line or transaction that is only automatically matched (automatic matches are not stored); `already_matched` is for ids in a stored manual match. The repository re-reads the lines and transactions under the period key and `FOR SHARE`, and answers 409 `conflict` when any changed since the check.
- **Undo** of an automatic match stores the exclusion of that pair; audit `finance.statement_match.remove` with `kind` `automatic`. Undo of a manual match deletes it.
- **D6.2 invalidation (AC-9, R7.3):** `PgUnitOfWork::commit`, before writing changed transactions, locks those whose account, direction, amount or date changes, or that are removed, and deletes their matches (the whole match, so a group never stays with unequal totals) and their exclusions.
- **The account state** (ADR 0045 R7.4): `closed` (live close), else `reopened` (the newest close of M is reopened), else `reconciled` (with statement, both falta lists empty, Diferença zero), else `open`. Stored states win over the computed one; a reopened account ready to close again stays `reopened` and shows it through `can_close.ok`. `can_close` uses the close checks of D6.4 in order (closed, not ended, first month, order, statement, balance, differences).
- **`can_close.month`** for `period_close_order` (R7.4): the account's next month to close, the month after its last live close, or `first_close_month` when it has none; null when M is before `first_close_month`.
- **`SystemRow.counterpart_account_id`** (R7.1): on a `transfer` row, the account of the other side, also when that account was removed; null on every other origin (intercompany included).
- **Until S2-A1:** `close.month_closed` is always false and `reopen_preview.company_months` is always empty (there is no `month_closes` table yet).
- **The read gate:** at most 2 reconciliations built at once per company (5 s wait, then 503 `timeout`). It sits in `ReconciliationReader`, so it covers every path that builds one: the GET, the match, the undo, the upload's read after write and the typed balance. Permissions are checked before entering it, so a refused caller never holds a slot; idle companies leave its map.
- **After a write:** the upload and the typed balance answer the reconciliation only to a caller with `transaction:read` and `account:read` (R7.2). When the read after the write fails for any reason (too large, gate busy, an error), the write stays done and the answer carries `data: null`.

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
- **New account:** a `register` (or an `opening_on` update) with `opening_on` in a closed month of the company answers `period_closed`.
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

An intercompany payment, or its reversal, is refused when the offering company's account is locked for its date **or** the paying company's month of that date is closed: `period_closed`, "O período está fechado em uma das companhias." (`docs/intercompany-payments.md`).

## Reopen (decision 2)

| Rule | |
|---|---|
| Who | the owner only |
| Reason (Q-18) | required, trimmed, 10 to 200 characters, no control characters |
| Account | marks the close reopened (who, when, reason; never deleted), reopens every later closed month of that account (Q-7), and, if M or a later month that required the account was a closed month, reopens it in the same commit |
| Month alone (Q-9b, Q-28 (fech.)) | "Reabrir mês" reopens only M's month lock (fiscal, Funrural, payroll, stock); its accounts and every later month stay closed. While M is open, its stock and Funrural may change, and with them the cumulative positions shown for later closed months (stock balance on a date, Funrural to date); later months' own records stay locked. The dialog says so (text by the designer) |
| Told (Q-14) | every reopen (account or month) e-mails and WhatsApps all the company's owners, with who and the reason |
| Events, audit | `AccountPeriodReopened`, `MonthReopened`; `finance.account_period.reopen`, `finance.month_period.reopen` |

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
| `period_closed` | 422 | A conta {conta} está fechada em {mm/aaaa}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta. / the month text above | a write on a locked (account, date) or in a closed month |
| `period_not_reconciled` | 422 | Ainda há {n} diferenças. / O saldo do sistema difere do extrato em {valor}. | close with differences |
| `period_close_order` | 422 | Feche {mm/aaaa} desta conta antes. | M−1 open, or M before the first month |
| `first_close_month_missing` | 422 | Escolha o primeiro mês de fechamento desta conta. | close of an account with no first month |
| `close_settings_locked` | 422 | Não dá para mudar com meses fechados. Reabra a conta antes. | a settings change while the account has a closed month |
| `statement_wrong_account` | 422 | O extrato é de outra conta (banco {banco}, agência {agência}, conta {número}). | identity mismatch |
| `statement_incomplete_period` | 422 | O extrato não cobre o mês inteiro de {mm/aaaa}: vai de {dd/mm/aaaa} a {dd/mm/aaaa}. | period not covered |
| `statement_invalid` | 422 | Não foi possível ler o extrato: {motivo}. | unreadable, over 2 MB, over 5.000 lines |

## Tables

In ADR 0045 (D4 and its revisions). A close or month close is never deleted, only marked reopened.
