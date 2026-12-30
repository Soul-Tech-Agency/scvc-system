# Period close: bank reconciliation, account close, month close (#129)

Decided by the user on 2026-12-10 (flow and decisions 1 to 6), 2026-12-14 (Q-1 to Q-20) and 2026-12-15 (Q-21 to Q-35, Q-D2, Q-D3; every recommendation accepted). Built: slice 1, and of slice 2 the month close and reopen and part of the month lock (What the closed month locks today, below). Spec, stories and ACs: `docs/product/features/period-close.md`; design (locks, races, tables, routes, the full error list): `docs/adr/0045-period-close.md` (both at the repository root). Texts marked *proposed* are drafted by the designer and approved by the user (Q-20). Question codes that other specs also use carry the suffix "(fech.)" (user, 2026-12-15).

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
| Identity | the OFX's bank, branch and account number must match the account's `BankDetails`; otherwise refused, nothing stored. The digit comparison (check digit, leading zeros) is fixed in ADR 0045 (`same_account`) on the user's full-month OFX. **Sicredi without `BRANCHID` (user, 2026-12-21):** for bank 748 with no `BRANCHID`, the `ACCTID` is the branch without leading zeros followed by the account number with its check digit, left-padded with zeros (fictitious: branch 0123 and account 04567-8 come as `1230000000045678`); it matches only when the raw `ACCTID` is exactly 16 ASCII digits, starts with the account's branch digits without leading zeros, and the rest equals the account digits once leading zeros are dropped (an unpadded, shorter or longer `ACCTID` is refused). **Remaining ambiguity:** within 16 digits, a branch and the same branch followed by a zero can give the same string (fictitious: 0012 / 04567-8 and 0120 / 04567-8 both give `1200000000045678`); only the company-wide check guards it: this form counts only when no other account of the company matches the file too; other banks, and 748 with a `BRANCHID`, keep the rules above |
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

### Export and retention (slice 1, S1-E)

- **Export CSVs** (in `export_company_page`, after the documents' CSVs): `extratos.csv` (with the file's SHA-256, size and its path in the archive), `linhas_dos_extratos.csv` (FITID and memo), `conciliacoes.csv` (one row per side of a manual match: "Extrato" for a line, "Sistema" for a transaction), `fechamentos_das_contas.csv` and `fechamentos_dos_meses.csv` (reopened ones included, with who, when, the reason and the cause). Every text goes through the CSV formula guard. Labels: compared balance "Saldo do extrato", "Saldo informado", "Saldo contado"; account reopen cause "Reabertura da conta", "Reabertura de mês anterior da conta"; month close cause "Última conta fechada", "Fechar mês"; month reopen cause "Reabertura de conta", "Reabrir mês".
- **Original files:** `finance::export_statements_page(pool, company_id, page)`, a source of its own, one `financeiro/extratos/<statement_id>.ofx` per page; page 0 is refused. Page 1 snapshots the company's statement ids (by id) in the process, and every later page reads its id from that snapshot (`has_more` while the snapshot has a later id; the snapshot is dropped on the last page). A statement purged between pages leaves its own page empty and never shifts the later files; a statement uploaded after page 1 waits for the next export. A later page without a snapshot (another process, a restart) reads the ids again. Each page reads in one `REPEATABLE READ, READ ONLY` snapshot. `app` wires it into the export (S1-I); the export's pages of one company must run in one process, as `build_company_exports` does.
- **Retention:** `finance::purge_expired_statements(pool, actor, today)` (`usecases::bank_statement::retention`), `System` only, `today` in Brasília. Each batch is one transaction (`lock_timeout` 5 s): it locks up to 100 statements with `retain_until < today` (oldest first, `FOR UPDATE SKIP LOCKED`), then counts their lines and deletes them under that lock, with their lines, matches and exclusions (cascade) and their file, and writes one `finance.bank_statement.purge` per statement as the `System` of its company, with `account_id`, `month`, `sha256`, `line_count` and `retain_until` only (no memo, no FITID). Batches repeat while full, within 60 s; the report says `more_left` when the budget ran out or a batch hit a lock timeout, a deadlock or a statement timeout (`contention`), which ends the run early without an error. Any other error ends the run with that error, after logging how many statements the earlier batches purged (those stay purged). No period key, no bypass; the closes keep their figures and `statement_id`. `app`'s daily job is S1-I's.

## Reconciliation (`StatementMatch`)

- **System side:** every live transaction of the account with `occurred_on` in M: `Manual`, `Settlement`, each side of a `Transfer`, the `Out` of an `Intercompany` payment on an offered account. #126 and barter offsets have no account and never appear.
- **Automatic match (Q-1):** same direction and amount, dated within 3 days of the line, and the **only** candidate; a transaction takes at most one automatic match. Two or more candidates: none matched, they are suggested.
- **Manual match (Q-2, Q-29 (fech.)):** by the owner or `bank_statement:reconcile`: one line to one transaction, one line to several transactions, or several lines to one transaction. Lines and transactions may have different signs (a bank estorno, for example): the **signed** totals (`In` +, `Out` −) must be equal, otherwise "Os valores não batem: extrato {valor}, sistema {valor}." (*proposed*). Records who and when. Groups are never matched automatically.
- **Unmatch:** "Desfazer conciliação" while (account, M) is open.
- **Changes:** a matched transaction removed, or whose settlement is reversed, while (account, M) is open, loses its match; both sides return to the lists.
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
- **From S2-A1:** `close.month_closed` is true when the month's live close has cause `last_account` and the same `closed_at` as the account close (one transaction); `reopen_preview.company_months` lists the live month closes among `account_months`.
- **The read gate:** at most 2 reconciliations built at once per company (5 s wait, then 503 `timeout`). It sits in `ReconciliationReader`, so it covers every path that builds one: the GET, the match, the undo, the upload's read after write and the typed balance. Permissions are checked before entering it, so a refused caller never holds a slot; idle companies leave its map.
- **After a write:** the upload and the typed balance answer the reconciliation only to a caller with `transaction:read` and `account:read` (R7.2). When the read after the write fails for any reason (too large, gate busy, an error), the write stays done and the answer carries `data: null`.

## Accounts without a statement and the first month (Q-3, Q-8, Q-D2, decision 4)

- **"Sem extrato"** is a per-account setting set by the owner only. Without a setting: `Cash` and `Card` are "sem extrato", `Bank` is "com extrato". The owner marks virtual accounts (e.g. "Sicredi - Magno Filho"). A card bill is never a statement. A card with bills closes by its printed total (`compared_source: bill`, `docs/card-bills.md`).
- **Closing one:** the owner types the counted balance for M's last day; it must equal the system balance ("O saldo contado ({valor}) difere do saldo do sistema ({valor}). Acerte os lançamentos antes de fechar.", *proposed*).
- **First month to close:** chosen by the owner per account, in the account's settings, after the production corrections (ADR 0038, Dr. Magno, the inventory fixes). An account without one can't close (`first_close_month_missing`).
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

### How close, reopen and the settings are built (slice 1, S1-C2)

- **Close** (`usecases::period_close::close`). Owner only (`require_user`, no assistant, `require_owner`). The usecase reads the reconciliation (`ReconciliationReader::load`, inside the read gate) and runs `CloseFacts::check`, the same checks as `can_close`, then the counted balance for "sem extrato". It hands the repository a `CloseSnapshot` of what it checked: the mode and first month, whether M−1 has a live close, the statement (id, version, sha256), the live transactions of M (id, date, signed amount), the manual match ids, the exclusions and the system balance of M's last day. `PgPeriodCloseRepository::close_period` takes the exclusive key of (company, M), then the account row `FOR NO KEY UPDATE`, answers `period_already_closed` when (account, M) has a live close, re-reads the snapshot and answers **409 `conflict`** when anything differs (R2.8 item 8 applied to the close), and only then inserts the close, its audit and `AccountPeriodClosed`. A write that changed the data between the check and the lock either held the key of M or the account row (`FOR SHARE`), so the close waits for it and its re-read sees it. `month_closed` is always false: the automatic month close is S2-A1's.
- **Reopen** (`usecases::period_close::reopen`). Owner only; the reason is a `ReopenReason` (trimmed, 10 to 200 characters, no control, `Cf`, `Zl` or `Zp` character). The usecase reads the account's live closes from M on and the live month closes among their months (R5.1); M without a live close is 409 `period_not_closed`. `reopen_period` takes the exclusive keys of exactly those months (bounded by the closes that exist, never one key per calendar month), then the account row `FOR NO KEY UPDATE`, re-reads the set (M gone: `period_not_closed`; any other difference: 409 `conflict`), sets the reopen fields (`account` on M, `earlier_account` on the later ones, `account_reopen` on the month closes) and writes `finance.account_period.reopen`, one `finance.month_period.reopen` per month close (reason as a personal field) and `AccountPeriodReopened` (with `account_name`). `MonthReopened` waits for S2-K.
- **Settings** (`usecases::period_close::settings`, `PATCH /accounts/{id}/close-settings`). Owner only. `with_statement` on a cash or card account: `invalid`, "Só contas bancárias recebem extrato.". Under the account row `FOR NO KEY UPDATE`: a live close answers `close_settings_locked`; leaving the statement while the account has a statement answers `close_settings_locked`, "Esta conta tem extrato enviado em {mm/aaaa}." (its latest month); `version` (0 without a row) must match, otherwise 409 `conflict`. Audit `finance.account_close_settings.update`.
- **Lock timeout (Security L1).** Close, reopen and settings run `SET LOCAL lock_timeout = '10s'` at the start of their transaction, so the account row lock waits at most 10 s (the period keys keep their 5 s and restore the 10 s); a timeout or a deadlock answers 409 `conflict`, nothing written.
- **The upload re-reads the mode (CR M1).** Upload and replace read `StatementMode::of(kind, setting)` again after the account row `FOR SHARE`; a switch to "sem extrato" committed meanwhile answers `statement_not_expected` and stores nothing.
- **Removed accounts (user, 2026-12-21: "Somem e não contam"; replaces S2-A1 Q4).** A removed account appears in no period-close read (the months list, the month page with its accounts and counts, the reconciliation account choices) and is never required for a month: neither the automatic month close, "Fechar mês" nor `month_accounts_open` counts it, whatever movement it had. Its close and reopen answer 404 like any account that is not live; an account close racing a concurrent removal answers 409 `conflict` (the live-only account row lock finds no row) and a retry answers 404. Its data stays stored and goes in the export (statements, lines, matches, closes); nothing is deleted. A restored account exists again in every month since its opening; a month already closed stays closed. **Restored accounts (user, 2026-12-25):** an account that is removed, or was removed and restored, takes no write that touches a transaction in a closed month of its company (see "Removed and restored accounts" under the lock); who needs one reopens the month. An account never removed keeps the rules below. A live account's line that names a removed counterpart ("uma conta removida" in a reconciliation) is unchanged. The month reads read only live accounts (`month_close_repository::month_accounts`, `deleted_at IS NULL`), so `MonthAccount.removed` and the month page's `account.removed` are always false.
- **Account reads (AccountReadAdditions).** `GET /accounts`, `GET /accounts/{id}`, `PATCH /accounts/{id}` and the settings route carry `statement_mode` (the setting, else the kind's default), `first_close_month`, `last_closed_month` (the latest live close) and `close_settings_version` (0 without a settings row), all read in the company of the account.
- **Routes** sit in `statements_router` (mounted by S1-I).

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

**Removed and restored accounts (user, 2026-12-25).** On a removed account, or one with `restored_at` set, every write of the list above that touches a transaction (a title's category or planting included) is also refused when its month, stored or new, is a closed month of the account's company, even without an account close: 422 `period_closed` with `scope = month` and the month text (a title: "Reabra o mês…"; an intercompany payment or reversal: the text below, with the account's company). A transfer is refused when either side is such an account. `restored_at` is set by every restore and never cleared: a second restore moves it, and an account removed again stays under the rule. An account close, when there is one, answers first. An account never removed is untouched, except an intercompany payment, which the month of either company refuses (Intercompany, below). In any month, an entry of a removed account is undone only after the account is restored (`docs/accounts-and-transactions.md`, Undoing on a removed account); a closed month answers first. Restoring stays free: it writes no transaction. So do a statement's upload, replace, typed balance, match, unmatch and exclusion: they write only the statement's own tables and move no money, and only an account close refuses them. Built in `period_lock::first_closed` (`AccountRepository::ever_removed_among`) and in `PgUnitOfWork::lock_periods`, under the month keys; no trigger checks it. Tests: `infra/http/removed_account_tests.rs`, `a_removed_or_restored_account_pays_and_reverses_nothing_in_a_closed_month_of_its_company`, `the_unit_of_work_refuses_a_closed_month_only_on_a_restored_account`, `a_closed_month_refuses_only_the_restored_account`, `the_unit_of_work_undoes_nothing_on_a_removed_account`, `an_entry_of_a_removed_account_is_not_undone_and_a_closed_month_answers_first`.

**Stays free (AC-17, Q-22 (fech.)):** reading; attaching a comprovante or document to a settlement or title (a nota fiscal document that would move a Funrural competence: see Funrural); a title's description; titles with no settlement on a locked date (create, amounts, due dates, installments); contracts and fixations; the cancellation of a sale or withdrawal without a settlement; anything on an open date.

### How the lock is built (slice 1, S1-C1)

- **Layers (ADR 0045 D3, R2.1).** (1) `usecases::period_lock::commit` reads the touched (account, date) pairs of a write (every transaction row, new and stored position, plus `Changes.periods`) against `AccountRepository::closed_through` and answers 422 `period_closed` before committing. (2) `PgUnitOfWork::commit` first adds the stored month of every changed transaction, takes `share_periods` on every touched month (step −1, before the inbox and every other lock), then probes the horizon under the keys and refuses with the conflict `finance.period_closed:account:<id>:<yyyy-mm>`, which the usecase maps to the same 422. (3) The triggers `transactions_period_guard` and `accounts_period_guard` (SQLSTATE `SC001`, detail `account:<id>:<yyyy-mm>`) take the key, then the account row `FOR SHARE`, then probe; the unit of work maps `SC001` to the same conflict.
- **`PeriodTouch { company_id, month, account_id }`** (`enterprise::value_objects::period_touch`): with an account, the horizon probe `month >= date_trunc('month', date)` over live account closes; without one, a closed month of the company: a live `finance.month_closes` row (ADR 0045 R9.3), probed for that exact month. **`month_closes` has no writer until S2-A1**, so the two month locks below (a new account or an opening change in a closed month, R9.4; a title's category or planting under an intercompany settlement, R9.5) **refuse nothing until the first company month is closed in S2-A1**; their tests insert `month_closes` rows directly.
- **The month in the message** is the month of the date written: a write dated 08/2026 under a horizon ending 10/2026 reads "A conta {conta} está fechada em 08/2026." An `opening_balance` or `opening_on` change of an account with account closes answers "Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura." with its last closed month. When the account's name is unknown the sentence is neutral: "A conta está fechada em {mm/aaaa}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."
- **Intercompany** (R8.4): "O mês {mm/aaaa} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas." (`scope = intercompany`, the month written, no `account_id`). `{nome}` comes only from the companies the flow already resolved (the offer's company in register, the payment's snapshot in the reversal), never from the refused account; the check runs after every other check of the flow, and the unit of work's refusal builds the same text with only its month. Every month refusal of the flow names the account's company (`Counterparties::refusal`), and a refusal by a company's month names that company (`Counterparties::check_months`, the paying one first; user, 2026-12-29), also when the month closed between the check and the commit.
- **One mapping** (R9.7): every refused period, from a pre-check, the unit of work's probe or a trigger's `SC001` (detail `account:<id>:<yyyy-mm>` or `month:<yyyy-mm>`), leaves `PgUnitOfWork::commit` as `RepositoryError::PeriodClosed`, which the kernel converts into `UseCaseError::PeriodClosed` (422 `period_closed` with `scope`, `month`, `account_id`). A writer outside `period_lock::commit` answers the same.
- **The trigger's UPDATE columns** (R2.7): `account_id`, `direction`, `amount`, `occurred_on`, `deleted_at`, `category_id`, `planting_id`, `origin`, `origin_id`, `company_id`; `description` stays free. `TRUNCATE` is refused (`SC002`). The only bypass is a `DELETE` under the company purge's `finance.purging_company` (`authorize_purge`, same transaction); close and reopen never set it.
- **`finance.period_key(company_id, month)`** gives the kernel's `period_key` text.
- **The company key (R9.4, bounded).** A write that depends on every later month of its company (a new account, an `opening_balance` or `opening_on` change) holds one shared key, `period:<company_id>:company` (`unit_of_work::company_key`, SQL `finance.period_company_key`), after its month keys, instead of one key per month from `opening_on` to today: an `opening_on` far in the past (0001-01-01) took about 24 000 locks and failed with "out of shared memory". It then probes `month_closes WHERE month >= month(opening_on)`. The write holds at most three advisory keys (old and new opening month, the company key), whatever the date. **S2-A1 must** (ADR 0045 R10.2), in every writer that inserts a live `month_closes` row (the automatic close inside an account close, "Fechar mês"), take the company key **exclusive**:
  - before it reads the required accounts or decides that the month closes;
  - in the same sorted hold as its month key (`period:<company_id>:<yyyy-mm>`, then `period:<company_id>:company`), at the start of the transaction, before any row lock;
  - never after the account row's `FOR NO KEY UPDATE`: the automatic close runs inside an account close, so the company key is already held when that row lock is taken.

  A writer that inserts no `month_closes` row takes no company key: the account close of S1-C2, the account reopen and the month reopen (they only mark rows reopened, which widens what is open).

### Writer catalog (AC-15, AC-28)

Every writer of `finance.transactions` and `finance.accounts`, with its rule. Tests are in `application/usecases/period_lock_tests.rs` (fakes), `application/usecases/intercompany/tests.rs`, `infra/database/period_lock_tests.rs` (Postgres) and the statement tests named.

| Writer | Rule | Refusal test |
|---|---|---|
| Manual transaction `register` | locked on its date | `a_manual_transaction_on_a_closed_month_is_refused_with_the_account_text`, `a_manual_transaction_before_the_first_closed_month_is_refused_too` |
| Manual transaction `update` | locked on its date and account | `changing_the_category_of_a_manual_transaction_in_a_closed_month_is_refused` |
| Manual transaction `remove` | locked | `removing_a_manual_transaction_in_a_closed_month_is_refused` |
| Transfer `register` | locked when either side's account is locked for the date | `a_transfer_into_a_closed_account_is_refused` |
| Transfer `update` (both sides) | locked, either side | `correcting_a_transfer_with_a_closed_side_is_refused` |
| Transfer `remove` (both sides) | locked, either side | `removing_a_transfer_with_a_closed_side_is_refused` |
| Settlement `register` | locked on `settled_on` | `a_settlement_on_a_closed_month_is_refused_and_leaves_the_title_open` |
| Balance between two companies paid on both sides | locked on `settled_on`, by each account and by the month of both companies | `a_closed_month_in_either_company_or_a_wrong_account_leaves_both_as_they_were` |
| Settlement `update` | never writes (`settlement_edit_ended`) | `settlement/update.rs` |
| Settlement `remove` (estorno) | locked | `the_estorno_of_a_settlement_in_a_closed_month_is_refused` |
| Input purchase `register` paid at registration (`settle_paid`) | locked | `an_input_purchase_paid_from_a_closed_month_is_refused` |
| Employee payment `register` paid at registration (`settle_paid`) | locked | `an_employee_payment_paid_from_a_closed_month_is_refused` |
| Intercompany payment and its reversal | locked on the offered account and by the month of both companies | `a_month_closed_in_either_company_refuses_the_payment_and_its_reversal`, `a_month_closed_meanwhile_in_either_company_refuses_an_ordinary_account`, `a_payment_on_a_locked_date_of_the_offered_account_names_the_account_company`, `a_reversal_on_a_locked_date_is_refused_and_keeps_the_payment`, `every_earlier_refusal_answers_before_the_closed_period`, `a_close_committed_after_the_pre_check_reads_the_same_text_from_the_flow` |
| Refund of a payment with another company's credit card, and its undo | locked on the card's bill, and on the month of the refund in the paying company | `a_refund_reads_b_s_month_first_and_hides_why_a_s_card_refuses` |
| Paid by someone else (`docs/paid-by-other.md`): `register` and `undo`; a title's new category or planting with a live one | locked (month): usecase pre-check and unit of work, by `paid_on` | `a_closed_month_refuses_both_and_their_undoing`, `a_closed_month_refuses_what_another_person_paid` |
| Title `update` of `category_id` or `planting_id` (Q-34) | locked while a live settlement with an account is on a locked date | `the_category_of_a_title_paid_in_a_closed_month_does_not_change`, `the_planting_of_a_title_paid_in_a_closed_month_does_not_change`, `a_settlement_with_an_account_under_a_closed_horizon_answers_the_account_text` |
| Title `update` of `category_id` or `planting_id`, intercompany settlement with no account (R9.2, R9.5) | locked (month): usecase pre-check and unit of work, no trigger; the title's company and the settlement's month, oldest month named. **Refuses nothing until S2-A1 closes a month** | `the_category_under_an_intercompany_payment_in_a_closed_month_does_not_change`, `an_owner_reads_reabra_for_the_planting_under_an_intercompany_payment`, `the_settlement_s_month_decides_not_the_due_date`, `the_description_under_an_intercompany_payment_in_a_closed_month_stays_free`, `another_company_s_month_close_leaves_the_category_free`, `a_title_month_touch_waits_for_the_month_close_and_then_refuses` |
| Undos and cancellations that remove titles: purchase reject and tax update, sale cancel and update, withdrawal cancel and update, fixation remove, service statement reverse, freight remove, brokerage, employee payment cancel, the scheduled salary's cancel (subscriber) | impossible in a closed month: they write no transaction and refuse a title with a live settlement (`title_has_settlements`); the estorno they need is settlement `remove`, locked | `only_the_catalog_s_writers_create_or_change_a_transaction`, `the_estorno_of_a_settlement_in_a_closed_month_is_refused` |
| Every other usecase and subscriber (`MovementRegistered`, `PurchaseRejected`, the scheduled salary events, `FiscalNoteChanged`, the harvest surplus, the withholding competence, barter and not-charged offsets) | impossible: no transaction write (offsets have no account) | `only_the_catalog_s_writers_create_or_change_a_transaction`, `every_catalog_writer_commits_through_the_period_lock` |
| `PgUnitOfWork::commit` (all of the above) and the D6.2 invalidation inside it | locked: keys first, probe under the keys, trigger behind | `the_unit_of_work_refuses_a_new_transaction_in_a_closed_month`, `the_unit_of_work_refuses_a_date_before_the_first_closed_month`, `the_unit_of_work_refuses_moving_a_transaction_out_of_a_closed_month`, `a_trigger_refusal_reaches_the_unit_of_work_as_a_closed_period` |
| Card purchase and its estorno (`docs/card-bills.md`) | locked on its date, and on the month of every bill it falls in when closed by the bill | `ac_32_the_card_closes_by_the_printed_total` |
| Card charge and refund, and their reversal | locked on their date, and on the month of the bill they fall in when closed by the bill | `a_wrong_charge_writes_nothing` |
| Move of a card entry; the rest of a bill and its undoing | locked on the months of the bills it leaves and enters, when closed by the bill; the source bill of a rest may be closed | `a_move_leaves_no_paid_bill_and_enters_no_checked_one` |
| Card bill payment and its undoing | locked on the paying account only; the card's side takes the key and skips the probe. An undoing that changes a closed bill's credit is refused (`card_credit_in_closed_bill`) | `ac_30_only_the_paying_accounts_month_refuses_a_payment`, `undoing_a_payment_behind_the_credit_of_a_checked_bill_is_refused` |
| Any raw SQL (a forgotten writer) | trigger `SC001` | `the_trigger_refuses_a_raw_insert_in_a_closed_month`, `the_trigger_refuses_raw_updates_and_deletes_of_a_closed_month`, `the_trigger_refuses_truncate` |
| Company purge | purge bypass (`authorize_purge`, `finance.purging_company` with the transaction id) | `the_company_purge_deletes_a_company_with_closes`, `the_purge_setting_of_another_company_or_transaction_opens_nothing`, `every_delete_of_the_closes_runs_in_the_authorized_purge`, `only_the_company_purge_sets_a_finance_setting_and_nothing_disables_a_trigger` |
| A partner's LGPD purge, the statements' retention job (S1-E) | impossible: they never write `transactions` or `accounts` | `only_the_catalog_s_writers_create_or_change_a_transaction` |
| Migrations | impossible: those before `20261219100100` ran before any close could exist; no later migration writes these tables | `no_migration_after_the_closes_writes_transactions_or_accounts` |
| Account `update` of `opening_balance` or `opening_on` | locked while the account has a live close (account text first); without account closes, locked (month) while a live month close of the company is at or after the old or new opening month (R9.4: pre-check, unit of work under the company key, trigger) | `the_opening_balance_of_an_account_with_a_closed_month_is_refused`, `the_opening_date_of_an_account_with_a_closed_month_is_refused`, `an_account_with_account_closes_answers_the_account_text_first`, `moving_the_opening_date_into_a_closed_month_is_refused_with_the_month_text`, `moving_the_opening_date_out_of_a_closed_month_is_refused`, `the_unit_of_work_refuses_an_opening_change_of_a_closed_account`, `the_account_trigger_refuses_a_raw_opening_change_and_lets_the_name_change` |
| Account `update` of name, kind or bank details; account `remove` | `update` is free; `remove` of an account with a live close, and of a credit card whose account has one, is only for an owner who confirms (`confirm_closed_months`), else 422 `account_has_closed_months` (user, 2026-12-29; the assistant and integration keys never confirm; a removed account's close and reopen answer 404, and it never counts for a month) | `renaming_an_account_with_a_closed_month_stays_free` |
| Account `register` (R9.1, R9.4) | locked (month) while a live month close of the company is at or after `month(opening_on)`: "O mês {mm/aaaa} está fechado no financeiro. Escolha uma data de um mês aberto.", the latest such month. Pre-check, unit of work, trigger `accounts_period_guard` (`BEFORE INSERT OR UPDATE`). **Refuses nothing until S2-A1 closes a month** | `a_new_account_in_a_closed_month_names_the_latest_closed_month`, `a_new_account_in_an_open_month_before_a_closed_month_is_refused`, `a_new_account_after_the_last_closed_month_passes`, `a_new_account_in_or_before_a_closed_month_is_refused`, `a_new_account_after_the_closes_a_reopened_close_and_another_company_s_pass`, `the_account_trigger_refuses_a_raw_insert_in_a_closed_month`, `a_new_account_waits_for_a_month_close_and_then_refuses`, `a_month_close_waits_for_a_new_account_and_then_sees_it` |
| Account `purge` | impossible: an account with a close can't be deleted (`account_period_closes_account_fkey`) | `an_account_with_a_close_is_never_purged` |
| Account close (S1-C2, S2-A1) | writes no transaction or account: exclusive keys of (company, M) and `period:<company_id>:company` in one sorted hold (R10.2), then the account row `FOR NO KEY UPDATE`, then the re-read; inserts a close row and, when it is the last required account, the month close (same `closed_at`) | `a_close_waits_for_a_writer_holding_the_key_and_then_answers_conflict`, `a_close_waits_for_an_earlier_month_writer_holding_the_account_and_then_answers_conflict`, `a_close_waits_for_a_settings_change_holding_the_account_and_then_answers_conflict`, `a_held_account_row_answers_conflict_within_the_lock_timeout`, `a_new_account_waits_for_the_closer_holding_the_company_key_and_then_is_refused`, `an_opening_change_holding_the_company_key_lets_the_account_close_finish_without_conflict` |
| Account reopen (S1-C2) | writes no transaction or account: exclusive keys of the account's live closes from M on, then the account row `FOR NO KEY UPDATE`, then the re-read; marks closes and month closes reopened. No company key (R10.2) | `a_reopen_waits_for_a_close_holding_the_account_and_then_answers_conflict`, `a_close_waits_for_a_reopen_holding_the_account_and_then_answers_conflict` |
| Close settings (S1-C2) | writes no transaction or account: the account row `FOR NO KEY UPDATE`, then the live closes and statements (R2.8 item 9) | `the_settings_are_versioned_and_locked_by_a_live_close`, `leaving_the_statement_is_refused_while_a_statement_exists`, `an_upload_waits_for_a_switch_to_without_statement_and_then_is_refused` |
| Statement upload, replace, typed balance, match, undo, exclusion (R2.6) | locked (S1-A, S1-B) | `refuses_an_upload_into_a_closed_period`, `refuses_a_replace_under_a_later_closed_month`, `refuses_a_closed_period` (typed balance), `refuses_a_match_in_a_closed_period`, `refuses_an_undo_in_a_closed_period_or_by_another_company`, `refuses_every_statement_write_under_a_closed_horizon_writing_nothing` |

The S1-C2 race tests run the repository method on one side and play the other side (writer, closer, reopener, settings change) with raw SQL in an open transaction, so the interleaving is exact. Removed accounts: their close and reopen answer 404 (see S1-C2 notes); whether removing an account with live closes stays free is Pending in `CLAUDE.md`.

Race tests (D13.2, R3.2): `a_close_waits_for_a_writer_holding_the_key_and_then_sees_its_row` (i), `a_writer_waits_for_a_close_holding_the_key_and_then_refuses` (ii), `a_late_key_against_a_closer_waiting_for_the_account_ends_one_of_them` (iii: the failed side wrote nothing, the other committed). A writer outside `period_lock::commit` (R9.7): `a_writer_outside_the_period_lock_still_answers_period_closed`, `a_writer_bypassing_the_lock_answers_422_from_the_transactions_trigger`, `the_account_trigger_refuses_a_raw_insert_in_a_closed_month`. `month_closes`: `a_month_close_is_append_only`, `the_month_close_migrations_revert_and_apply_again`.

## Required accounts and the month (`MonthClose`)

### The month reads (slice 2, S2-A1, commit A)

- **`RequiredAccounts`** is `enterprise::statement::month_close::AccountTimeline::required_for` (R2.13), behind `ACCOUNT_REQUIRED_FROM_FIRST_MONTH = true` (Q-23 (a)); `required_with(month, false)` is the (b) answer, tested only. An account "exists in" M when `opening_on <= last_day(M)`; only live accounts are read, so a removed account never exists in a month (the timeline's removal fields stay for the predicate's own tests).
- **`GET /period-closes/months?year=yyyy`** (`usecases::period_close::months::ListMonthsUseCase`): owner or `account:read` (members, integration keys, the assistant). Year 2000 to 2100, else `invalid` on `year`. Rows from the current month (Brasília) back to the oldest of: the oldest month any live account may close (the earliest `first_close_month` among them, else the earliest opening month) and the oldest month with a live month close, so a closed month stays listed after its account is removed ("Fechar mês" keeps the live-account bound); only months of the year asked, newest first, no paging. `required_accounts` counts the accounts required for M; `closed_accounts` the required ones with a live close of M. `state`: `closed` with a live month close, `reopened` when every month close of M is reopened, else `open`. `changed_after_close` is false until the marks exist (S2-A3).
- **`GET /period-closes/months/{yyyy-MM}`** (`GetMonthUseCase`, built by `MonthReader::detail`): same callers; a month outside the years 2000 to 2100 answers `invalid` on `month`, a future month answers 404, the current month is read. `accounts[]` lists the accounts that exist in M, sorted by name, with `required`. The reconciliation facts come from `ReconciliationReader::month_accounts`, which takes one slot of the read gate for the whole page and never builds the full reconciliation: a `without_statement` account's pre-check is built from its `balance_after` and the stored closes (read once for the page, with the month closes, from M−1), and a `with_statement` account runs `reconcile`'s count-only mode (`count_differences`, no suggestion lists). `MonthCloseRepository::record` reads in one `REPEATABLE READ, READ ONLY` transaction. Above 20 `with_statement` accounts (`MONTH_RECONCILIATIONS`), those accounts give their stored state (`closed`, `reopened`, else `open`), `balances` (stored compared balance and `balance_after`), and null `can_close` and `difference_cents`; `without_statement` accounts keep their pre-check. A `reconciliation_too_large` account reads the same way. `history[]` holds the account closes and reopens of M of live accounts only and the month closes and reopens of M, newest first (same instant: month reopen, month close, account reopen, account close). A removed account leaves no month history, while its closed months stay listed: the months list reaches back to the oldest live month close, and the month closes stay in `history[]`; `reason` is null for the assistant and integration keys. `marks` is empty and `changed_after_close` false until S2-A3 creates `month_close_marks`. `locks.stock` is `STOCK_LOCK_ACTIVE = false` (Q-21 (a)).
- **`finance::find_closed_months(pool, company_id, months)`** (D2): the months among those asked with a live `month_closes` row, one query; `app`'s `FinanceClosedPeriods` adapter (S2-I) maps its `RepositoryError`.

- **Required for M (Q-9, Q-23 (fech.)):** the live accounts with `opening_on` up to M's last day (a removed account is never required, user 2026-12-21); of those, only the ones whose first month to close is M or earlier, or not chosen yet (an account with no first month blocks the month, and the screen asks to choose it). An account whose first month is after M is not required for M.
- **New account:** a `register` (or an `opening_on` update) with `opening_on` in a closed month of the company answers `period_closed`. **Built now, with the finance lock (user, 2026-12-19, S1-C1 ruling 2)**, not deferred to slice 2 as ADR 0045 R8.3 (e) planned.
- **The month closes** in the same commit as the last required account close; `MonthClosed` (decided, not published yet); audit `finance.month_period.close`.

### How the month writes are built (slice 2, S2-A1, commit B)

- **Keys (R10.2).** The account close and "Fechar mês" take, at the start of their transaction and before any row lock, the exclusive month key `period:<company_id>:<yyyy-mm>` and the exclusive company key `period:<company_id>:company` in one sorted hold (`month_close_repository::hold_month_close_keys`, 5 s, timeout restored to the transaction's 10 s). They then read the company's accounts `FOR SHARE` (so a concurrent first-month change waits) and the live account closes of M, and apply `open_required` (the same `required_for` predicate as the reads). The month reopen takes only the exclusive month key; the account reopen keeps S1-C2's keys (no company key).
- **Automatic close.** `PgPeriodCloseRepository::close_period` inserts the account close, then, when M has no live month close and no required account is open, inserts the month close (`last_account`, `closed_by` the closer, the same `closed_at` value bound once) and enqueues the usecase's `MonthCloseIntent` audit `finance.month_period.close`. The close answers `month_closed: true` (`CloseWrite::ClosedWithMonth`).
- **"Fechar mês"** (`usecases::period_close::month::CloseMonthUseCase`, `POST /period-closes/months/{yyyy-MM}/close`): owner only; the current or a future month answers `period_not_ended`; a live month close answers 409 `period_already_closed` ("O mês {mm/aaaa} já estava fechado."); open required accounts answer 422 `month_accounts_open`, "Ainda há contas abertas neste mês: {nomes}." (names sorted); the answer carries `open_accounts` (`{ id, name }`, in the same order as the message), never a removed account. A month with no required account closes (Maestro, 2026-12-21, D6.5 literal). Cause `manual`; answers the month detail.
- **"Reabrir mês"** (`ReopenMonthUseCase`, `POST /period-closes/months/{yyyy-MM}/reopen {reason}`): owner only; `ReopenReason`; the live month close is read first and re-read under the month key and `FOR UPDATE` (gone: 409 `period_not_closed`, "Esse mês já tinha sido reaberto."; another id: 409 `conflict`); sets `reopen_cause = month_reopen`; audit `finance.month_period.reopen` with the reason as a personal field. Its accounts and later months stay closed. Answers the month detail.
- **Months refused (review lows).** Every month route parses its month through `months::checked_month`: a year outside 2000 to 2100 answers 422 `invalid` on `month`. "Fechar mês" also refuses a month before `oldest_closable_month`, and a company without any account (no oldest month), with 422 `invalid` on `month`; inside the range a month with no required account still closes. The account close takes the same bound before any read, and the settings PATCH bounds `first_close_month` (422 `invalid` on `first_close_month`); the account reopen stays unbounded (the recovery path).
- **After the write.** "Fechar mês" and "Reabrir mês" answer the month detail in `data`; when the read after the committed write fails (busy gate, an error), they answer 200 with `data: null` and the write stands.
- **Settings and the company key (R10).** `PATCH /accounts/{id}/close-settings` takes the shared company key before its account row lock, so a first month or mode change waits for a month closer and the required set never changes under it.
- **Events.** `MonthClosed` and `MonthReopened` are S2-K's: only the audits are written; the usecases keep an empty events slot for them.
- **"Fechar mês" (Q-9b):** after a month was reopened alone, the owner closes it again by hand; every required account must still be closed.

## Month lock (decisions 1 and 5; user 2026-12-14 and 2026-12-15)

### What the closed month locks today

Only the writes that carry a `PeriodTouch::month`, or that the unit of work or a trigger probes by month:

- "Não cobrar" and its reversal, also between companies (Offsets, below);
- a title paid by someone else and its undo (`docs/paid-by-other.md`);
- an intercompany payment and its reversal, by the month of both companies; with a credit card, also its refund and the refund's undo, by the paying company's month (Intercompany, below);
- the category or plantio of a title with an intercompany or paid-by-other settlement in the month;
- a new account or a new `opening_on` in the month or before it, and a write on a transaction of a removed or restored account.

Not built: every row of the table below except the intercompany one. `find_closed_months` has no caller, and `STOCK_LOCK_ACTIVE` is false.

### What the rule locks

| What | Where the rule lives | Slice |
|---|---|---|
| Fiscal documents of M | `crates/fiscal/docs/period-close.md` | 2 |
| Funrural competence of M | Funrural, below; `docs/withholdings.md` | 2 |
| Payroll of competência M: runs, imports, guides, allocations | `crates/payroll/docs/period-close.md` | 2 |
| #126 offsets and barter offsets dated in M, and their reversal | Offsets, below | 2 |
| Intercompany, the month of both companies (built) | Intercompany, below | 2 |
| Stock movements dated in M | `crates/inventory/docs/period-close.md`, `crates/weighing/docs/stock.md`, `crates/farming/docs/applications.md` | 2b |

- **Before slice 2b (Q-21):** the month close ships without the stock lock; a closed month's screens name what it does not lock yet: "O mês fechado ainda não trava notas fiscais, Funrural, folha, compensações da troca por insumos nem estoque." (farm: without "Funrural"; `locks.stock` true: without "estoque").
- `period_closed` on a month: "O mês {mm/aaaa} está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês." (*proposed*).

### Funrural (decision 3, Q-11, Q-30 (fech.))

Not built: today none of the writes below looks at the closed month. Decided: while M is closed:

- a purchase `register`, or the `update` that prices one, whose competence is M: `period_closed`;
- a purchase `update` that changes its taxes when its competence is M: `period_closed`;
- the undo of a purchase whose competence is M: `period_closed`; reopen first;
- a competence move into or out of M, from a live trigger, the startup replay, or the owner's recompute (forced or not), is never applied: the purchase is held with `competence_pending_reason` `held_period_closed`, "Mês fechado" (*proposed*). After the reopen it is applied only when the owner runs the recompute; a reopen never recomputes by itself.

A late NF of a closed month: reopen, launch, close again.

### Offsets

- **#126 encontro de contas (not built):** no account, so the company month governs, by its agreement date. Registering or reversing one dated in a closed month: `period_closed` (#126 decisions of 2026-12-10 Q-4 and 2026-12-14 group D; spec `docs/product/features/offset-settlement.md`).
- **Barter offset (Q-22 (fech.)); the lock is not built, a closed month refuses neither the offset nor its reversal today.** Decided: no account; locked by the month of its `settled_on` (the sale's date): creating or reversing one in a closed month is `period_closed` (`docs/titles-and-settlements.md`).
- **"Não cobrar" (user, 2026-12-26):** no account; locked by the month of its `settled_on`. The preview, the register and the reversal of one dated in a closed month of the company answer `period_closed` with `scope = month` and the month text, until the month is reopened. Checked last by the usecase and again by the unit of work under the month's key. The one between two companies (`docs/intercompany-payments.md`) is refused, and so is its reversal, by a closed month in either company, which the text names. Tests: `a_closed_month_refuses_not_charging_and_its_reversal_until_it_is_reopened`, `a_month_closed_while_the_register_waits_refuses_it`.

### Intercompany (Q-12b)

**Built:** the offering company's account lock, for every payment and reversal; the month of both companies, for a payment with any account that isn't a credit card and its reversal (user, 2026-12-29); the paying company's month, for a payment with a credit card, its reversal, its refund and the refund's undo (the card keeps its own refusal). Decided:

An intercompany payment, or its reversal, is refused when the offering company's account is locked for its date **or** the month of that date is closed in either company: `period_closed` (`scope = intercompany`), "O mês {MM/AAAA} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas." (`docs/intercompany-payments.md`). `{MM/AAAA}` is the closed month and `{nome}` the company whose month (or account horizon) is closed; the same text for every user, on both sides (user, 2026-12-19; ADR 0045 R8.4). **Accepted risk (user, 2026-12-19):** a member of the paying company learns whether the other company's month is open or closed, never amounts.

**Title category and plantio (user, 2026-12-19, S1-C1 ruling 3):** an intercompany settlement with no account on the paying side still locks its title's category and plantio (Q-34), checked by the title's company and date (the month lock of the title's company). This overrides ADR 0045 R8.3 (c), which ignored such settlements.

## Reopen (decision 2)

| Rule | |
|---|---|
| Who | the owner only |
| Reason (Q-18) | required, trimmed, 10 to 200 characters, no control characters |
| Account | marks the close reopened (who, when, reason; never deleted), reopens every later closed month of that account (Q-7), and, if M or a later month that required the account was a closed month, reopens it in the same commit |
| Month alone (Q-9b, Q-28 (fech.)) | "Reabrir mês" reopens only M's month lock (what it covers today: What the closed month locks today); its accounts and every later month stay closed. While M is open, its stock and Funrural may change, and with them the cumulative positions shown for later closed months (stock balance on a date, Funrural to date); later months' own records stay locked. The dialog says so: "Os meses seguintes continuam fechados, mas o saldo de estoque e o Funrural acumulado que eles mostram podem mudar enquanto este mês estiver reaberto." (farm: "Os meses seguintes continuam fechados, mas o saldo de estoque que eles mostram pode mudar enquanto este mês estiver reaberto."; approved by the Maestro under the user's delegation of 2026-12-19) |
| Told (user, 2026-12-29, replaces Q-14 and AC-36) | the other owners see every reopen, of an account or of the month alone, in the system's bell with sound, with who and the reason. No e-mail and no WhatsApp |
| Events, audit | `AccountPeriodReopened`; `MonthReopened` decided, not built; `finance.account_period.reopen`, `finance.month_period.reopen` |

### Reopen notice (AC-36)

**Withdrawn (user, 2026-12-29).** The texts below are no longer sent; they stay for the deliveries already made. The notice is read from the closing itself by `GET /period-closes/reopened` (`usecases::period_close::reopened`, signed-in owner only, no table): the accounts and months reopened by another owner, every one not closed again and those closed again in the last 7 days, newest first, one entry per reopen, with who, when and the reason.

Only the account reopen is sent today: `MonthReopened` is not published, so the month text below is decided, not sent.

Approved by the Maestro under the user's delegation of 2026-12-19. Sent by `notification` (one notice per reopen: `AccountPeriodReopened`, and `MonthReopened` only with `cause = month_reopen`, ADR 0045 D7.1), plain UTF-8 text, as the module's other templates. Placeholders: `{company_name}`; `{reopened_by_name}`; `{date}` and `{time}` of the reopen (Brasília, `dd/mm/aaaa`, `HH:mm`); `{reason}` as typed (validated: no line breaks or control characters); `{account_name}` and `{month}` (`mm/aaaa`) of the account reopen; `{month}` of the month reopen; `{also}`, the other months the account reopen reopened (the event's later account months and company months), each as "{conta} em {mm/aaaa}" or "o mês {mm/aaaa}", joined by ", " and a final " e "; `{app_name}`.

| Notice | Channel | Text |
|---|---|---|
| Account reopen | e-mail | Subject: `Conta {account_name} reaberta em {month} — {company_name}`. Body, one line each: `{reopened_by_name} reabriu a conta {account_name} em {month} na companhia {company_name}, em {date} às {time}.` · `Motivo: {reason}` · `Também foram reabertos: {also}.` (left out when `{also}` is empty) · `Até a conta ser fechada de novo, os lançamentos dela nesse mês podem ser alterados. Veja no {app_name}.` |
| Month reopen | e-mail | Subject: `Mês {month} reaberto — {company_name}`. Body, one line each: `{reopened_by_name} reabriu o mês {month} no financeiro da companhia {company_name}, em {date} às {time}.` · `Motivo: {reason}` · `Até o mês ser fechado de novo, notas fiscais, Funrural, folha, encontros de contas e pagamentos entre companhias desse mês podem ser alterados. As contas continuam fechadas. Veja no {app_name}.` (farm: without "Funrural, "; once the stock lock is active, `locks.stock`: "…valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias e estoque desse mês…") |
| Both | WhatsApp (short; fits a Meta utility template) | `Fechamento reaberto na companhia {{1}}: {{2}} reabriu {{3}} no dia {{4}}. Motivo: {{5}}. Veja os detalhes no {app_name}.` `{{1}}` company; `{{2}}` who reopened; `{{3}}` `a conta {account_name} em {mm/aaaa}` or `o mês {mm/aaaa}`; `{{4}}` `{dd/mm/aaaa} às {HH:mm}`; `{{5}}` the reason without a final period. `{app_name}` is fixed text when the template is registered. No variable at the start or the end, none with a line break (Meta's template rules). Example: "Fechamento reaberto na companhia Cerealista Exemplo: Magno reabriu o mês 11/2026 no dia 19/12/2026 às 14:30. Motivo: Chegou uma nota de novembro depois do fechamento. Veja os detalhes no SCVC." |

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
| `first_close_month_missing` | 422 | Escolha o primeiro mês a fechar desta conta. | close of an account with no first month |
| `close_settings_locked` | 422 | Não dá para mudar com meses fechados. Reabra a conta antes. | a settings change while the account has a closed month |
| `statement_wrong_account` | 422 | O extrato é de outra conta (banco {banco}, agência {agência}, conta {número}). | identity mismatch |
| `statement_incomplete_period` | 422 | O extrato não cobre o mês inteiro de {mm/aaaa}: vai de {dd/mm/aaaa} a {dd/mm/aaaa}. | period not covered |
| `statement_invalid` | 422 | Não foi possível ler o extrato: {motivo} ¹ | unreadable, over 2 MB, over 5.000 lines |

¹ Approved by the Maestro under the user's delegation of 2026-12-19, with the screens' "O mês ainda não terminou. O extrato e o fechamento ficam para depois de {dd/mm/aaaa}." (the current month; {dd/mm/aaaa} its last day) and the toasts "Conciliado." and "Saldo informado.".

## Tables

In ADR 0045 (D4 and its revisions). A close or month close is never deleted, only marked reopened.
