# ADR 0045: Bank reconciliation and period close (#129, slices 1, 2 and 2b)

**Status:** **proposed (2026-12-14)**, Software Architect (arch-close). Track **Full** (money, locks across five modules, an upload of personal data, owner-only actions). Reviews next: Database Architect (D4, D12), Code Reviewer, QA [Security] (D5, D9, D10).
**Spec:** `docs/product/features/period-close.md` (decisions 1 to 6 of 2026-12-10, Q-1..Q-20 of 2026-12-14, AC-1..AC-41). **Rules:** `backend/crates/finance/docs/period-close.md`; `crates/{fiscal,inventory,payroll}/docs/period-close.md`; `crates/weighing/docs/stock.md` ("A closed month"); `crates/farming/docs/applications.md`; `crates/finance/docs/withholdings.md` (`held_period_closed`); `crates/finance/docs/intercompany-payments.md`.
**Screens:** `frontend/docs/design/screens/finance/{reconciliation,period-close-months,period-close-month,period-close-dialogs,period-lock}.md`.
**Contract fragment:** `docs/adr/0045-period-close.openapi.yaml`.
**Builds on:** ADR 0022 (finance corrections, lock order C4), ADR 0025 (intercompany), ADR 0028 (withholding competence lock order), ADR 0032 D8 (the accepted harvest-closing race, which this ADR does **not** reuse), ADR 0008 Delta 1 (scale review queue, for the date-change row only).
**Open with the user:** Q-21..Q-26 (spec) and Q-27..Q-30 (this ADR, end of file). Every decision below fits either answer; where an answer changes code, the switch is named.

## Context

Nothing stops a figure of a past month from changing. The user decided (2026-12-10) that each account closes per month once it matches the bank, that the month closes when every account is closed, and that a closed month locks fiscal documents and the Funrural competence, payroll and the stock, with no change ever written into a closed period (decision 6). The finance side is one module and its writes share one transaction. The month lock is read by four other modules (`fiscal`, `payroll`, `inventory`, `weighing`) that cannot read `finance`'s tables, and three of the stock's writers are asynchronous. ADR 0032 D8 accepted a race between a harvest closing and an inventory write. Decision 6 rules that out here: a write dated in M that commits after M's close is a defect.

## D1. One lock key per company-month, shared by every module

**Decision.** Every write whose governing date falls in month M of company C holds a **shared** transaction-level advisory lock on the key `period:<company_id>:<yyyy-mm>`, and does so **before** it reads whether M is closed. Every close and reopen that changes M's state holds the **exclusive** lock on that key while it decides and writes.

- The kernel gets `shared_kernel::postgres::period_lock` (feature `postgres`, next to `outbox` and `inbox`):
  - `period_key(company_id, month) -> String`: `month` is the 1st of the month (`NaiveDate`, Brasília), lowercase hyphenated UUID, `yyyy-mm`;
  - `share_periods(conn, &[(company_id, month)])` and `hold_periods(conn, &[(company_id, month)])`. Each one deduplicates and sorts the keys **as strings**, sets `SET LOCAL lock_timeout = '10s'`, then runs one `SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))` (or `pg_advisory_xact_lock`) per key, in that order.
  - The order is global because every module sorts the same strings. A hash collision between two keys only makes them wait for each other.
  - A lock timeout (`55P03`) or a deadlock (`40P01`) maps to the generic 409 `conflict`. An event's transaction fails and the outbox delivers it again.
- **Lock order (amends ADR 0022 C4 and ADR 0028's order).** The period locks are **step −1**: taken first, before any other lock of the transaction (ADR 0028 step 0 included).
  - A writer that learns a month only after taking row locks takes the extra key late. This happens to the competence planner (D7.2), which resolves a purchase's month inside its transaction. A late key can deadlock only with a multi-month exclusive holder (an account reopen, D6.4). Postgres detects that, and the writer gets 409 or a redelivery. This is accepted and rare.
  - A closer takes no row lock that a writer holds: it reads, then inserts or updates only its own close rows. So a closer is never inside a deadlock cycle with row locks.
- **Why it is race-free (decision 6).** A writer W and a closer K meet in one of two orders:
  - W gets the shared lock first. K waits for the exclusive lock until W commits, then reads in new READ COMMITTED statements. K sees W's rows, and an account close then sees the difference.
  - K gets the exclusive lock first. W waits until K commits. Postgres makes K's commit visible before it releases K's locks, so W's read after the lock sees M closed and W refuses.
  - The read may be a **port read on another pooled connection**, because the visibility guarantee does not depend on the connection. The transactions must be READ COMMITTED (the project default). A REPEATABLE READ writer would read a snapshot taken before the lock, and is forbidden here.
- **What is the governing date** (the month of): a finance transaction's `occurred_on` (old and new on a change); an account's `opening_on`; a purchase's competence month for Funrural; a received invoice's `issued_on` (old and new); a payroll run's `competence`; an inventory movement's `occurred_at` in Brasília; an offset's agreement date; an intercompany payment's date (both companies).
- **No cache on the write path.** The check after the lock is a primary-key probe and is never cached. Screens use the month read (D8) for disabling buttons, cached by the page for 30 s; the 422 stays the authority. This answers designer Q-D5: no `check` route.

Rejected:
- **A port that takes the caller's transaction.** It would make `finance` read inside another module's transaction and break "ports only read, on their own".
- **A kernel table of closed months** that `finance` writes and everyone reads. Two sources of truth, and a module writing kernel state that is not transport (outbox and inbox are transport).
- **Optimistic re-check after commit.** It cannot undo a committed write (decision 6).
- **ADR 0032 D8's read-before-transaction.** It is the race the user refused.

## D2. The closed-month port (`ClosedPeriods`)

Each consumer declares its own port, as the boundary rules require (`fiscal`, `payroll`, `inventory`, `weighing`; `farming` needs none because `inventory` refuses its exits). The shape is the same everywhere:

```rust
#[async_trait]
pub trait ClosedPeriods: Send + Sync {
    async fn closed_months(&self, company_id: Uuid, months: &[NaiveDate]) -> Result<BTreeSet<NaiveDate>, UseCaseError>;
}
```

- The provider is `finance::find_closed_months(pool, company_id, months)`: it returns the months, among those asked, that have a **live month close** (`finance.month_closes`, `reopened_at IS NULL`). `app`'s adapter `FinanceClosedPeriods` implements every consumer's port with it. A list in, a set out, one query (`= ANY($2)`), never one call per row.
- **Who calls it, and when.** The repository's write method (or the module's unit of work) calls it inside the write transaction, right after `share_periods` on the same months, and refuses with `period_closed` before writing. Usecases may also call it early, without a lock, for a fast message and for the assistant's previews. The early call never replaces the one after the lock.
- **What counts as closed for other modules: only the month (`MonthClose`).** An account close (`AccountPeriodClose`) is `finance`'s alone, and no other module needs it. A month reopened alone (D6.3) is open for every module even though its accounts stay closed.
- The fake `InMemoryClosedPeriods` lives in each module's `application/ports/fakes/`.

## D3. The finance lock inside `finance`

`finance` reads its own tables in its own transaction, so it needs no port. It has three layers:

1. **Usecase pre-check** (early, clear message, and the assistant's preview): `PeriodState::check(account_id, date)` and `check_month(date)`, read from the repositories.
2. **Unit of work, authoritative.** `Changes` gains `periods: Vec<(company_id, NaiveDate)>`. The usecase adds each month it touches, and `PgUnitOfWork::commit` adds the old and new month of every transaction row it writes. `commit` calls `share_periods` first (step −1), then, under the lock, re-reads the live account closes and month closes of those months and refuses with the typed error `PeriodClosed { scope, account_id, month }`. The usecase maps it to 422 `period_closed`.
3. **Database backstop (invariant of decision 6, AC-28).** Triggers make a forgotten writer fail loudly instead of changing a closed month silently:
   - `finance.transactions` `BEFORE INSERT OR UPDATE OR DELETE` (on UPDATE only when `account_id`, `direction`, `amount`, `occurred_on` or `deleted_at` change): for the OLD row (UPDATE, DELETE) and the NEW row (INSERT, UPDATE), it takes `pg_advisory_xact_lock_shared(hashtextextended(<the same key>, 0))`, which is a no-op when the unit of work already holds it. It then raises SQLSTATE `SC001` (message `period_closed`, detail `account:<id>:<yyyy-mm>`) if a live `account_period_closes` row exists for that (account, month).
   - `finance.accounts` `BEFORE UPDATE OF opening_balance, opening_on`: refuses when the account has any live close. `BEFORE INSERT` with `opening_on` in a month with a live `month_closes` row: refuses with `month:<yyyy-mm>`.
   - **Bypass, for the mandatory purges only (Q-19).** `SET LOCAL finance.period_lock_bypass = 'purge'`, set only by the company purge, a partner's LGPD purge and the retention jobs, then audited as today. A test greps that no other file sets it, like the existing "one `UPDATE finance.transactions`" test.
   - `PgUnitOfWork` maps `SC001` to `PeriodClosed`. Any other path that hits it answers 422 `period_closed`; for an event, the event is dead-lettered after its retries, which is the loud failure wanted.
- **The writer catalog.** S1-B (D12) starts by listing every writer of `finance.transactions` and `finance.accounts` (usecases, subscribers, jobs, migrations) in `crates/finance/docs/period-close.md`, each one with its rule: locked, purge bypass, or impossible in a closed month. Each one gets a refusal test. The usecases covered are those of AC-15: manual `register`/`update`/`remove`; transfer `register`/`update`/`remove` (either side); settlement `register`/`update`/`remove`, and every undo that needs an estorno (purchase, sale, withdrawal, fixation, service statement, input purchase, employee payment cancel, scheduled-salary cancel); intercompany payment and reversal; account `update` of the opening fields and `register`; a title's `category_id` change while a live settlement's transaction is in a closed (account, month), which is a usecase check because the category is the title's.
- **Not locked (AC-17, Q-12, Q-22 open).** Reads; document and comprovante links; a title's description; titles, contracts and fixations that move no account. A title whose new installment schedule would change no settlement is free. Under Q-22's recommendation, the cancellation of a sale or withdrawal **without** a settlement is free too. If the user answers Q-22 otherwise, the switch is adding `check_month` to those usecases (S2-A3), and no schema change is needed.
- **Projections are not locked.** `finance.fiscal_notes` and the like mirror another module's fact; their effects are locked (D7).

## D4. Data model (additive; Database Architect to review)

All tables are in the `finance` schema. Each table has `company_id`, and each is listed in the company purge and the export. None changes an existing row.

| Table | Columns (main) | Keys and checks |
|---|---|---|
| `account_close_settings` (1:1 with `accounts`) | `account_id` PK FK, `company_id`, `statement_mode` (`with_statement`/`without_statement`), `first_close_month DATE` (nullable: not chosen yet), `version`, `updated_by`, `updated_at` | `first_close_month` is a 1st of month. **No row means the default**: `bank` is `with_statement`, `cash` and `card` are `without_statement`, and no first month. So **no backfill** (AC-35) |
| `bank_statement_files` | `id`, `company_id`, `content BYTEA`, `sha256 BYTEA(32)`, `size_bytes` | `size_bytes ≤ 2 097 152`. In Postgres, not in the bucket: the file is at most 2 MB, and keeping it here makes the file, its lines and the refusal one transaction ("nothing stored"). The OFX type also does not fit the kernel's `MediaPolicy` |
| `bank_statements` | `id`, `company_id`, `account_id`, `month`, `format` (`ofx`; `csv` in slice 3), `file_id` FK, `period_start`, `period_end`, `ledger_balance` + `ledger_balance_on` (nullable together), `typed_balance` + `typed_by` + `typed_at` (nullable together), `line_count_file`, `uploaded_by`, `uploaded_at`, `retain_until DATE`, `version` | unique `(account_id, month)`: one statement per (account, month), replaced in place (D5.5) |
| `bank_statement_lines` | `id`, `company_id`, `statement_id` FK `ON DELETE CASCADE`, `position`, `posted_on`, `amount` (signed cents, `<> 0`), `fitid` (≤ 255), `memo` (≤ 255, personal) | index `(statement_id, amount)`. Only the lines dated in M are stored (AC-3); the others are counted in `line_count_file` and dropped |
| `statement_matches` | `id`, `company_id`, `statement_id` FK cascade, `account_id`, `month`, `created_by`, `created_at` | manual matches only (D6.2) |
| `statement_match_lines` | `match_id` FK cascade, `line_id` FK cascade | unique `line_id` |
| `statement_match_transactions` | `match_id` FK cascade, `transaction_id` | unique `transaction_id`; no FK to `transactions` (a purge removes both) |
| `statement_auto_exclusions` | `statement_id` FK cascade, `line_id` FK cascade, `transaction_id`, `created_by`, `created_at` | PK `(line_id, transaction_id)`: an automatic match the clerk undid (D6.2) |
| `account_period_closes` | `id`, `company_id`, `account_id`, `month`, `closed_by`, `closed_at`, `system_balance`, `compared_balance`, `compared_source` (`ledger`/`typed`/`counted`), `statement_id` (no FK), `statement_sha256` (nullable), `matched_lines`, `reopened_by`/`reopened_at`/`reopen_reason`/`reopen_cause` (`account`/`earlier_account`; nullable together, `CHECK`) | unique `(account_id, month) WHERE reopened_at IS NULL`. Insert-only, except setting the reopen fields once |
| `month_closes` | `id`, `company_id`, `month`, `closed_by`, `closed_at`, `close_cause` (`last_account`/`manual`), `reopened_by`/`reopened_at`/`reopen_reason`/`reopen_cause` (`account_reopen`/`month_reopen`; together, `CHECK`) | unique `(company_id, month) WHERE reopened_at IS NULL`; the port's probe uses it |
| `month_close_marks` | `id`, `company_id`, `month_close_id` FK, `month`, `kind` (`sefaz_cancellation`), `invoice_id`, `invoice_number` (nullable), `occurred_at` | unique `(month_close_id, invoice_id)` (idempotent, D7.6) |

- **Triggers** as in D3.3: one migration per function and trigger, and down files that drop them. A rollback of the code alone, with closes in the table, keeps the lock (the trigger) and only loses the screens. That is accepted and safe.
- **Retention (`retain_until`, Q-25).**
  - Under (a), the recommendation: the last day of M + 5 years.
  - Under (b): the upload date + 5 years.
  - The value is computed in `new` and stored, so the answer changes one function and no schema.

## D5. The statement (OFX): external input

### D5.1 Route and limits (AC-1, AC-4, Q-5)

- `POST /accounts/{id}/statements/{yyyy-MM}`, `multipart/form-data`, one part `file`. The route body limit is **2 MiB + 64 KiB**, raised on that route only (`app/docs/middleware.md`).
- Who may call it (owner or `bank_statement:create`), and that the caller is not an integration key, are both checked **before** the body is read. An integration key gets 403 whatever its permissions: an upload through a key is out of scope.
- The part is read up to 2 MiB. Beyond that: `statement_invalid` with "o arquivo passa de 2 MB", and nothing is stored.
- `month` must be a month that has already ended (in Brasília); the current or a future month answers `statement_invalid` with "o mês ainda não terminou". The account must be live, of the company, and `with_statement`; otherwise `statement_not_expected` (422, "Esta conta está marcada como sem extrato.").
- (account, M) must not be closed: `period_closed`.

### D5.2 Parser (`finance::enterprise::statement::ofx`, pure, no I/O)

- **Encoding.** It reads the OFX 1.x SGML header (`OFXHEADER:100`, `ENCODING`, `CHARSET`) or an OFX 2.x XML prolog. It decodes `USASCII`/`1252`/`ISO-8859-1` with `encoding_rs` and `UTF-8` as is; any other charset answers `statement_invalid`, "codificação não suportada".
- **XML.** An OFX 2.x body is parsed with `quick-xml` with no DTD, no entity expansion and no external fetch; a `<!DOCTYPE` or `<!ENTITY` is refused. SGML is read by a small tokenizer of its own (tags without closing are allowed).
- **Limits.**
  - At most 5 000 `<STMTTRN>`; the 5 001st stops the parse with "o arquivo passa de 5.000 lançamentos".
  - Nesting depth 32; a tag name of at most 32 bytes; a value of at most 1 024 bytes. Beyond those: `statement_invalid`.
  - Exactly one `<STMTRS>`/`<BANKACCTFROM>`; a second one answers "o arquivo tem mais de uma conta".
  - The parser never allocates more than the input's size times a constant. It must never panic: a proptest and a `cargo fuzz` target run over arbitrary bytes.
- **Fields read.**
  - `BANKID`, `BRANCHID`, `ACCTID`; `BANKTRANLIST/DTSTART`, `DTEND`; `LEDGERBAL/BALAMT`, `DTASOF`.
  - For each `STMTTRN`: `DTPOSTED`, `TRNAMT`, `FITID`, and `MEMO` (else `NAME`).
  - **Dates** take the first 8 digits (`YYYYMMDD`) as the bank's own date, with no time-zone conversion.
  - **Amounts** are signed decimals with `.` or `,`, at most 2 decimals, at most the R$ 100 bilhões cap, converted to cents exactly, with no float. A zero amount is skipped and counted.
  - **Text** is NFC-normalized, without control and `Cf`/`Zl`/`Zp` characters (the `OriginalName` cleaning), trimmed and cut to 255 characters.
- **Errors carry no content.** A `statement_invalid` names the reason in words ("arquivo sem lista de lançamentos", "valor inválido na linha {n}"), never a memo, an `ACCTID` or a value from the file.

### D5.3 Identity (AC-2), pending the user's sample

`same_account(ofx, BankDetails) -> bool` compares digits only (everything that is not a digit is removed), with leading zeros removed:

- `BANKID` must equal `bank_code`;
- `BRANCHID` must equal `branch`, with and without a trailing check digit;
- `ACCTID` must equal `number`, with and without its check digit on either side.

The variants are a table in the code, fixed with unit tests on the sample OFX (Q-5). Until the sample arrives, S1-A builds with these variants and marks the test `#[ignore = "awaits the user's sample OFX"]`.

On a mismatch: `statement_wrong_account`, which names the **account's** bank, branch and number, never the file's. The file's digits are not echoed: a wrong file may be another person's account.

### D5.4 Period and balance (AC-3, AC-10)

- `DTSTART ≤ M's 1st` and `DTEND ≥ M's last day`, otherwise `statement_incomplete_period` (`{dd/mm/aaaa}` of both). Some banks write `DTEND` as the day after, or as the export day; both cover M, so both pass.
- A missing `DTSTART` or `DTEND` answers `statement_invalid`, "o arquivo não informa o período". The sample may refine this.
- `LEDGERBAL`: when `DTASOF`'s date is M's last day, it is the compared balance (`ledger`). Otherwise the statement has no balance until the clerk types one: `PUT …/statements/{yyyy-MM}/balance` (owner or `bank_statement:create` or `bank_statement:reconcile`; open period), which sets `typed_balance`. A typed balance wins over a ledger balance of another day, never over one of M's last day.

### D5.5 Replace (AC-5) and idempotency

- **Same file.** An upload whose `sha256` equals the stored file's answers **200** with the existing statement and writes nothing. That is the replay of a double click or a retry.
- **Different file**, in one transaction:
  1. the period locks;
  2. the statement row `FOR UPDATE` (with its `version`);
  3. the new file, then the old file and its lines deleted (cascade), the new lines inserted, and the row updated;
  4. manual matches kept only when **every** line of the match has a new line with the same `(fitid, posted_on, amount)`. Duplicates pair one to one, by `position`. The kept matches are re-pointed to the new line ids; the others are deleted and listed once in the answer (`dropped_matches`). The same rule applies to `statement_auto_exclusions`;
  5. `typed_balance` kept only when the new file has no `LEDGERBAL` of M's last day.
- A replaced file is **not** kept. Only the audit keeps its `sha256` and line count, which keeps less personal data. A close that used it keeps its `statement_sha256` and its balances.
- **First upload:** 201. **Replace:** 200 with `replaced: true`.

### D5.6 Personal data (AC-32, Q-13)

- `memo` and `fitid` are personal data (a PIX memo carries a third party's name and CPF).
  - They are never in a log, a `tracing` field, an error, an event payload, or an audit record (not even a personal field).
  - The audit of an upload holds `account_id`, `month`, `sha256`, `line_count`, and `replaced`.
  - The entities' `Debug` prints `memo: ..`.
- **Who reads lines:** `GET …/reconciliations/{yyyy-MM}` only, for the owner, `bank_statement:reconcile` or `bank_statement:create`. Never the assistant (D10), never an integration key.
- **Export (AC-33)** carries the statements (`extratos.csv`), their lines with memos (`linhas_dos_extratos.csv`; the company's own bank data), the matches (`conciliacoes.csv`), the closes (`fechamentos_das_contas.csv`, `fechamentos_dos_meses.csv`, reasons included) and the marks.
  - The original files go in `financeiro/extratos/<statement_id>.ofx` through a **paged** source (`finance::export_statements_page`, one file per page, as `fiscal::export_company_page`), not in page 1: 60 months × 10 accounts × 2 MB would not fit in memory.
- **Retention job** `purge_expired_statements` (in `app`, daily, `System`):
  - it deletes up to 100 statements a run with `retain_until < today`: the file, the lines, the matches and the exclusions. The closes keep their figures;
  - it sets the bypass of D3 (no transaction is touched, but the statement of a closed period is);
  - it writes one `ActionPerformed` `finance.bank_statement.purge` per statement, with no memo.
- **Company purge:** deletes everything. **A partner's LGPD purge** does not search memos (Q-27).

## D6. Reconciliation (AC-6..AC-9, AC-19; Q-1, Q-2)

### D6.1 The system side

These are the live transactions of the account with `occurred_on` in M: `manual`, `settlement`, each side of a `transfer`, and the `Out` of an intercompany payment on an offered account (it is a row of that account). Offsets have no account and never appear.

Signed amount: `In` is `+amount`, `Out` is `−amount`.

### D6.2 Matching

A pure function `reconcile(lines, transactions, manual_matches, exclusions) -> Reconciliation`, in `enterprise`, with no I/O.

- **Manual matches are stored.** Their lines and transactions leave the pool first.
- **Automatic matches are derived on every read, never stored.** A remaining line L and a remaining transaction T match when:
  - `L.amount == T.signed_amount`;
  - `|L.posted_on − T.occurred_on| ≤ 3` days;
  - `(L, T)` is not in the exclusions;
  - **mutual uniqueness:** T is L's only candidate **and** L is T's only candidate.

  This is order-independent by construction. With two or more candidates on either side, nothing matches, and L gets `suggestions` (the candidate transaction ids). This meets Q-1 ("only when there is a single candidate", "a transaction takes at most one automatic match") and makes AC-9 automatic for automatic matches.

  Why derived: a lançamento the clerk adds later to fix a difference matches with no further action, and a corrected transaction leaves its match by itself. The close freezes the result (D6.4), since nothing in a closed (account, M) can change.
- **Manual match (AC-8).**
  - `POST …/reconciliations/{yyyy-MM}/matches {line_ids, transaction_ids}` needs the owner or `bank_statement:reconcile`, and the period open.
  - Each side has at least 1 and at most 50 ids, and one side has exactly 1 (1:1, 1:n, n:1; never n:m, Q-2).
  - Every id must belong to this statement or account and month, and be live and not already matched.
  - **The signed totals must be equal** (designer Q-D1, recommendation (a); under (b) a check that each side has one direction is added). Otherwise `match_totals_differ` (422), "Os valores não batem: extrato {valor}, sistema {valor}.".
  - An id that is already matched answers 409 `already_matched`, so a resent request writes nothing (idempotent).
  - The ids are taken in a sorted order and the unique constraints stop a concurrent double.
- **Undo (`DELETE …/matches/{match_id}`).**
  - For a manual match, `match_id` is its id, and the match is deleted.
  - For an automatic match, `match_id` is **the line's id** (UUIDs v7 never collide across tables). The server stores an exclusion for that (line, transaction) pair, so the pair is not proposed again. The two sides return to the lists, or to the suggestions.
  - An unknown id answers 404.
  - Both are audited.
- **A change after matching (AC-9).** `PgUnitOfWork::commit`, in the same transaction that writes a transaction row whose `account_id`, `amount`, `direction`, `occurred_on` or `deleted_at` changes, deletes its `statement_match_transactions` rows and the matches left without a transaction (`DELETE … WHERE transaction_id = ANY($1)`). These are open periods only, because a closed one refuses the write first. No audit is written for this, since the write itself is audited. The exclusions of that transaction are deleted too.

### D6.3 The lists (AC-7)

- `matched` (each with `match_id`, `kind` `automatic`/`manual`, `created_by_name`, `created_at`, its lines and transactions), `missing_in_system` (lines), `missing_in_statement` (transactions), each with `count` and a signed `total`.
- `balances`:
  - `statement` (null while there is none);
  - `system`: `opening_balance` plus the live transactions up to M's last day, the `balance_after` rule;
  - `difference` = statement − system (null while there is no statement balance);
  - `as_of` (M's last day).
- **Size.** It is one bounded document, not a paged list (an exception to `docs/http.md` pagination, justified by the 5 000-line cap and the screen's need to select across the whole month). The system side is capped at 10 000 rows; beyond that, 422 `reconciliation_too_large`, which no real account reaches.

### D6.4 Close per account (AC-11..AC-13, AC-19; Q-6..Q-8)

`POST /accounts/{id}/period-closes {month, counted_balance_cents?}`, owner only (D10). The transaction:

1. `hold_periods([(C, M)])`, exclusive.
2. The account is live, or removed but required (D6.5). M has ended. The account has a `first_close_month` (otherwise `first_close_month_missing`, 422, "Escolha o primeiro mês a fechar desta conta."), and M ≥ it (otherwise `period_close_order`).
3. **Order (Q-7).** M is the account's first month, or (account, M−1) has a live close. Otherwise `period_close_order`, "Feche {mm/aaaa} desta conta antes.".
4. **Conditions, on current data, after the lock.**
   - `with_statement`: a statement exists, with a compared balance (ledger of M's last day, or typed); `reconcile(...)` has empty `missing_in_system` and `missing_in_statement`; and `difference == 0`.
   - `without_statement`: `counted_balance_cents` is present and equals the system balance (otherwise `counted_balance_differs`, 422, AC-12's text).
   - If not met: `period_not_reconciled` (422) with `differences` (n) or `difference_cents`.
5. Insert `account_period_closes` (the balances, the source, the statement and its `sha256`, `matched_lines`). Then D6.5, the month. Then `ActionPerformed` `finance.account_period.close` and `AccountPeriodClosed`.

- **Already closed:** 409 `period_already_closed` (a double click writes nothing).
- **Close again (AC-19):** the same path. The reopened row stays and a new row is inserted. The statement, the manual matches and the exclusions were never deleted by the reopen, so they are reused.

### D6.5 Required accounts and the month (AC-20, AC-38; Q-9, Q-23)

**Required for M:** the accounts of the company with `opening_on ≤ M's last day` and that either:

- are live, or were removed after M's last day (`deleted_at` in Brasília after it); or
- were removed earlier but have a live transaction in M.

**And** (Q-23): an account is also required when its `first_close_month` is null (it blocks, and the screen says "Escolha o primeiro mês…").

- Under (a): only when `first_close_month ≤ M`.
- Under (b): always. The settings route then refuses a `first_close_month` later than the company's earliest live month close (`first_close_month_after_company`, 422).

This is one predicate, `RequiredAccounts::for_month`, with tests for both answers behind a constant `ACCOUNT_REQUIRED_FROM_FIRST_MONTH: bool`.

- **The month closes by itself.** In the same transaction as an account close (still under the exclusive key): if every required account of M has a live close and M has no live `month_closes` row, insert it with `close_cause = last_account` and `closed_by` = the closer, then `MonthClosed` and the audit `finance.month_period.close`. This also covers AC-26 (closing an account again after a reopen).
- **"Fechar mês" (`POST /period-closes/months/{yyyy-MM}/close`, AC-38):**
  - it needs M without a live month close (otherwise 409 `period_already_closed`) and every required account closed;
  - otherwise `month_accounts_open` (422), with `open_accounts: [{id, name}]`, the message "Ainda há contas abertas neste mês: {nomes}." (*proposed*);
  - `close_cause = manual`.
- **The month's order.** A month close does **not** require M−1's month to be closed. Each account's own order already holds, and a month reopened alone (D7.1) must not block the later ones.
- **New account (AC-15).** `register` (or an `opening_on` update) with `opening_on` in a month with a live month close answers `period_closed` (`month` scope); the trigger of D3.3 backs it.

## D7. Month lock, reopen, and each module

### D7.1 Reopen (AC-18, AC-26, AC-36, AC-37; Q-7, Q-9b, Q-14, Q-18)

- **Reason.** Trimmed, 10 to 200 Unicode characters (`chars`), no control characters (ADR 0032 D9 C-1). A reason outside those limits: `invalid` on `reason`, "O motivo precisa ter de 10 a 200 caracteres.".
- **Account reopen** (`POST /accounts/{id}/period-closes/{yyyy-MM}/reopen {reason}`, owner):
  1. read the live closes of the account from M onwards, and the live month closes from M onwards;
  2. `hold_periods` on all of those months (exclusive, sorted keys);
  3. re-read them, and set the reopen fields: `reopen_cause = account` on (account, M), `earlier_account` on the later ones; on every live month close from M on that required this account, `reopen_cause = account_reopen`.
  4. Events: one `AccountPeriodReopened` (with `months` of the account and `company_months` reopened, the reason, and who), plus one `MonthReopened` per company month reopened (`cause: account_reopen`). Audits: `finance.account_period.reopen`, and `finance.month_period.reopen` per month.
  - M not closed (already reopened, never closed): 409 `period_not_closed`. The designer's "Essa conta já tinha sido reaberta." comes from that code.
- **Month alone (`POST /period-closes/months/{yyyy-MM}/reopen {reason}`, owner).**
  - The exclusive key on M only. It sets the reopen fields with `reopen_cause = month_reopen`.
  - The accounts stay closed. The **later months are not reopened**: AC-37 says "only M's month lock lifts". Q-7's cascade is about accounts; Q-28 confirms this.
  - Events and audit: `MonthReopened` (`cause: month_reopen`, with the reason), `finance.month_period.reopen`.
- **Told (AC-36).** `notification` subscribes to `AccountPeriodReopened` and to `MonthReopened` **only when `cause = month_reopen`**, so an account reopen sends one notice, not one per month. It sends an e-mail and a WhatsApp to every owner (`RecipientDirectory`): who, what (account and months, or the month) and the reason.
  - The reason travels in the payload, which is business text written by the owner, not a secret. It is not logged.
  - The WhatsApp template may need the provider's approval before slice 1 ships, which is a lead time for DevOps.

### D7.2 Funrural competence (AC-21, slice 2; `crates/finance/docs/withholdings.md`)

- The purchase `register`, the pricing `update`, a taxes `update` and the undo (Q-11), when the competence month is closed: `period_closed`. This is a usecase pre-check plus the unit-of-work check, with the key of the competence month in `Changes.periods`.
- **Competence moves.** The competence planner (ADR 0028, inside the transaction) takes `share_periods` on the stored and candidate months (late, D1), and reads `month_closes` for them. A move into or out of a closed month is not applied: the purchase gets `competence_pending_reason = held_period_closed`, in every mode, forced included.
  - Only the owner's recompute after the reopen applies it, as the withholdings doc says. No automatic recompute on `MonthReopened` (that is Q-30, a new question).
  - `held_period_closed` joins the reason list. It is a text column, and a migration widens the `CHECK` (additive).

### D7.3 Fiscal (AC-22, slice 2)

- `fiscal`'s writes that touch a received invoice whose `issued_on` (old or new) is in a closed month answer `period_closed`: attach, update, remove, purge by a user, and an `issued_on` change.
  - They hold `share_periods` and then call `ClosedPeriods` inside the write transaction.
- **The import batch** (screen, assistant, key): the batch takes the shared keys of **all** the months of its notes once, sorted, at the start of its transaction. It reads the closed set once, refuses those notes one by one (`period_closed` with `index` per note, as today) and goes on with the rest.
- **Issuing** is dated today and does not check.
- **A SEFAZ cancellation** is never refused (D7.6).
- The retention purge and the company purge do not call the guard.

### D7.4 Payroll (AC-25, slice 2)

- A run, a correction version and a reversal version of competência M hold the key (C, M) and call `ClosedPeriods`; when M is closed they answer `period_closed`.
- Charge profiles, provisions and the time sheet are not locked.
- **The accountant's PDF (Q-24).**
  - Under (a), the recommendation: no check.
  - Under (b): `POST /payroll/runs/{id}/documents` and its remove add the same guard.
  - It is one call either way.

### D7.5 Offsets (#126) and intercompany (AC-27, AC-40; Q-12b)

- **Offset register and reversal**: the key and `check_month` on the agreement date. #126 is on its own branch. Its builder adds the call in the same unit of work, and this ADR gives the helper.
- **Barter offset (Q-22).** Under the recommendation, `check_month` on the sale's month in the barter offset's create and reversal. Under the other answer, nothing is added.
- **Intercompany payment and reversal.** The keys of both companies, sorted. The offering company's account close is checked by the D3.3 trigger, since its row is a transaction of that account. The paying company's month is checked against `month_closes` of that company, which is the same schema and the same transaction.
  - A refusal from either side gives `period_closed` with `scope = intercompany` and the message "O período está fechado em uma das companhias.". It does not say which company, so the other company's state does not leak.

### D7.6 A SEFAZ cancellation in a closed month (AC-39, Q-10, Q-26)

- `finance`'s existing `FiscalNoteChanged` subscriber, when `direction = issued`, the projection's stored status was `active` and the new one is `inactive`, `replay = false`, and `issued_on`'s month has a live month close:
  - inserts a `month_close_marks` row. It is idempotent by `(month_close_id, invoice_id)` and the inbox;
  - publishes `MonthChangedAfterClose` (`company_id`, `month`, `invoice_id`, `invoice_number`).
- `notification` tells every owner: "A nota {n} de {mm/aaaa} foi cancelada na SEFAZ depois do fechamento do mês." (*proposed*).
- **Q-26.** The mark hangs on the **month close row**.
  - Under (a), the recommendation: `changed_after_close` is "the live close has a mark", so a new close starts clean and the history keeps the old one.
  - Under (b): it is "any close of M has a mark".
  - It is one query (`MonthState::changed_after_close`), with no schema difference.
- The shared change: `FiscalNoteChanged` gains `number: Option<i64>` (`#[serde(default)]`, payloads only grow). It is filled by `fiscal`.

### D7.7 Stock (slice 2b; AC-23, AC-24, AC-41)

`inventory` owns the authoritative check of every stock write:

- **Manual movement, batch, batch preview, transfer between companies.** `share_periods` on the movement's months, and on both companies for a transfer. Then `ClosedPeriods`, then `period_closed` (a batch names `error.index`). The preview runs the same check without the lock.
- **The subscribers.** `TicketStockRequested`, `PurchaseRegistered`, `InputPurchaseRegistered`, `HarvestClosed` and `FieldApplicationStockRequested` take the key in their transaction and answer, respectively, `TicketStockRejected`, `PurchaseRejected`, the invalid-event path, `HarvestSurplusRejected` or `FieldApplicationStockRejected`, each with code `period_closed`. These are new code values in existing `String` fields, so no payload changes.
- **`finance` first.** A grain purchase, input purchase or harvest closing dated in a closed month is refused in `finance`'s usecase (`check_month`, unit of work), so the event normally never asks. Inventory is the backstop, and this ADR closes the race on that backstop. The harvest-closing race of ADR 0032 D8 is a different one and is unchanged.
- **Reversals** are dated now and are not checked, except the reversal of a purchase's transfer, which `finance`'s undo refuses (Q-11).
- **`weighing` (AC-24, Q-10b).**
  - A ticket whose request `inventory` refuses with `period_closed` becomes `Rejected` with `stock_rejection = period_closed`. That is the existing state machine and needs no new status.
  - It appears in the scale's review under "Mês fechado no financeiro" (*proposed*). Until ADR 0008 Delta 1's review queue exists, it appears in the tickets list filter `stock_rejection=period_closed` with the banner.
  - `weighing` subscribes to `MonthReopened`. For the company's tickets `Rejected` with `period_closed` whose `second_weighing_at` (Brasília) falls in that month, it sets `repost_due = true`. The existing `RepostDueTicketsUseCase` reposts them (its condition grows from "`insufficient_stock`" to "`insufficient_stock` or `period_closed`").
  - **`repost_due` therefore stays**: its planned drop in `crates/weighing/docs/stock.md` is cancelled.
  - If the month closes again before the repost, the ticket returns to `Rejected`/`period_closed` and waits for the next reopen. Nothing is lost.
  - The #101 alert's `{motivo}` for `period_closed`: "mês fechado no financeiro".
  - **The scale's date-change row** (ADR 0008 Delta 1, when built) reads `weighing::ClosedPeriods` without a lock to send a date change into or out of a closed month to review. That is non-authoritative, because the human review and `inventory`'s check follow.
- **`farming` (AC-41).** No port. `FieldApplicationStockRejected` with `period_closed` ends the application `Rejected`, and the screen shows "Mês fechado no financeiro" with "Lançar de novo" after the reopen.
- **Q-21.** The month read carries `locks.stock`: a `const STOCK_LOCK_ACTIVE: bool` in `finance` (D8), `false` until slice 2b ships.
  - Under (a), the recommendation: slice 2 ships with `false` and the notice. When 2b ships, the constant flips, and the lock applies to every month already closed, because it reads the closes.
  - Under (b): slices 2 and 2b go out in one release, and nothing else changes.

## D8. Reads and settings (AC-29, AC-35; designer Q-D2, Q-D4, Q-D5)

- `GET /period-closes/months?year=yyyy` (owner, `account:read`, assistant).
  - Its rows: `month`, `state` (`open`/`closed`/`reopened`), `changed_after_close`, `required_accounts`, `closed_accounts`.
  - It runs from the current month back to the oldest month any account may close (the earliest `first_close_month`, else the earliest `opening_on`), in the year asked.
  - It holds at most 12 rows, so it has no paging.
  - `state` is `reopened` when the newest close row of M is reopened.
- `GET /period-closes/months/{yyyy-MM}` (same callers).
  - Its fields: `month`, `state`, `changed_after_close`, `marks`, `locks: { stock }`, `closed_at`, `closed_by_name`.
  - `accounts[]`: `account {id, name, kind, removed}`, `statement_mode`, `required`, `first_close_month`, `state` (`open`/`reconciled`/`closed`/`reopened`), `statement {uploaded_at, uploaded_by_name} | null`, `difference_cents | null`, `last_closed_month`.
  - `history[]`: `kind`, `at`, `by_name`, `reason`. The reason is omitted for the assistant.
  - `reconciled` is computed by the same `reconcile` function, so this read costs one reconciliation per bank account. That is acceptable for ~10 accounts. A month with more than 20 `with_statement` accounts answers `difference_cents: null`, `state: open`, and the page asks for the account's own read.
- `PATCH /accounts/{id}/close-settings {statement_mode?, first_close_month?}` (owner).
  - It is refused with `close_settings_locked` (422, "Não dá para mudar com meses fechados. Reabra a conta antes.") while the account has any live close (Q-D2 (a)). A switch to `without_statement` is also refused while an open month of the account has a statement ("Esta conta tem extrato enviado em {mm/aaaa}.").
  - Under (b), only `first_close_month` stays fixed.
  - It is versioned (`version` in the body; 409 on a mismatch). Audit: `finance.account_close_settings.update`.
- Every account read (`GET /accounts`, `/accounts/{id}`) gains `statement_mode`, `first_close_month` and `last_closed_month` (nullable), for the "Fechada até {mm/aaaa}" line.
- **Q-D4:** keep the explicit settings dialog, as the designer recommends. The close route never sets `first_close_month`.

## D9. Errors

`ErrorDetail` gains optional fields (a kernel change): `scope` (`account`/`month`/`intercompany`), `month` (`yyyy-MM`), `account_id`, `open_accounts`, `differences`, `difference_cents`, `dropped_matches`.

| Code | Status | When |
|---|---|---|
| `period_closed` | 422 | a write into a closed (account, M) or month (D3, D7); texts from the spec (AC-16, AC-27) |
| `period_not_reconciled` | 422 | close with differences or an unequal balance (`differences`, `difference_cents`) |
| `counted_balance_differs` | 422 | close "sem extrato" with an unequal counted balance |
| `period_close_order` | 422 | M−1 is open, or M is before the first month |
| `first_close_month_missing` | 422 | the account has no first month |
| `period_not_ended` | 422 | M has not ended (close, upload, "Fechar mês") |
| `period_already_closed` / `period_not_closed` | 409 | a repeated close or reopen |
| `month_accounts_open` | 422 | "Fechar mês" with required accounts open |
| `statement_invalid` / `statement_wrong_account` / `statement_incomplete_period` / `statement_not_expected` | 422 | D5 |
| `match_totals_differ` / `already_matched` | 422 / 409 | D6.2 |
| `close_settings_locked` | 422 | D8 |
| `reconciliation_too_large` | 422 | D6.3 |

## D10. Permissions, callers, the assistant, audit

| Action | Owner | Member | Integration key | Assistant |
|---|---|---|---|---|
| Upload or replace, type the balance | yes | `bank_statement:create` | 403 | `closed` |
| Read a reconciliation (lines) | yes | `bank_statement:reconcile` or `bank_statement:create` | 403 | `closed` |
| Match, undo | yes | `bank_statement:reconcile` | 403 | `closed` |
| Months list, month detail | yes | `account:read` | `account:read` | `read` (reasons omitted) |
| Close, reopen, "Fechar mês", "Reabrir mês", close settings | yes | 403 | 403 | `closed` |

- **Permissions.** `bank_statement:create` ("Enviar extrato") and `bank_statement:reconcile` ("Conciliar extrato") go in `finance::PERMISSIONS`. `auth` refuses them on integration keys: add them to the keys' refused list, the way `OWNER_GRANTED_PERMISSIONS` is refused today. Whether a non-owner may grant them is left as today.
- **Owner-only** is checked with `Actor::is_owner()` in the usecase. `System` never closes or reopens.
- **The assistant (AC-34).** `assistant-operations.txt` gets `finance_period_months` and `finance_period_month` as `read`, and every other new operation as `closed`. Its previews of writes in a closed period already refuse, because the pre-check (D3.1, D2) runs in the usecase's validation, which the preview shares.
- **Audit** actions:
  - `finance.bank_statement.upload` / `.replace` / `.balance` / `.purge`;
  - `finance.statement_match.create` / `.remove`;
  - `finance.account_close_settings.update`;
  - `finance.account_period.close` / `.reopen`;
  - `finance.month_period.close` / `.reopen` / `.mark`.

  `reopen_reason` is a personal field. No memo, `fitid` or file digit ever appears.

## D11. Events (catalog: `crates/shared_kernel/docs/events.md`)

| Event | Payload | Publisher | Consumers |
|---|---|---|---|
| `AccountPeriodClosed` | `company_id`, `account_id`, `month`, `close_id`, `occurred_at` | finance | none yet (catalog, future) |
| `AccountPeriodReopened` | `company_id`, `account_id`, `months: Vec<NaiveDate>`, `company_months: Vec<NaiveDate>`, `reopened_by`, `reason`, `occurred_at` | finance | notification |
| `MonthClosed` | `company_id`, `month`, `month_close_id`, `cause` (`last_account`/`manual`), `occurred_at` | finance | none yet |
| `MonthReopened` | `company_id`, `month`, `cause` (`account_reopen`/`month_reopen`), `reopened_by`, `reason: Option<String>` (only for `month_reopen`), `occurred_at` | finance | notification (`month_reopen` only), weighing (slice 2b) |
| `MonthChangedAfterClose` | `company_id`, `month`, `invoice_id`, `invoice_number: Option<i64>` | finance | notification |

Every consumer is idempotent through the inbox. Events arrive out of order, so `weighing`'s repost reads the live state through the port in the job, never the event's age.

## D12. Slices, owners and dependencies (each ≤ 1 day)

`[I]` is an integration task (shared files: `shared_kernel`, `app`, `Cargo.*`, `openapi.json`, `schema.ts`, `package.json`), one at a time. Module tasks are disjoint and run in parallel.

| # | Slice | Owner (role, area) | Depends on | Parallel with |
|---|---|---|---|---|
| S1-K | `[I]` kernel `period_lock`, `ErrorDetail` fields, events `AccountPeriodClosed`/`Reopened`, auth's key-refused list | Backend Dev, integration | this ADR | S1-A, S1-F1 (MSW) |
| S1-A | finance: migrations D4 (slice-1 tables), OFX parser (fuzz + proptest), upload, replace, typed balance | Backend Dev, finance | S1-K (types only; can stub) | S1-B, S1-F1 |
| S1-B | finance: `reconcile` (pure, property tests), the reconciliation read, match and undo, D6.2 invalidation in `PgUnitOfWork` | Backend Dev, finance (second instance after S1-A merges its tables; or same instance sequentially) | S1-A tables | S1-F2 |
| S1-C | finance: close settings, account close and reopen, the writer catalog, the D3 lock (`Changes.periods`, triggers, bypass), refusal tests for every writer | Backend Dev, finance, **top tier** | S1-A, S1-K | S1-N |
| S1-N | notification: the reopen notice (e-mail, WhatsApp template) | Backend Dev, notification | S1-K | S1-C |
| S1-I | `[I]` app: router, body limit, retention job, export paged source, `openapi.json`, `assistant-operations.txt`; then the full backend validation | Backend Dev, integration | S1-A..S1-N approved by QA | — |
| S1-F1 | web: reconciliation page, upload dialog, match bar (MSW on the fragment) | Frontend Dev, finance | this ADR | backend |
| S1-F2 | web: close and reopen dialogs, settings dialog, months list and month page (slice-1 view), lock notices on finance screens (`period-lock.md`) | Frontend Dev, finance | this ADR | S1-F1 |
| S2-K | `[I]` events `MonthClosed`/`Reopened`/`ChangedAfterClose`, `FiscalNoteChanged.number` | Backend Dev, integration | S1-I | S2-A |
| S2-A1 | finance: month close (automatic, "Fechar mês"), month reopen, required accounts (Q-23 constant), `find_closed_months`, the month reads | Backend Dev, finance, top tier | S1-I | S2-B, S2-C |
| S2-A2 | finance: Funrural guards and `held_period_closed`, intercompany B side, the SEFAZ mark subscriber; offsets and barter (Q-22) hooks | Backend Dev, finance, top tier | S2-A1 | S2-B, S2-C |
| S2-B | fiscal: `ClosedPeriods` port, guards on attach, import, update, remove, `issued_on`; `number` in `FiscalNoteChanged` | Backend Dev, fiscal | S2-K | S2-A*, S2-C |
| S2-C | payroll: `ClosedPeriods` port, run, correction and reversal guards (Q-24 switch) | Backend Dev, payroll | S2-K | S2-A*, S2-B |
| S2-N | notification: month reopen and mark notices | Backend Dev, notification | S2-K | S2-A* |
| S2-I | `[I]` app: `FinanceClosedPeriods` adapter for fiscal and payroll, routes, `openapi.json`; full validation | Backend Dev, integration | S2-A..S2-N approved | — |
| S2-F | web: month page complete, "Fechar mês"/"Reabrir mês", lock notices on fiscal, payroll and offsets | Frontend Dev, finance (+ fiscal/payroll screens by their owners) | this ADR | backend |
| S2b-A | inventory: port, manual/batch/transfer guards, subscriber backstops | Backend Dev, inventory, top tier | S2-I | S2b-B |
| S2b-B | weighing: `period_closed` handling, `MonthReopened` subscriber, repost condition, #101 text; `repost_due` kept | Backend Dev, weighing | S2-I | S2b-A |
| S2b-C | finance: purchase, input purchase and harvest-closing refusals; `STOCK_LOCK_ACTIVE = true` | Backend Dev, finance | S2-I | S2b-A/B |
| S2b-I | `[I]` app adapters for inventory and weighing; full validation incl. e2e | Backend Dev, integration | S2b-A..C approved | — |
| S2b-F | web: inventory, weighing and farming notices; remove the stock notice | Frontend Dev | this ADR | backend |

Gates for each slice: area QA + Code Reviewer. QA [Security] on S1-A (parser, upload), S1-C (lock, owner-only), S1-I (body limit, export, retention) and S2-A2 (intercompany). Database Architect on S1-A/S1-C/S2-A2 migrations. QA [Integration & E2E] after S2b-I (the cross-module journey).

## D13. Tests as invariants

The tests that each slice's QA must find, beyond the AC examples:

1. **No write into a closed period (decision 6).** For each row of the writer catalog (D3) and each guarded path in D7: table-driven, closed → 422 `period_closed` and zero rows changed (counts before and after); the same write in an open month passes.
   - A real-database test fires the trigger with a raw `INSERT`/`UPDATE` and expects `SC001`.
2. **Race (D1).** A real-pool test with two connections.
   - (i) The writer holds the shared key and pauses at a barrier; the close starts and must wait; the writer commits; the close then sees the row.
   - (ii) The close holds the exclusive key; the writer must wait and then refuse.
   - It runs for `finance` and for one port consumer (`inventory` in 2b, `fiscal` in 2).
3. **Append-only closes.** No close or month-close row is ever deleted outside the purges, and reopen fields are set once (a `CHECK` plus a repository test).
4. **`reconcile` properties** (proptest):
   - the output does not depend on the input order;
   - each line and each transaction is in at most one match;
   - an automatic match always has equal signed amounts and at most 3 days between the dates;
   - with two candidates, nothing matches;
   - the totals of the three lists add up to the inputs.
5. **Parser.**
   - It never panics on arbitrary bytes (fuzz target plus a proptest corpus).
   - Each limit is refused exactly at N+1.
   - A refusal stores nothing (row counts and bucket untouched).
   - No memo appears in any error.
6. **The month closes iff every required account is closed** (generated sets of accounts, removals, first months, for both Q-23 answers).
7. **Personal data.** A `tracing` capture during upload, match and close contains no memo or `fitid`; the audit rows' JSON contains none.
8. **Bypass.** A grep test: only the purge files set `finance.period_lock_bypass`.
9. **Idempotency.**
   - Re-uploading the same file writes nothing.
   - A double close or reopen gives 409 and writes nothing.
   - Every subscriber run twice with one inbox entry gives a single effect.

## Consequences

- (+) Decision 6 holds across modules with no cross-module transaction. One rule (shared key, then read) serves synchronous and asynchronous writers alike.
- (+) The trigger turns a forgotten finance writer into a loud refusal, not a silent change of a declared month.
- (+) Automatic matches follow the data, so fixing a difference needs no re-run.
- (−) Every guarded write takes one advisory lock and one primary-key probe, and a port consumer uses a second pooled connection for a moment. The pool minimum (10) is enough for the expected load; keep the default 20.
- (−) Late keys (competence planning) can deadlock with a multi-month reopen. Postgres detects it and the writer retries (409 or redelivery).
- (−) Statement files live in Postgres (≤ 2 MB each; about 1 GB over 5 years for 10 accounts). That is accepted for atomicity, and the retention job bounds it.
- **Reversibility.** All schema changes are additive. Dropping the triggers and the tables (down files) loses the closes and statements, so after the first close, roll forward only.

## Questions for the user (pt-BR)

The spec's open questions (Q-21..Q-26) stand as written by the PO, and this design fits each answer (the switches are in D3, D4, D6.5, D7.2, D7.4, D7.6, D7.7). The questions below are new or come from the designer. Each has a recommendation:

- **Q-27 Nomes nos memorandos do extrato e a exclusão de um parceiro (LGPD).** O memorando de uma linha do extrato traz o nome e às vezes o CPF de quem pagou ou recebeu (PIX). Esses textos não ficam ligados ao cadastro do parceiro. Quando um parceiro pede a exclusão dos dados dele:
  - (a) o extrato fica como veio do banco até o fim dos 5 anos, como registro bancário da empresa;
  - (b) o sistema procura o nome dele nos memorandos e apaga.

  **Recomendo (a).** O extrato é documento do banco guardado por obrigação, e (b) apagaria por engano homônimos e mudaria um mês fechado.
- **Q-28 "Reabrir mês" sozinho e os meses seguintes.** Ao reabrir só o mês 10/2026 (notas, Funrural, folha), o 11/2026, se estiver fechado:
  - (a) continua fechado;
  - (b) reabre junto, como acontece ao reabrir uma conta.

  **Recomendo (a)**, que é o que o AC-37 diz ("só o mês reabre"). A nota atrasada de outubro mexe só no Funrural de outubro.
- **Q-29 Conciliar valores com sinais diferentes (pergunta do designer, Q-D1).** Uma conciliação feita à mão pode juntar uma linha de −100 e outra de +100 (um estorno do banco) contra nada, ou um pagamento contra um estorno?
  - (a) sim, vale a soma com sinal;
  - (b) só valores do mesmo sentido.

  **Recomendo (a).** Pela mesma regra, uma linha que o banco lançou e estornou no dia seguinte pode ser conciliada em par.
- **Q-30 Funrural segurado por mês fechado, depois da reabertura.** Uma compra cuja competência ficou "Mês fechado" é corrigida:
  - (a) só quando o dono roda o recálculo, como diz a regra de hoje;
  - (b) sozinha, assim que o mês é reaberto.

  **Recomendo (a).** O dono reabre para lançar a nota atrasada e só depois recalcula, com tudo no lugar.
- **Q-D2 (designer) Mudar "sem extrato" ou o primeiro mês depois.**
  - (a) só enquanto a conta não tem mês fechado;
  - (b) o "sem extrato" a qualquer momento, e só o primeiro mês fica fixo.

  **Recomendo (a).** É simples e não invalida um fechamento.
- **Q-D3 (designer) "Marcar como conferida"** uma linha que nunca vai casar: **Recomendo não fazer agora** e perguntar depois do uso real, já que Q-29 (a) cobre o caso do estorno do banco.

Not a question: the user's sample Sicredi OFX (AC-2, D5.3) is still needed before S1-A can close its identity test.
