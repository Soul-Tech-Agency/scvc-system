# ADR 0045: Bank reconciliation and period close (#129, slices 1, 2 and 2b)

**Status:** **proposed, Revision 14 (2026-12-21)**: removed accounts out of period close, user decision (R14); Revision 13 (2026-12-20): the S1-I rulings: port pool deferred to S2-I, K3 order, match remove kind, close refusal errors, retention job, statements export source, owner count (R13); Revision 12 (2026-12-20): the S1-E rulings: export CSVs, retention audit, batch failure, purge lock timeout, paged OFX source; D5.6 retention text corrected (R12); Revision 11 (2026-12-20): the S1-C2 rulings: bounded reopen keys, lock timeout of close/reopen/settings, deferred items, contract names (R11); Revision 10 (2026-12-20): R9.4's month range replaced by one company key, and the binding lock order for S2-A1's month closers (R10); Revision 9 (2026-12-19): the user reverses R8.3 (c) and (e); `month_closes` comes forward into S1-C1 (R9); Revision 8 (2026-12-19): the S1-C1 contract rulings and the intercompany refusal text (R8); Revision 7 (2026-12-19): the S1-B contract questions answered (R7); Revision 6 (2026-12-19): the text aligned with what S1-A built and approved (R6); Revision 5 (2026-12-16): contract gaps found by the frontend build closed in the fragment (R5); Revision 4 (2026-12-15): the Sicredi OFX sample folded into D5 (R4.1, R4.2) and every user question answered (R4.3); round 2 approved (QA [Security]) and approved with changes (DBA, Code Reviewer), text items folded in Revision 3; Revisions 1 to 3 kept as record. Software Architect (arch-close). Track **Full** (money, locks across five modules, an upload of personal data, owner-only actions). Reviews next: Database Architect (D4, D12), Code Reviewer, QA [Security] (D5, D9, D10).
**Spec:** `docs/product/features/period-close.md` (decisions 1 to 6 of 2026-12-10, Q-1..Q-20 of 2026-12-14, AC-1..AC-41). **Rules:** `backend/crates/finance/docs/period-close.md`; `crates/{fiscal,inventory,payroll}/docs/period-close.md`; `crates/weighing/docs/stock.md` ("A closed month"); `crates/farming/docs/applications.md`; `crates/finance/docs/withholdings.md` (`held_period_closed`); `crates/finance/docs/intercompany-payments.md`.
**Screens:** `frontend/docs/design/screens/finance/{reconciliation,period-close-months,period-close-month,period-close-dialogs,period-lock}.md`.
**Contract fragment:** `docs/adr/0045-period-close.openapi.yaml`.
**Builds on:** ADR 0022 (finance corrections, lock order C4), ADR 0025 (intercompany), ADR 0028 (withholding competence lock order), ADR 0032 D8 (the accepted harvest-closing race, which this ADR does **not** reuse), ADR 0008 Delta 1 (scale review queue, for the date-change row only).
**Answered by the user (2026-12-15):** Q-21, Q-22 (fech.), Q-23 (fech.), Q-24..Q-27, Q-28 (fech.)..Q-30 (fech.), Q-31..Q-35, Q-D2, Q-D3, all as recommended (R4.3). Revision 5 asks Q-36 (fech.), which blocks no slice (R5.3). Otherwise nothing is open with the user; the fuller Sicredi month and the CSV are awaited for fixtures and slice 3. Every decision below fits either answer; where an answer changes code, the switch is named.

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
- `month` must be a month that has already ended (in Brasília); the current or a future month answers `period_not_ended` (422, D9) with "O mês {MM/AAAA} ainda não terminou." (R6.1). The account must be live, of the company, and `with_statement`; otherwise `statement_not_expected` (422, "Esta conta está marcada como sem extrato.").
- (account, M) must not be closed: `period_closed`.

### D5.2 Parser (`finance::enterprise::statement::ofx`, pure, no I/O)

The libraries named below (`encoding_rs`, `quick-xml`, proptest) were not used: S1-A built its own reader and decoders. See R6.2.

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
  - **Text** is NFC-normalized, without control and `Cf`/`Zl`/`Zp` characters (the `OriginalName` cleaning), trimmed and cut to 255 characters. (Order superseded by R13.2.)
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
- **Export (AC-33)** carries the statements (`extratos.csv`), their lines with memos (`linhas_dos_extratos.csv`; the company's own bank data), the matches (`conciliacoes.csv`), the closes (`fechamentos_das_contas.csv`, `fechamentos_dos_meses.csv`, reasons included). The marks come with S2-A1 (R12.1).
  - The original files go in `financeiro/extratos/<statement_id>.ofx` through a **paged** source (`finance::export_statements_page`, one file per page, as `fiscal::export_company_page`), not in page 1: 60 months × 10 accounts × 2 MB would not fit in memory.
- **Retention job** `purge_expired_statements` (in `app`, daily, `System`):
  - it deletes statements with `retain_until < today` in batches of 100, in a loop, within a 60 s budget per run (R2.9 F6): the file, the lines, the matches and the exclusions. The closes keep their figures;
  - it uses no bypass and takes no period key (R2.4; `finance.period_lock_bypass` is dropped). Q-19 lets purges run in closed periods;
  - it writes one `ActionPerformed` `finance.bank_statement.purge` per statement, with no memo and no FITID (R12.2).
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
2. The account is live: a removed account answers 404, like any account that is not live, so removing an account freezes its closes (no close, no reopen; R14, user 2026-12-21). M has ended. The account has a `first_close_month` (otherwise `first_close_month_missing`, 422, "Escolha o primeiro mês a fechar desta conta."), and M ≥ it (otherwise `period_close_order`).
3. **Order (Q-7).** M is the account's first month, or (account, M−1) has a live close. Otherwise `period_close_order`, "Feche {mm/aaaa} desta conta antes.".
4. **Conditions, on current data, after the lock.**
   - `with_statement`: a statement exists, with a compared balance (ledger of M's last day, or typed); `reconcile(...)` has empty `missing_in_system` and `missing_in_statement`; and `difference == 0`.
   - `without_statement`: `counted_balance_cents` is present and equals the system balance (otherwise `counted_balance_differs`, 422, AC-12's text).
   - If not met: `period_not_reconciled` (422) with `differences` (n) or `difference_cents`.
5. Insert `account_period_closes` (the balances, the source, the statement and its `sha256`, `matched_lines`). Then D6.5, the month. Then `ActionPerformed` `finance.account_period.close` and `AccountPeriodClosed`.

- **Already closed:** 409 `period_already_closed` (a double click writes nothing).
- **Close again (AC-19):** the same path. The reopened row stays and a new row is inserted. The statement, the manual matches and the exclusions were never deleted by the reopen, so they are reused.

### D6.5 Required accounts and the month (AC-20, AC-38; Q-9, Q-23)

**Required for M:** the **live** accounts of the company with `opening_on ≤ M's last day`. A removed account is never required for any month, whatever movement it had, and appears on no period-close screen (R14, user 2026-12-21; it replaces the earlier rule that a removed account stayed required while it was removed after M's last day or had a live transaction in M).

**And** (Q-23): an account is also required when its `first_close_month` is null (it blocks, and the screen says "Escolha o primeiro mês…").

- Under (a): only when `first_close_month ≤ M`.
- Under (b): always. The settings route then refuses a `first_close_month` later than the company's earliest live month close (`first_close_month_after_company`, 422).

This is one predicate, `RequiredAccounts::for_month`, with tests for both answers behind a constant `ACCOUNT_REQUIRED_FROM_FIRST_MONTH: bool`.

- **The month closes by itself.** In the same transaction as an account close (still under the exclusive key): if every required account of M has a live close and M has no live `month_closes` row, insert it with `close_cause = last_account` and `closed_by` = the closer, then `MonthClosed` and the audit `finance.month_period.close`. This also covers AC-26 (closing an account again after a reopen).
- **"Fechar mês" (`POST /period-closes/months/{yyyy-MM}/close`, AC-38):**
  - it needs M without a live month close (otherwise 409 `period_already_closed`) and every required account closed;
  - otherwise `month_accounts_open` (422), with `open_accounts: [{id, name}]` (never a removed account, R14), the message "Ainda há contas abertas neste mês: {nomes}." (*proposed*);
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
- **Reversals (user, 2026-12-29, in place of the rest of this item):** each takes the date of the movement it undoes and is checked like any other movement. Before: they are dated now and are not checked, except the reversal of a purchase's transfer, which `finance`'s undo refuses (Q-11).
- **`weighing` (AC-24, Q-10b).**
  - A ticket whose request `inventory` refuses with `period_closed` becomes `Rejected` with `stock_rejection = period_closed`. That is the existing state machine and needs no new status.
  - It appears in the scale's review under "Mês fechado no financeiro" (*proposed*). Until ADR 0008 Delta 1's review queue exists, it appears in the tickets list filter `stock_rejection=period_closed` with the banner.
  - **As built (2026-12-26), in place of the next item:** no `MonthReopened` subscriber and no flag. `RepostDueTicketsUseCase` reads, every minute, the months of the tickets refused with `period_closed` and reposts those whose month is open now. With an event, a refusal recorded after the reopening would wait forever; the result is the same within a minute, and the tickets already waiting need no backfill.
  - **As built, R2.3:** the port has its own connections, 4 for the requests and 1 for the dispatcher; without one in 2 s a request answers 500, not 503, nothing is written, and the log names the month check.
  - **The scale's automatic undo (user, 2026-12-26):** in a closed month it does nothing, and the ticket goes to review (`crates/weighing/docs/scale-removals.md`).
  - **As built (2026-12-27), in place of the backstop above for `PurchaseRegistered`, `InputPurchaseRegistered` and `HarvestClosed`:** `finance` publishes them in the transaction that holds the month's key and checks it, so inventory writes them without asking again (`AcceptedByFinance`). Refusing them after a close that came between the two would undo, or lose, what was accepted with the month open. Every other movement is still checked under the key.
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
  - It runs from the current month back to the oldest of: the oldest month any **live** account may close (the earliest `first_close_month` among them, else the earliest `opening_on`) and the oldest month with a live month close, in the year asked. A closed month stays listed after its account is removed (R14).
  - It holds at most 12 rows, so it has no paging.
  - `state` is `reopened` when the newest close row of M is reopened.
- `GET /period-closes/months/{yyyy-MM}` (same callers).
  - Its fields: `month`, `state`, `changed_after_close`, `marks`, `locks: { stock }`, `closed_at`, `closed_by_name`.
  - `accounts[]` (live accounts only, R14): `account {id, name, kind, removed}` (`removed` is kept in the contract but unused: always `false`, since a removed account is never listed), `statement_mode`, `required`, `first_close_month`, `state` (`open`/`reconciled`/`closed`/`reopened`), `statement {uploaded_at, uploaded_by_name} | null`, `difference_cents | null`, `last_closed_month`.
  - `history[]`: `kind`, `at`, `by_name`, `reason`. The reason is omitted for the assistant. A removed account's closes and reopens are skipped (R14); the month closes stay.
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

## Revision 2 (2026-12-15): round 1 reviews

**Inputs:** Database Architect (approved with changes, items 1 to 16), QA [Security] (approve with changes, F1 to F13 and parser notes), Code Reviewer (changes requested, CR-1 to CR-18), all on 851d4241. **This section wins over D1 to D13 wherever they differ.** The earlier text stays as the record of Revision 1.

### R2.1 A closed balance never moves (DBA-1, CR-1, CR-5)

**Problem.** A write dated before (account, M) changes M's closing balance and every later one even when M itself is not touched. Two cases:

- a write in a month earlier than M: an open month before `first_close_month`;
- an `opening_balance` change racing the close.

**Rule.**
- **The closed horizon.** An account is locked for **every date up to the end of its last live closed month**. The trigger and the unit of work probe `EXISTS (… WHERE account_id = $1 AND month >= date_trunc('month', $2) AND reopened_at IS NULL)`, using the partial index `account_period_closes (account_id, month) WHERE reopened_at IS NULL`.
- Q-7 makes live closes contiguous: a reopen cascades to the later months. So the only open months under the horizon are the months **before `first_close_month`**, and whether they lock is **Q-31** for the user.
  - With the recommended answer (lock them), the probe above is the whole rule.
  - With the other answer, the probe becomes `month >= greatest(date_trunc('month', $2), first_close_month)`. The close then also stores `opening_at_first_month` and refuses a later close whose earlier figures moved, with `period_not_reconciled`.
- **Row lock for the account.**
  - Close and reopen take, after the period key, `SELECT … FROM finance.accounts WHERE id = $1 FOR NO KEY UPDATE`.
  - Every write that inserts, moves or removes a transaction already locks its account `FOR SHARE` (`docs/integration.md`); `FOR SHARE` conflicts with `FOR NO KEY UPDATE`. The trigger now takes that `FOR SHARE` itself **before** its probe, so the probe is race-free whatever the month: the period key covers the same month, and the row lock covers an earlier month.
  - `opening_balance`/`opening_on` updates take `FOR UPDATE` and conflict too.
- **`PeriodTouch { company_id, month, account_id: Option<Uuid> }`** replaces `(company_id, month)` in `Changes.periods` (CR-5). With an `account_id`, the unit of work checks the horizon; without one, the month close.
- **The `finance.accounts` trigger** takes the period key of `opening_on`'s month (old and new) and then probes. This covers a new account with `opening_on` in M created while M is closing (CR-5).
- **Information for the PO, not a change.** A month reopened alone (D7.1) lets stock (slice 2b) and Funrural change in that month, and with them the cumulative positions shown for later closed months (stock balance on a date, Funrural to date). Later months' own movements stay locked. The PO may want a line about this on the "Reabrir mês" dialog.

### R2.2 Statement replace order (DBA-2)

The order in one transaction:

1. period key and probe (R2.6);
2. statement row `FOR UPDATE` (version);
3. insert the new file;
4. insert the new lines;
5. re-point the kept rows of `statement_match_lines` and `statement_auto_exclusions` to the new line ids;
6. delete the matches left without a line (orphans) and their transaction rows;
7. `UPDATE bank_statements SET file_id = new, …`;
8. delete the old lines;
9. delete the old file.

No step deletes a row that a kept match still references. A repository test replaces a statement that has one kept and one dropped match, and checks both outcomes and the `dropped_matches` answer.

### R2.3 The port does not starve the pool (DBA-3, CR-9)

(Timing superseded by R13.1: built in S2-I, not S1-I.)

- `app` builds `FinanceClosedPeriods` on a **dedicated small pool**: at most 4 connections, `acquire_timeout` 2 s, `min_connections` 0.
- An acquire timeout is `UseCaseError::Unavailable`: 503 on a request, and a retry by the outbox for an event.
- The main pool never waits on itself.
- `DATABASE_MAX_CONNECTIONS`'s documented minimum is unchanged; the extra 4 go in `app/docs/startup.md`.
- **Load test (S2-I):** N concurrent guarded writes, with N greater than the main pool size, finish or answer 503. None hangs.

### R2.4 The purge bypass (DBA-4, Security F3)

- It **reuses the payroll pattern** (`backend/docs/production-data.md`): a single function, `authorize_purge` in `crates/finance/src/infra/database/company_data_repository.rs` (next to `PURGE_ORDER`), shared with ADR 0042 R2 and ADR 0043 (R3.4), in the company purge only. Inside the purge's transaction it runs `set_config('finance.purging_company', '<company_id>:' || txid_current(), true)`.
- Every guard trigger checks that value first (company **and** current transaction id), so it cannot leak to another transaction or company.
- `finance.period_lock_bypass` (D3) is dropped.
- **The retention job and a partner's LGPD purge use no bypass.**
  - The retention job touches only statement tables, and those have no transaction trigger. They take no period key either: Q-19 lets purges run in closed periods. The close keeps its figures.
  - The partner purge does not delete finance transactions.
- **`PURGE_ORDER`** (`company_data_repository.rs`) gains every new table **before** `transactions`:
  - `statement_auto_exclusions`, `statement_match_transactions`, `statement_match_lines`, `statement_matches`, `bank_statement_lines`, `bank_statements`, `bank_statement_files`;
  - `month_close_marks`, `month_closes`, `account_period_closes`, `account_close_settings`.
  - A test asserts the order and that a purge of a company with closes succeeds.
- **Grep test (F3), an allowlist scoped to `crates/finance/src/`** (R3.4): `set_config('finance.` appears only in `company_data_repository.rs` (`finance.purging_company`) and in ADR 0043's merge handler (`finance.merging_partners`). `DISABLE TRIGGER` and `session_replication_role` appear nowhere.
- **Trigger functions** are `SECURITY INVOKER`, `VOLATILE`, `SET search_path = pg_catalog, finance`. The runtime role is not a superuser (already true; restated in `production-data.md`).
- **Stated limit.** The triggers guard against **forgotten application code**, not against hostile SQL run by the database role itself.

### R2.5 Closes are append-only in the database (DBA-5)

Guard triggers on `account_period_closes`, `month_closes` and `month_close_marks` (the marks refuse **every** `UPDATE`, R3.5):

- `BEFORE UPDATE`: allowed only when every column except the four reopen fields is unchanged, and those go from all NULL to all set, once.
- `BEFORE DELETE`: allowed only under `finance.purging_company` for the row's company.
- `BEFORE TRUNCATE`: refused.

They raise SQLSTATE `SC002`, which the unit of work maps to a 500 with an `error` log: this is a programming error, not a user error.

### R2.6 Statement-side writes are locked too (DBA-6, Security F4, CR-5)

These writes take `share_periods` on (company, M) and the horizon probe of (account, M), and answer `period_closed` when it is closed:

- first upload and replace;
- typed balance;
- manual match;
- undo;
- exclusion;
- the D6.2 invalidation.

The D6.2 invalidation runs inside a transaction write, which is already guarded. The writer catalog in `crates/finance/docs/period-close.md` lists all of them, and each one has a refusal test.

### R2.7 Trigger mechanics (DBA-7, CR-6, CR-10)

- **`finance.period_key(company_id uuid, month date) RETURNS text`**, `STABLE` (R3.5: `to_char` and the `uuid` cast are not immutable), `SQL`: `'period:' || company_id::text || ':' || to_char(month, 'YYYY-MM')`. A test checks that it equals the kernel's Rust `period_key` for sample values, including the turn of a year.
- **Trigger names** are deterministic and distinct from ADR 0043's freeze triggers on `transactions`:
  - `transactions_period_guard` (`BEFORE INSERT OR UPDATE OF … OR DELETE`);
  - `transactions_period_guard_truncate` (`BEFORE TRUNCATE`, refuses);
  - `accounts_period_guard`;
  - `<table>_append_only` (R2.5).

  All of them only refuse, so their order among BEFORE triggers does not matter.
- **UPDATE columns (CR-6).** `account_id`, `direction`, `amount`, `occurred_on`, `deleted_at`, `category_id`, `planting_id`, `origin`, `origin_id`, `company_id`, each with `WHEN (OLD.x IS DISTINCT FROM NEW.x …)`. `description` stays out.
  - A title's `planting_id` change (it reaches the transaction only through the title) is **Q-34**.
- **Lock timeout (CR-10).** `share_periods`/`hold_periods` read `current_setting('lock_timeout')`, run `set_config('lock_timeout', '5s', true)`, take the keys, then restore the earlier value with `set_config(…, true)`. So the rest of the transaction keeps its own timeout (ADR 0015's 10 s, for example).

### R2.8 DBA items 8 to 16

| Item | Change |
|---|---|
| 8 reopen race | The account reopen reads the set, locks it, re-reads it. If the re-read set differs, it answers 409 `conflict` and writes nothing. CR-11 also bounds the set: the keys locked are **every month from M to the current month** of the company (at most ~60), sorted, so no later close can slip in |
| 9 settings race | `PATCH /accounts/{id}/close-settings` locks the account row `FOR NO KEY UPDATE`, then checks for live closes and statements |
| 10 keys | Composite foreign keys `(company_id, id)` on every new child table: lines→statements, statements→files, matches→statements, junctions→matches/lines, closes→accounts, marks→month_closes. Only the **new** parent tables get unique `(company_id, id)`; `finance.accounts` already has `UNIQUE (id, company_id)` and gets no second key (R3.5). Plus index `statement_auto_exclusions (statement_id)` |
| 11 checks | `octet_length(sha256) = 32`; `month = date_trunc('month', month)::date` on every `month`/`first_close_month`; `period_start <= period_end`; `size_bytes BETWEEN 1 AND 2097152`; `char_length(fitid) <= 255`, `char_length(memo) <= 255`; reasons `char_length BETWEEN 10 AND 200`; every money column `BIGINT` |
| 12 indexes | `bank_statements (retain_until)`; unique `bank_statements (file_id)`; `statement_matches (statement_id)`; `statement_match_lines (match_id)`, `statement_match_transactions (match_id)`; `statement_auto_exclusions (transaction_id)`; **non-partial** `month_closes (company_id, month)` for the history, plus the partial unique; partial `account_period_closes (account_id, month) WHERE reopened_at IS NULL` (already unique) serves the horizon probe |
| 13 purge order | explicit in R2.4, with a test |
| 14 `held_period_closed` | the `CHECK` widening is `ADD CONSTRAINT … NOT VALID`, then `VALIDATE CONSTRAINT` in a separate migration |
| 15 weighing | `crates/weighing/docs/stock.md`: cancel the drop of `repost_due`, add the new writer (the `MonthReopened` subscriber) and the audit cause `period_reopened` (R2.12, R3.3); a partial index `ticket_stock (ticket_id) WHERE stock_status = 'rejected' AND stock_rejection = 'period_closed'` built `CONCURRENTLY` in its own no-transaction migration, with the `indisvalid` check note |
| 16 notes | `lock_timeout` (R2.7). `bank_statement_files.content` is TOASTed. Set `toast_tuple_target` default and `autovacuum_vacuum_scale_factor = 0.05` on `bank_statement_files` and `bank_statement_lines`, because replaces and retention leave dead tuples |

### R2.9 Security F1, F2, F5 to F13

| Finding | Change |
|---|---|
| F1 | **The reconciliation read, match and undo** also require `transaction:read` **and** `account:read` (the system side shows lançamentos and balances). An owner passes. **The upload answer** carries the full `Reconciliation` only to a caller with both; otherwise only `replaced`, `lines_read`, `auto_matched`, `dropped_matches`. **`statement_wrong_account`** names the account's bank, branch and number only to a caller with `account:read`; otherwise "O extrato é de outra conta." |
| F2 | Matching buckets the lines and transactions by signed amount, then by date, and compares only within ±3 days. Each line lists at most 10 suggestions (`suggestions_truncated: true` beyond). If the candidate pairs exceed 50 000, the answer is 422 `reconciliation_too_large`. The month detail runs the same function in count-only mode (counts and difference, no lists). A per-company semaphore of 2 covers both GETs (reconciliation, month detail); a third concurrent request waits up to 5 s, then answers 503 |
| F5 | After normalization an empty `BANKID`, `BRANCHID` or `ACCTID` is refused (`statement_invalid`). Identity is tried as an **exact** digit match first; a check-digit variant is accepted only if **exactly one** live account of the company matches it. `with_statement` is allowed only for accounts with bank details (`bank`); `cash` and `card` are always `without_statement` |
| F6 | `retain_until` uses the kernel's `retention::COUNTING` (`FromNextJanuaryFirst`, CTN art. 173 I): 1 January of the year after M, plus 5 years. This is **Q-25** again, now with that recommendation. The retention job deletes batches of 100 in a loop, within a 60 s budget per run |
| F7 | (Escaping restated in R6.4.) The reopen reason is validated: trimmed, 10 to 200 characters. Control characters, line breaks and the `Cf`/`Zl`/`Zp` categories are refused (422 `invalid`, "O motivo tem caracteres inválidos."). When rendered, the e-mail is HTML-escaped and the WhatsApp text uses the scale texts' cleaning. `weighing` never reads the reason. The WhatsApp carries the reason, as Q-14 decided. `origin/main` already has `lettre` 0.11.26 and `serde_json` 1.0.157: no bump; every S1 branch merges current `origin/main` before S1-N (R3.4) |
| F8 | An intercompany write maps **every** `PeriodClosed` (account horizon, month, either company) to `scope = intercompany` with `month` only. Both sides return the same body. Residual risk, recorded: from the refusal, a user of company A learns that some period of a linked company in that month is closed. Both companies have the same owner (ADR 0025), so this is accepted |
| F9 | `auth`: `KEY_FORBIDDEN_PERMISSION_PREFIXES` gains `bank_statement:`. Owner-only usecases call `actor.caller().require_user()?` **and** `actor.require_owner()?`, since `System` passes `is_owner`. Whether only an owner may grant `bank_statement:*` is **Q-32** (recommended: yes, through `OWNER_GRANTED_PERMISSIONS`) |
| F10 | The upload route joins `app`'s "Uploads at once" limiter (`app/docs/middleware.md` item 11, with `POST /invoices` and the payroll uploads). The parse runs in `tokio::task::spawn_blocking` |
| F11 | Every `line_id` resolves through `bank_statement_lines` joined to the statement, filtered by `company_id`, `account_id` and `month`. `transaction_ids` resolve in one query, filtered by company, account, `occurred_on` in M and live. A foreign id and a missing id answer the same 422 `invalid` ("Lançamento ou linha não encontrado neste mês."). A cross-company test covers it |
| F12 | `history[].reason` is omitted for the assistant **and** for integration keys |
| F13 | Partner name review (#91): a statement memo that matches a purged partner's name is listed with the label "Guarda obrigatória por lei", never anonymized; the legal basis (keeping bank records, CTN art. 173 I and 195) goes in `crates/finance/docs/period-close.md`. **Export:** memos are written as text through the kernel's CSV formula guard (`export::csv`, `FORMULA_STARTS`) |
| Parser | (Entities restated in R6.4; proptest replaced in R6.2.) A `<!DOCTYPE>`, or any entity except the 5 predefined ones, is `statement_invalid`. No serde mapping on XML: it is read as events. SGML depth is counted by open aggregate tags (`<STMTTRN>`…`</STMTTRN>`), and a leaf without a closing tag does not count. An amount that overflows `i64` cents is `statement_invalid` ("valor inválido na linha {n}"). The `cargo fuzz` and proptest runs are part of S1-A1's QA |

### R2.10 Payroll and fiscal writer catalogs (CR-2, CR-3, CR-4)

Each module's `docs/period-close.md` gets a **writer catalog**: every usecase, subscriber, job and import that writes a row with a governing date. Each entry states locked or not, and has a refusal test. An architecture test per module asserts that every repository write method of a guarded table takes a `PeriodTouch`. This is a compile-level pattern: the method's signature requires the guard argument.

**`payroll`:**
- `import/commit.rs` is guarded like a run: the key and the port for each competência in the import, refused per run.
- Guides (record, update, remove) and allocations (set, clear, snapshot) are **Q-33**, for the user.

**`fiscal`:**
- `hand_restore` and `received_xml` (attach of the XML of a received note): guarded on `issued_on`.
- Import confirm, import patch, and the zip import job: the key in **that** transaction, at the start, for all the months of its notes.
- `retry`/`check_processing` of an issued note: not guarded, since the issue date is today and a SEFAZ answer is never refused (D7.6).

### R2.11 Slices revised (CR-7)

| # | Slice | Depends on |
|---|---|---|
| S1-K | `[I]` kernel `period_lock` (with timeout restore), `ErrorDetail`, events, `KEY_FORBIDDEN_PERMISSION_PREFIXES` | ADR |
| S1-A1 | finance: OFX parser (pure), identity, fuzz and proptest | ADR |
| S1-A2 | finance: migrations (statement tables, settings, close tables, guard triggers of R2.5), storage, upload, replace (R2.2), typed balance | S1-A1 |
| S1-B | finance: `reconcile` (bucketed, caps), reconciliation read, match, undo, exclusions, D6.2 invalidation | S1-A2 |
| S1-C1 | finance: the lock: `PeriodTouch`, horizon, transaction and account triggers, `period_key` SQL, `authorize_purge`, purge order, writer catalog with refusal tests | S1-A2, S1-K |
| S1-C2 | finance: close settings, account close and reopen (account row lock, bounded keys, re-read 409) | S1-B, S1-C1 |
| S1-E | finance: `export_statements_page`, export CSVs, the retention usecase | S1-A2 |
| S1-N | notification: reopen notice (after merging current `origin/main`) | S1-K |
| S1-I | `[I]` app: router, body limit, uploads limiter, retention job, dedicated port pool (prepared) (superseded by R13.1), `openapi.json`, `assistant-operations.txt` | S1-A1..S1-N approved |
| S2-A1 | finance: month close, "Fechar mês", month reopen, required accounts (R2.13), `find_closed_months`, month reads | S1-I |
| S2-A2 | finance: Funrural guards and `held_period_closed` (NOT VALID, VALIDATE) | S2-A1 |
| S2-A3 | finance: intercompany B side (F8), SEFAZ mark subscriber | S2-A1 |
| S2-A4 | finance: offset hook (needs #126 merged) and barter (Q-22) | S2-A1, #126 |
| S2-B / S2-C | fiscal / payroll guards with their writer catalogs (R2.10) | S2-K |
| S2-I | `[I]` adapters on the dedicated pool, load test (R2.3), full validation | S2-A*, S2-B, S2-C, S2-N approved |
| S2b-A, S2b-B, S2b-C, S2b-I | as D12, with R2.12 for weighing | S2-I |

Frontend slices are unchanged, plus the field names in R2.14.

### R2.12 Weighing (CR-8)

- **`Rejected` with `period_closed` plus a tickets filter is a temporary stand-in** for AC-24's "scale review", until ADR 0008 Delta 1's queue exists. Then the review lists these tickets under their reason. This is **Q-35** for the user and PO.
- **The flag.** The `MonthReopened` subscriber sets `repost_due` with a new column, `repost_cause = 'period_reopened'`: text, nullable, `CHECK` in (`negative_balance_rollout`, `period_reopened`).
- **The job** reposts with `ActionPerformed` `weighing.ticket.repost`, `after.cause = period_reopened` (one name for the column and the audit, R3.3).
- **Before reposting, the job reads `ClosedPeriods`.** If the month is closed again, it clears the flag and leaves the ticket `Rejected`/`period_closed`, so it waits for the next reopen and never loops.
- `crates/weighing/docs/stock.md` is updated in S2b-B.

### R2.13 Required accounts, stated once (CR-16, CR-17)

```
required(A, M) :=
     A.opening_on <= last_day(M)
 AND ( A.deleted_at IS NULL
       OR (A.deleted_at AT TIME ZONE 'America/Sao_Paulo')::date > last_day(M)
       OR EXISTS live transaction of A with occurred_on in M )
 AND ( A.first_close_month IS NULL                      -- not chosen: blocks
       OR NOT ACCOUNT_REQUIRED_FROM_FIRST_MONTH         -- Q-23 (b): always
       OR A.first_close_month <= M )                    -- Q-23 (a)
```

`first_close_month` is the settings row's value, NULL without a row.

**Amended by R14 (user, 2026-12-21):** the `deleted_at` branch above is superseded. The period-close reads and writes pass only live accounts (`deleted_at IS NULL`), so a removed account is never required. The predicate keeps its removal fields for its own tests only.

**Above 20 `with_statement` accounts**, the month detail still gives each account its stored `closed`/`reopened` state; only `reconciled` versus `open` and `difference_cents` become unknown (`null`).

### R2.14 Contract corrections (CR-12, CR-13, CR-14, CR-18)

- **CR-12.**
  - An upload for a month not ended answers `period_not_ended`, not `statement_invalid`.
  - `dropped_matches` is a success field of the 200 answer, never an error.
- **CR-13.** Names for the designer's screen specs (the fragment wins):

  | Designer | Contract |
  |---|---|
  | `difference` | `difference_cents` |
  | `first_month` | `first_close_month` |
  | `statement_balance_cents` | `balance_cents` (`PUT …/balance`) |
  | `statement.uploaded_at` | the same, under `accounts[].statement` |

  The months list is not paged (12 rows per year), and the designer's pager is dropped.
- **CR-14.**
  - `finance_statement_match_remove` is `closed` with delete kind `physical`. An undo of an automatic match writes an exclusion; it is still listed as `physical`, the strictest kind. (Superseded by R13.3.)
  - The assistant is recognized by `actor.caller().assistant_connection_id().is_some()`, the marker the MCP gate already uses (ADR 0004).
- **CR-18 (optional), not taken.** Storing the matched pairs at close adds a table and copies data that cannot change while the period is closed. After a reopen the derived result is what the owner must see. The close keeps `matched_lines` and the statement's `sha256`.

### R2.15 Finding → change

| Finding | Where |
|---|---|
| DBA-1, CR-1 | R2.1, Q-31 |
| DBA-2 | R2.2 |
| DBA-3, CR-9 | R2.3 |
| DBA-4, CR-15, F3 | R2.4 |
| DBA-5 | R2.5 |
| DBA-6, F4, CR-5 | R2.6, R2.1 |
| DBA-7, CR-6, CR-10 | R2.7, Q-34 |
| DBA-8 to DBA-16, CR-11 | R2.8 |
| F1, F2, F5 to F13, parser notes | R2.9, Q-25, Q-32 |
| CR-2, CR-3, CR-4 | R2.10, Q-33 |
| CR-7 | R2.11 |
| CR-8 | R2.12, Q-35 |
| CR-16, CR-17 | R2.13 |
| CR-12, CR-13, CR-14, CR-18 | R2.14, fragment |

The fragment `0045-period-close.openapi.yaml` is updated for F1, F2, F5, F12, CR-12 and CR-13.

## Revision 3 (2026-12-15): round 2 text items

**Inputs:** round 2 on 243aec07. DBA approved with changes (A to E), QA [Security] approved (R-1 to R-3), Code Reviewer approved with changes (R-A to R-D). There is no further review round. The fixes that fit a line were made inline in Revision 2: R2.4, R2.5, R2.7, R2.8 items 10 and 15, R2.9 F7 and F9, R2.11 S1-N and S1-I, and R2.12. The rest follows.

### R3.1 Finance slices run in sequence (CR R-A)

**One finance instance** builds the finance slices one at a time, in this order:

```
S1-A1 → S1-A2 → S1-B → S1-C1 → S1-C2 → S1-E → S2-A1 → S2-A2 → S2-A3 → S2-A4
```

- S2-A4 also waits for #126 on `main`.
- A slice of another module runs in parallel when its own predecessors allow it: S1-K, S1-N, S2-B, S2-C, S2b-A and S2b-B.
- **S2-K and S2-N carry over unchanged from D12.** S2-K holds the events `MonthClosed`, `MonthReopened` and `MonthChangedAfterClose`, and `FiscalNoteChanged.number`. S2-N holds the month reopen and mark notices.

### R3.2 Restatement of D1's deadlock paragraph (CR R-B)

D1 said that a closer takes no row lock a writer holds. Since R2.1 that is no longer true: close and reopen take the account row `FOR NO KEY UPDATE` **after** the period key, and a writer holds that account row `FOR SHARE`.

A cycle is now possible. A writer holds the account row and waits for a late period key, while the closer holds that key and waits for the row. Postgres detects it, or `lock_timeout` ends it.

- On a close, a reopen or "Fechar mês", a deadlock (`40P01`) or a lock timeout (`55P03`) answers **409 `conflict`**. Nothing is written, and the owner tries again. The screen shows the generic conflict message and refetches.
- **The D13.2 race test gains case (iii).** A writer holds the account row `FOR SHARE` and asks for the period key late, while a close holds the key and asks for the row. Exactly one of the two gets 409 or `40P01`, the other commits, and the decision-6 invariant still holds.

### R3.3 Weighing repost cause (CR R-C, DBA D)

- **One name: `period_reopened`**, the same in the column and in the audit `after.cause`.
- **The column `weighing.ticket_stock.repost_cause`.**
  - It is added nullable, with no default.
  - Its `CHECK (repost_cause IN ('negative_balance_rollout', 'period_reopened'))` is added `NOT VALID`. A separate migration runs `VALIDATE CONSTRAINT`, because `ticket_stock` is large.
- **Rows already flagged.** A row with `repost_due` and a NULL `repost_cause` is read as `negative_balance_rollout`. `awaits_rollout_repost` (the rollout check) is updated to `repost_due AND coalesce(repost_cause, 'negative_balance_rollout') = 'negative_balance_rollout'`.
- **The job** clears `repost_cause` together with `repost_due`, in the same `UPDATE`.
- **Deriving the cause from `stock_rejection` instead of a column was considered and not taken.** A ticket reposted after a reopen can be refused again for another reason, and the audit must still name why it was flagged.

### R3.4 Purge setting and dependencies (Security R-1 to R-3, DBA A)

- **R-1.** The owner checks are written `actor.caller().require_user()?` and `actor.require_owner()?`; `require_user` is on `Caller`.
- **R-2 and DBA A: one place for the purge setting.**
  - The setting is made only by `authorize_purge` in `crates/finance/src/infra/database/company_data_repository.rs`, which ADR 0042 R2, ADR 0043 and this ADR all call.
  - The first of them to be built creates the function; the others reuse it.
  - The grep test is an allowlist scoped to `crates/finance/src/`, as written in R2.4.
- **R-3.** No `lettre` or `serde_json` bump. Every S1 branch merges current `origin/main` before S1-N.

### R3.5 Database items (DBA B, C, E)

- **B.** No second unique key on `finance.accounts`, since `UNIQUE (id, company_id)` exists. Unique `(company_id, id)` goes only on the new parent tables. A new index `statement_auto_exclusions (statement_id)` is added.
- **C.** `month_close_marks`' `BEFORE UPDATE` refuses every update: a mark has no reopen fields.
- **E.**
  - `finance.period_key` is declared `STABLE`.
  - In `accounts_period_guard`, the key is taken after the row's tuple lock. This order is accepted because the account usecases always take the key first, through `Changes.periods`, so the trigger's call is a re-entrant no-op.

### R3.6 Changes for the designer's screen specs (CR R-D)

These go to the designer, who owns `frontend/docs/design/`:

| File | Change |
|---|---|
| `period-close-month.md`, `period-close-months.md`, `reconciliation.md`, `period-close-dialogs.md` | the field names of R2.14: `difference` becomes `difference_cents`, `first_month` becomes `first_close_month`, `statement_balance_cents` becomes `balance_cents` (`PUT …/balance`); `accounts[].statement.uploaded_at` |
| `period-close-months.md` | no pager: the months list holds at most 12 rows per year (the year filter is enough) |
| `period-close-dialogs.md:110` | under Q-31 (a), the hint "Os meses antes deste ficam abertos e sem trava." is wrong. With (a), those months lock while the account has a closed month. Proposed text: "Os meses antes deste também ficam travados enquanto a conta tiver mês fechado. Feche os seguintes em ordem." (S). Under (b), the current text stays |
| `reconciliation.md` | the full page needs `transaction:read` and `account:read` besides the statement permissions (R2.9 F1); `suggestions_truncated` ("Mais de 10 sugestões") |
| `period-close-month.md` | a close or reopen may answer 409 `conflict` (R3.2): refetch and show the generic message |

## Revision 4 (2026-12-15): the Sicredi sample and the user's answers

**Inputs:**
- The user's Sicredi OFX sample and format notes: `docs/adr/0045-samples/` (`sicredi-2026-07-single-fee.ofx`, `README.md`).
- The user's answers of 2026-12-15 (`docs/delivery/questions-2026-12-15.md` §6; `docs/delivery/decisions.md`, "answers to questions-2026-12-15.md"): every recommendation accepted.

This is a text revision with no review round. Where it differs from D5, D5.2 to D5.4, or R2.9 F5 and Parser, R4.1 wins.

### R4.1 The Sicredi OFX format (amends D5)

What the sample shows, and the rule the parser follows for each point:

| Point | Sample | Rule |
|---|---|---|
| Header | OFX 1.02 SGML: `OFXHEADER:100`, `DATA:OFXSGML`, `VERSION:102`, `ENCODING:USASCII`, `CHARSET:1252`, `COMPRESSION:NONE`; LF line ends; a blank line before `<OFX>` | The header lines are `KEY:VALUE` up to the first blank line, with LF or CRLF. `OFXHEADER:100` and `DATA:OFXSGML` are required, and `VERSION` must be `1xx`. `COMPRESSION` other than `NONE` is refused. A file starting with `<?xml` is OFX 2.x (D5.2's XML path). Anything else is `statement_invalid`, "o arquivo não é um OFX" |
| Tags | every tag closed (`<CODE>0</CODE>`), although SGML allows open leaves | The SGML reader accepts both closed and open leaf tags with the same result. Aggregates (`<STMTTRN>`, `<BANKACCTFROM>`, `<LEDGERBAL>`…) must be closed. Depth counts aggregates only (R2.9 Parser) |
| Charset | `CHARSET:1252` with `ENCODING:USASCII` (bytes above 0x7F mean Windows-1252) | The accepted list: `CHARSET` `1252` or `ISO-8859-1` (both decoded as Windows-1252 with `encoding_rs::WINDOWS_1252`, the WHATWG superset); `ENCODING:UTF-8` with `CHARSET` `NONE` or `UTF-8` (strict UTF-8, where an invalid sequence is refused). Every other charset or encoding answers `statement_invalid`, "codificação não suportada ({charset})". The charset name in the message comes from a fixed list of known names, otherwise it reads "desconhecida", so file text is never echoed. Decoding produces UTF-8 before any tag is read |
| Dates | `DTPOSTED`, `DTSTART`, `DTEND`, `DTSERVER` as `20260727000000[-3:GMT]`; `DTASOF` `20260731000000` with no offset | The format is `YYYYMMDD[HHMMSS[.XXX]][ [±H[.MM][:NAME]] ]` (fractional hours: R6.3). **The business date is the date in Brasília** (America/Sao_Paulo). With an offset, the instant is converted to Brasília and its date taken; for `-3` this is the written date. **Without an offset, the digits are read as Brasília local time.** This departs from the OFX default of GMT, on purpose: Sicredi's `DTASOF` means the 31st, not the 30th at 21:00. An impossible date (`20260230`), or an offset outside −12..+14, is `statement_invalid`, "data inválida na linha {n}" |
| Period | `DTSTART 20260701000000[-3:GMT]`, `DTEND 20260731000000[-3:GMT]` | They are compared **by date**, so `DTEND` at 00:00 of M's last day covers M (D5.4). `DTEND` on the 30th of a 31-day month is `statement_incomplete_period` |
| Ledger balance | `BALAMT 437` (no decimals), `DTASOF` the month's last day | The balance used is the ledger balance (`ledger`) when `DTASOF`'s date (rule above) is M's last day (D5.4): R$ 437,00 for 07/2026 |
| Amounts | `BALAMT` `437`; `TRNAMT` `-47.00` (2 decimals, minus for debits) | One grammar for both: optional sign, digits, and optionally `.` or `,` followed by 1 or 2 digits. So `437` is 43 700 cents, `437.5` is 43 750, and `-47.00` is −4 700. Refused (`statement_invalid`, "valor inválido na linha {n}"): thousands separators (`1.234,56`), 3 or more decimals, no digits, overflow of the R$ 100 bilhões cap. **The sign comes from `TRNAMT`, never from `TRNTYPE`**, which is read and ignored. A zero `TRNAMT` is skipped and counted (D5.2) |
| `FITID`, `REFNUM` | equal (`90000000017`) | `FITID` is required (`statement_invalid`, "lançamento sem identificador na linha {n}") and is **the dedupe key**. Within one file, a second `STMTTRN` with the same `FITID`, date and amount is a duplicate: dropped and counted in `duplicates` of the upload answer. The same `FITID` with another date or amount is `statement_invalid`, "identificador repetido com outro valor na linha {n}". `REFNUM` is read and not stored. D5.5's kept-match key (`fitid`, `posted_on`, `amount`) is unchanged |
| `MEMO` | `CESTA DE RELACIONAMENTO-          ` (trailing spaces and a trailing hyphen) | **Stored as received** (amends D5.2's "trimmed"). Only the safety cleaning applies: control, `Cf`, `Zl` and `Zp` characters removed, NFC, cut to 255 characters. A derived **`memo_display`**, the trailing whitespace and hyphens removed and the leading whitespace trimmed (`CESTA DE RELACIONAMENTO`), is what the screens show and what every comparison by memo uses. Automatic matching (D6.2) does not compare memos; the comparisons by memo are slice 3's CSV line identity and slice 4's "Lançar" description. It is computed on read, not stored |
| Other fields | `CURDEF BRL`; `STATUS/CODE 0`; `ACCTTYPE CHECKING`; no `BRANCHID` | `CURDEF` other than `BRL` is `statement_invalid`, "o extrato não está em reais". A `STMTTRNRS/STATUS/CODE` other than `0` is `statement_invalid`, "o banco informou erro no arquivo". `ACCTTYPE` is not used |
| Account identity | `BANKID 748`; **no `BRANCHID`**; `ACCTID` 16 zeros (masked) | `BANKID` must equal `bank_code` (digits, leading zeros removed). **Without `BRANCHID`**, `ACCTID` is compared with the account's `number` and with `branch` + `number` concatenated (digits only, leading zeros removed on both sides), with and without the check digit. R2.9 F5 applies: exact match first, then a variant only when exactly one live account of the company matches. An `ACCTID` that is empty or all zeros after normalization is `statement_invalid`, so the masked sample itself is refused at upload. **To confirm** on the fuller month the user will send (not a question): whether Sicredi's 16 digits are cooperative + account; the rule above already accepts that shape |

### R4.2 Parser tests (S1-A1; the sample becomes a fixture)

S1-A1 copies `sicredi-2026-07-single-fee.ofx` into `crates/finance/tests/fixtures/ofx/` and builds the others from it, each a few bytes away. Every test runs on the pure parser, with no database.

| # | Test | Expected |
|---|---|---|
| P1 | the sample as is (parse only, identity not checked) | bank `748`; period 01/07/2026 to 31/07/2026; 1 line: 27/07/2026, −4 700 cents, `fitid` `90000000017`, `memo` stored with its 10 trailing spaces and hyphen, `memo_display` `CESTA DE RELACIONAMENTO`; ledger balance 43 700 cents as of 31/07/2026, used for 07/2026 |
| P2 | the sample at upload (identity checked) | `statement_invalid`: `ACCTID` all zeros |
| P3 | the sample with a synthetic `ACCTID` (e.g. `0000000101234567`) against accounts `{branch 0101, number 23456-7}`, `{number 1234567}`, `{number 34567}`, and two accounts that both match a variant | exact match passes; concatenation passes; a variant with exactly one match passes; a variant with two matches, and no match, give `statement_wrong_account` |
| P4 | a byte 0xC7 in a `MEMO` under `CHARSET:1252` | decoded `Ç`; stored as UTF-8 |
| P5 | `CHARSET:ISO-8859-1`; `ENCODING:UTF-8`+`CHARSET:NONE`; `CHARSET:437`; invalid UTF-8 under `ENCODING:UTF-8` | pass, pass, refused, refused |
| P6 | the same file with open leaf tags; with CRLF line ends | the same result as P1 |
| P7 | dates `20260727`, `20260727000000`, `20260727000000.000[-3:GMT]`, `20260727020000[0:GMT]`, `20260728020000[0:GMT]`, `20260230000000`, `20260727000000[-15:GMT]` | 27/07, 27/07, 27/07, **26/07** (02:00 UTC is 23:00 of the 26th in Brasília), 27/07, refused, refused |
| P8 | `DTEND 20260730…` in 07/2026; no `DTSTART` | `statement_incomplete_period`; `statement_invalid` |
| P9 | `BALAMT` `437`, `437.5`, `437,50`, `-12`, `1.234,56`, `437.505`, `99999999999999` | 43 700; 43 750; 43 750; −1 200; refused; refused; refused (cap) |
| P10 | `TRNAMT` `0.00`; `TRNTYPE CREDIT` with `TRNAMT -47.00` | skipped and counted; −4 700 (the sign from `TRNAMT`) |
| P11 | two `STMTTRN` with the same `FITID`, date and amount; the same `FITID` with another amount; no `FITID` | one line stored and `duplicates: 1`; refused; refused |
| P12 | `MEMO` of 300 characters; with a U+202E and a U+0007 | stored cut to 255; both characters removed |
| P13 | no `LEDGERBAL`; `DTASOF` of 30/07 | `ledger_balance` null; typed balance needed (D5.4) |
| P14 | `CURDEF USD`; `STATUS/CODE 2000` in `STMTTRNRS`; `COMPRESSION:Z` | refused, each with its message |
| P15 | 5 000 and 5 001 `STMTTRN`; a value of 1 025 bytes; aggregate depth 33; a `<!DOCTYPE` in an OFX 2.x file | pass, then refused at each limit (D5.2, R2.9 Parser) |
| P16 | every refusal message above | contains no memo, `FITID`, `ACCTID` or amount from the file, only the line number |
| P17 | the fuzz target and the proptest over arbitrary bytes, seeded with P1 and P6 | never panics; never allocates beyond the input's bound |

The account-digit test (AC-2) uses synthetic numbers only (P3). When the fuller month and the CSV arrive, they become further fixtures, with no rule change unless they show a new shape.

### R4.3 The user's answers (2026-12-15) and what each one fixes

Every question below is **answered**. The codes repeated in other features carry the suffix "(fech.)", as the user asked.

| Question | Answer | What it fixes in this ADR |
|---|---|---|
| Q-21 | release the month close before the stock lock, with the notice "Neste mês o estoque ainda não fica travado." | slice 2 ships with `STOCK_LOCK_ACTIVE = false` (D7.7); slice 2b flips it and applies to the months already closed |
| Q-22 (fech.) | free in a closed month: titles without settlement, contracts, fixations, cancellations without settlement; the barter offset locks | D3's "not locked" list as written; S2-A4 adds `check_month` on the sale's month to the barter offset's create and reversal (D7.5) |
| Q-23 (fech.) | an account is not required before its first month | `ACCOUNT_REQUIRED_FROM_FIRST_MONTH = true` (R2.13); `first_close_month_after_company` is not built |
| Q-24 | allow the accountant's PDF in a closed month | no guard on `POST /payroll/runs/{id}/documents` or its remove (D7.4) |
| Q-25 | 5 years from 1 January of the following year (the tax rule) | `retain_until` uses `retention::COUNTING` (R2.9 F6) |
| Q-26 | the mark clears on reopen and close again, and stays in the history | `changed_after_close` means the live close has a mark (D7.6 (a)) |
| Q-27 | statements kept as received until the end of the period; listed in the name review as "Guarda obrigatória por lei" | R2.9 F13 as written; no memo search on a partner's purge |
| Q-28 (fech.) | "Reabrir mês" reopens only that month | D7.1 as written |
| Q-29 (fech.) | a manual match sums signed values | D6.2 signed totals; no same-direction check |
| Q-30 (fech.) | Funrural held by a closed month is fixed when the owner runs the recompute | D7.2 as written; no automatic recompute on `MonthReopened` |
| Q-31 | closing a month also locks the account's earlier months | R2.1's horizon probe (`month >= date_trunc('month', $2)`) as written; the (b) alternative is not built; the R3.6 hint text replaces `period-close-dialogs.md:110` |
| Q-32 | only the owner grants "Enviar extrato" and "Conciliar extrato" | S1-K adds `bank_statement:create` and `bank_statement:reconcile` to `OWNER_GRANTED_PERMISSIONS` (besides `KEY_FORBIDDEN_PERMISSION_PREFIXES`, R2.9 F9) |
| Q-33 | payroll guides and allocations lock with the closed month | S2-C guards the guides (record, update, remove) and the allocations (set, clear, snapshot) of competência M, with the import (R2.10), and lists them in the payroll writer catalog |
| Q-34 | changing the talhão of a paid title in a closed month is locked | a title's `planting_id` change is refused while a live settlement's transaction is under a closed horizon: the same usecase check as `category_id` (D3), in S1-C1, with a refusal test |
| Q-35 | provisional: `Rejected`/`period_closed` with a filter, reposted alone on reopen | R2.12 and R3.3 as written, until ADR 0008 Delta 1's review queue |
| Q-D2 | "sem extrato" and the first month change only while the account has no closed month | D8 and the fragment as written; the (b) alternative is not built |
| Q-D3 | "Marcar como conferida" later | not built; out of this ADR |
| Data | the Sicredi OFX sample | received; R4.1, R4.2. The fuller month and the CSV will follow (slice 3) |

**For the PO:** the module docs' "Pending" items that these answers resolve need the decided rules written in, and then removing from "Pending". These are in `crates/finance/docs/period-close.md` (Q-22 (fech.), Q-23 (fech.), Q-25, Q-26, the digit comparison), `crates/payroll/docs/period-close.md` (Q-24, Q-33) and `crates/finance/CLAUDE.md` (Pending). The PO owns those edits.

## Revision 5 (2026-12-16): contract gaps from the frontend build

**Input:** the frontend build of the #129 screens against the fragment (`agent/fe-close` 592b6bc2), which stitched or guessed what the reads did not carry. This is a contract revision with no review round: it adds fields to read answers and fixes one status. **The fragment wins over D5 to D9 and R2.14 wherever they differ**, and is now version 0.2.0.

### R5.1 What the reads carry (no stitching from other calls)

| Gap | Change in the fragment | Why it is the server's |
|---|---|---|
| R4.1 was not in the fragment | `StatementUploadResponse.duplicates` (integer, 0 when none). `StatementLine.memo_display` beside `memo` | R4.1 already decided both; `memo` stays as received, `memo_display` is computed on read and is what the screens show |
| `dropped_matches` had no date | each item gains `posted_on`: the earliest `posted_on` of the match's lines (the only one for a 1-line match) | the replace deletes the old lines, so the client cannot look them up afterwards. Dates and totals only, never a memo, so the counts-only caller (R2.9 F1) gets them too: they come from the file that caller sent |
| the month page's accounts had no balance, close or settings version | `accounts[]` gains `balances` (the `Reconciliation.balances` shape: `as_of`, `statement_cents`, `system_cents`, `difference_cents`), `close` (`LiveClose`: `id`, `closed_at`, `closed_by_name`; null unless closed), `close_settings_version`, `can_close` (the `Reconciliation.can_close` shape), and `reopen_preview` | the close dialog's summary needs the balances; the reopen dialog's "Fechada em {data} por {nome}" needs the live close (the history is not a reliable source: it is keyed by account name); the settings dialog needs the version for its 409 check; the row's disabled reasons ("Ainda há {n} diferenças.", "Feche {mm/aaaa} desta conta antes.") need the server's pre-check, which the client must not recompute |
| "Isto também reabre" was computed from the months list of every year | `reopen_preview: {account_months, company_months} \| null` on each closed account of the month page and on `Reconciliation`, the same shape as the account reopen's 200 answer | it is exactly D7.1's set: the account's live closes from M on, and the live month closes among them (a month that required the account and is closed has the account closed, so no other month can reopen). One indexed range query |
| no owner count for the "single owner" line | `owner_count` (integer ≥ 1) on `MonthDetail` and on `Reconciliation` | the reopen dialogs open from both pages; `GET /members` needs a permission the owner has but the page should not depend on. A count, no names, so it is not personal data |

- **Cost.** `balances.system_cents` is the `balance_after` read the reconciliation already does; `statement_cents` is stored; both are given **above the 20-account cap** too. Only `can_close` (and `difference_cents`, as before) is null above the cap, because it needs the reconciliation's counts.
- **`can_close` for `without_statement`.** The counted balance is typed at the close, so it is not part of the pre-check: `ok` true means every other condition (order, first month, ended, not closed) passes. This holds in both reads.
- **`AccountPeriodClose.month_closed` in a read** (`Reconciliation.close`) means the month's live close has cause `last_account` and the same `closed_at` (one transaction).
- **Not added:** a per-account "who uploaded" beyond `statement.uploaded_by_name`, and the counted balance on the month page (it is typed on the account's page, not on the month page).

### R5.2 A repeated account reopen answers 409 `period_not_closed`

D7.1 and D9 stand: reopening an (account, M) that is already reopened, or was never closed, answers **409 `period_not_closed`** and writes nothing. **404 `not_found`** is only for an account that is not the company's. The reason: the resource (the account and its month) exists; the request conflicts with its state, which is 409 in `docs/http.md`, like `period_already_closed` for a repeated close. The screen tells it apart from 409 `conflict` (R3.2) by `error.code`: `period_not_closed` shows the info toast "Essa conta já tinha sido reaberta." and refetches; `conflict` keeps the dialog open. "Reabrir mês" follows the same rule.

### R5.3 Who opens the close screens

The month reads (`finance_period_months`, `finance_period_month`) stay **owner or `account:read`** (and the assistant), as AC-29 says. They now carry balances and differences, which are account data; `bank_statement:*` alone does not grant them, the way R2.9 F1 keeps the reconciliation behind `account:read`.

So the screens follow the API: the "Fechamento" menu entry, the months list and the month page open for the owner or `account:read`; `bank_statement:create` and `bank_statement:reconcile` add the actions on those pages, never the page itself. A member with "Enviar extrato" and without `account:read` cannot reach the upload from the screens; the owner grants `account:read` too. This is **Q-36 (fech.)** for the user, with this as the recommendation, because it changes who sees the screen the designer drew. The contract does not wait for the answer: under the other answer the month reads gain a reduced view for `bank_statement:*` callers (balances, differences, `can_close` and `reopen_preview` null, history reasons null), with no schema change, because those fields are already nullable or would become so.

### R5.4 Required fields

Every field that is always present is in `required`, nullable ones included (sent as `null`, as `backend/openapi.json` does for `Option` fields). Only `ErrorDetailAdditions` has no required field: each is present only with the codes that use it.

### R5.5 Changes for the designer's screen specs

| File | Change |
|---|---|
| `reconciliation.md:62` | "The memo shown in the lists is the trimmed form the system stores (spaces at the ends removed), not the raw text of the file" becomes: "The memo shown in the lists is `memo_display`: the memo without the spaces and hyphens at its end and the spaces at its start. The system stores the memo as the bank sent it (`memo`) (ADR 0045 R4.1)." |
| `reconciliation.md` (state "Statement with a matched line…") | the list shows each dropped match's `posted_on` and `total_cents` |
| `period-close-dialogs.md:246` | "404 where it was already reopened" becomes "409 `period_not_closed` where it was already reopened or never closed"; the same for "Reabrir mês" |
| `period-close-dialogs.md` (dialogs 2, 3, 5) | the summary line reads `balances` of the account row (or of the reconciliation); "Fechada em … por …" reads `close`; "Isto também reabre" reads `reopen_preview`; the one-owner line reads `owner_count` |
| `period-close-month.md` | the row's disabled reasons come from `accounts[].can_close`; "Configurar fechamento" sends `close_settings_version` from the row |
| `period-close-months.md`, `period-close-month.md` | **Permission to open:** owner or `account:read` (R5.3, pending Q-36 (fech.)); `bank_statement:*` only adds the actions |

## Revision 6 (2026-12-19): the text aligned with S1-A

**Input:** S1-A as built and approved (`agent/ofx129` 5aa476a7, review round with QA, Code Reviewer, DBA and QA [Security]). Its notes are in `backend/crates/finance/docs/period-close.md`, "Reading the OFX (slice 1, S1-A)", on that branch. This is a text revision with no review round. It records where the code departs from the text above. The earlier text stays as written; where it differs, R6 wins.

### R6.1 An unended month is `period_not_ended`

D5.1 said `statement_invalid`, "o mês ainda não terminou". D9 and R2.14 say `period_not_ended`, and the code follows them: 422 `period_not_ended`, "O mês {MM/AAAA} ainda não terminou.". D5.1 is corrected in place. Nothing else changes.

### R6.2 In-house reader instead of `quick-xml`, `encoding_rs` and proptest (recorded deviation)

D5.2, R2.9 Parser, R4.1 Charset, R4.2 P17 and the slice tables name `quick-xml`, `encoding_rs` and proptest. S1-A adds none of them:

- **Reader.** `enterprise::statement::ofx` has its own SGML and XML tokenizer. XML is read as events, with no DTD and no entity expansion, as D5.2 asks. A `<!DOCTYPE>` and any other `<!…>` declaration are refused; comments and processing instructions are skipped. In SGML, an element is an aggregate only when its name is in the reader's list of OFX aggregates; any other element with no value is an empty leaf.
- **Decoders.** Windows-1252 (also used for `ISO-8859-1`, as R4.1 says) is a 32-entry table over Latin-1, which gives the same result as `encoding_rs::WINDOWS_1252`. UTF-8 is decoded strictly. The accepted list and the messages of R4.1 are unchanged.
- **P17.** In place of proptest, a deterministic in-crate mutator (a seeded xorshift generator) makes arbitrary bytes, byte flips, deletions, insertions of markup bytes, truncations and duplicated slices, seeded with the sample and its open-leaf and CRLF forms. The `cargo fuzz` target is kept (`crates/finance/fuzz`). The goal of P17 is the same: never a panic, never an allocation beyond the input's bound.

Reason: fewer dependencies on an input parser that faces uploads, and every limit of D5.2 is enforced in one place. The limits, errors and tests P1 to P16 are unchanged.

### R6.3 Fractional-hour offsets are refused

R4.1 writes the offset as `[±H[.MM]]` and reads `.MM` as minutes. The OFX spec writes fractional hours (`[+5.5:IST]`). The code reads `±H` or `±H.MM` with exactly two digits taken as minutes, within −12..+14 hours. Any other fraction is refused as "data inválida na linha {n}", so `[+5.5:IST]` is refused. A two-digit fraction is read as minutes, so a spec-style `+5.50` would read as 5:50, not 5:30. Neither case occurs in BRT files (`[-3:GMT]`, no fraction), so this is harmless for the banks in scope. A bank with a fractional offset would need a change here.

### R6.4 Entities and escaping, stated precisely

- **Entities in the OFX (R2.9 Parser).** Accepted and decoded: the 5 predefined entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`) and numeric character references, decimal or hex (`&#231;` and `&#xE7;` are both "ç"). No other entity is accepted. In XML, any other `&` (an unknown entity or a bare `&`) is `statement_invalid`. In SGML, where a bare `&` may appear in bank text, an unknown or bare `&` is kept as a literal `&`. A decoded character then goes through the same cleaning as any other text (control, `Cf`, `Zl`, `Zp` removed, NFC).
- **E-mail (R2.9 F7).** S1-A has no reopen and no e-mail code. The notification module's SMTP gateway sends `text/plain` UTF-8 only, so the reason is sent as text and nothing is HTML-escaped; the reason's validation already refuses line breaks and control characters, so it cannot add a header or a line. If an HTML part is ever added, the slice that adds it escapes `&`, `<`, `>`, `"` and `'` in every user text it interpolates (the reason, account and user names), at render time in that gateway. The WhatsApp rule of F7 is unchanged.

## Revision 7 (2026-12-19): the S1-B contract questions

**Input:** S1-B as built (`agent/s1b129` ac74e02e) and its notes in `backend/crates/finance/docs/period-close.md`, "How it is built (slice 1, S1-B)". The dev's questions are where the fragment or this text say nothing, or say something different from the code. This is a contract revision with no review round. Every change is additive. Where R7 differs from the text above or from the fragment, R7 wins. The fragment (`0045-period-close.openapi.yaml`) carries R7 from version 0.3.0 (R7.6).

### R7.1 `SystemRow.counterpart_account_id` (transfer rows); nothing for intercompany

- **Added:** `counterpart_account_id` (uuid, nullable, in `required` per R5.4) beside `counterpart_account_name`. On a `transfer` row it is the account of the transfer's other side, even when that account was removed. It is the same value `GET /transactions` already gives, under the same name. On every other origin it is null. AC-7 asks for a link to the transfer, and R5.1's rule applies: the screen does not build that link from another call. The caller already holds `account:read` (F1), so the id of another account of the same company shows nothing new.
- **Intercompany: nothing added.** The row is the `Out` of an intercompany payment on an offered account (D6.1). `main` has no detail route for an intercompany payment, and the other side is another company's account, so `counterpart_account_id` and `counterpart_account_name` stay null on these rows. The row shows no link; its origin line "Pagamento entre companhias" is all it carries. When a detail route exists, the contract gains a nullable `intercompany_payment_id` on `SystemRow`, an additive change.

### R7.2 The typed balance answers `data: null` without both reads (F1)

Confirmed as built. `PUT …/statements/{month}/balance` follows the upload's F1 rule. The 200 answer is `{ data: Reconciliation | null }`, and `data` is the full reconciliation only for the owner or a caller with `transaction:read` **and** `account:read`. A member with only `bank_statement:create`, or with `bank_statement:reconcile` but without both reads, may type the balance and gets `data: null`. They see the success toast "Saldo informado." and no figures. The route's callers are the owner, `bank_statement:create` and `bank_statement:reconcile`, as the fragment says. D10's row "Upload or replace, type the balance" is read that way for the typed balance: the fragment wins (R5). The GET, match and undo answers keep a non-null `data`: their callers already need both reads.

### R7.3 A change after matching drops the whole match (AC-9 over D6.2's wording)

Confirmed as built. D6.2 said "deletes its `statement_match_transactions` rows and the matches left without a transaction". It is replaced by: **every match that holds a changed or removed transaction is deleted whole**, with the exclusions of that transaction. On a 1:n match, removing only one transaction's row would leave a stored match with unequal signed totals. That breaks D6.2's equal-totals rule, and it breaks AC-9 ("the match is dropped and both sides return to the lists"). With the whole match gone, its lines and the other transactions return to the lists, where they may match again automatically. The change test also covers `direction`, as D6.2 lists it (Code Reviewer, S1-B). Today an existing `Transaction` never changes direction (the entity keeps it on a correction). The test is a guard against a future writer that does. The rest of D6.2 stands. The check runs in `PgUnitOfWork::commit`, under `FOR UPDATE`, open periods only, and writes no audit of its own. Every write of `finance.transactions` goes through it. The company purge is the one exception, and it deletes the matches with the company.

### R7.4 Details the text left open

| Detail | Answer |
|---|---|
| `matched_total.count` | **Confirmed: it counts the matched statement lines**, and `total_cents` is their signed sum. Every match has equal totals (D6.2, R7.3), so this also equals the sum of its transactions. With it, `matched_total.count + missing_in_system_total.count` = the statement's `line_count`, the same unit as the "falta" list beside it ("Conciliados ({n} · {total})") |
| Account `state` precedence | **Corrected (Code Reviewer, S1-B): `closed` > `reopened` > `reconciled` > `open`.** `closed`: a live close of (account, M). `reopened`: no live close, and the newest close of M is reopened. `reconciled`: `with_statement`, a statement, both "falta" lists empty and `difference_cents` 0. `open`: anything else. The reason is R2.13: above the 20-account cap the month detail still gives the stored `closed`/`reopened` state and cannot compute `reconciled`. With `reconciled` above `reopened`, one account would read `reopened` above the cap and `reconciled` below it. Stored states win; the computed one comes only below them. A reopened account that is ready to close again stays `reopened`, and readiness shows through `can_close.ok`. That field already drives the close button and its reason line, and the client never computes it. A `without_statement` account is never `reconciled`, because its counted balance is typed at the close. The reconciliation and the month page's `accounts[].state` use the same rule |
| `StatementLine.suggestions` | **Confirmed as built; the fragment's "when 2 or more" is wrong.** A line with no automatic match lists its candidates (at most 10, closest date first) whenever it has any, as D6.2 says ("with two or more candidates on either side, nothing matches, and L gets `suggestions`"). That happens when it has 2 or more candidates, **or** when its one candidate is also wanted by another line (no mutual uniqueness). Then each of those lines lists that transaction. `suggestions` is empty only for a line with no candidate. The screen's "Sugestão: {n} lançamentos" gains a singular (R7.6) |
| A manual match on an automatically matched item | **Confirmed.** Automatic matches are not stored (D6.2), so "already matched" means "in a stored manual match": that is the only 409 `already_matched`. A manual match may take a line or transaction that the last read showed as automatically matched. Manual matches leave the pool first, so that automatic match dissolves and its other side returns to the lists. The screen never offers this, because automatically matched rows sit in "Conciliados" without checkboxes. It happens only for a stale page, and then the request still needs equal totals and the period open. A resent request is refused by `already_matched`, so it stays idempotent |
| `can_close.month` for `period_close_order` | **Corrected.** When M is after the first month and (account, M−1) has no live close, `month` is **the account's next month to close**: the month after its last live close, or `first_close_month` when it has none. Closes are taken in order (Q-7) and a reopen reopens every later close of the account (D7.1). So the live closes always run with no gap from `first_close_month`, and that month is the earliest open one. It equals M−1 only when M−1 is the next month to close. M−1 would send the owner to a month that is blocked too, one month at a time. When M is before `first_close_month`, `month` is **null** (confirmed): no close makes M closable. The same `month` goes in `ErrorDetail.month` of the close route's 422 `period_close_order` (S1-C) |

### R7.5 Code changes for S1-B

- **R7.1.** `SystemEntry` gains `counterpart_account_id: Option<Uuid>`. The system-side query selects `other.account_id` (as `oa.id`, joined as today). `SystemRowData` serializes it as nullable and required. The fakes and the tests that build a `SystemEntry` set it.
- **R7.4 state.** `CloseFacts::state` tests `reopened` before `reconciled` (`enterprise/statement/close_check.rs:112-122`), and its tests follow.
- **R7.3 `direction`.** The invalidation's change test also compares `direction` (`infra/database/unit_of_work.rs` `invalidate_matches`).
- **R7.4 `can_close.month`.** The usecase computes the next month to close from `loaded.period.closes`, not `month − 1`. `CloseFacts` carries it, and `CloseBlock::PeriodCloseOrder { month }` takes it.
- **Docs.** `backend/crates/finance/docs/period-close.md`, S1-B notes: add the `counterpart_account_id` line and the `can_close.month` rule.

### R7.6 The fragment and the designer's screen specs

The four fragment rows are **done** (fragment 0.3.0). The screen spec rows are open, for the designer.

| File | Change |
|---|---|
| `0045-period-close.openapi.yaml`, `SystemRow` | add `counterpart_account_id: { type: [string, 'null'], format: uuid, description: "transfer rows: the other side's account, also when removed; null otherwise" }` to `properties` and `required` |
| `0045-period-close.openapi.yaml`, `/statements/{month}/balance` 200 | `data` nullable (`oneOf: [Reconciliation, null]`, as `StatementUploadResponse.data`); the description states the F1 rule of R7.2 |
| `0045-period-close.openapi.yaml`, `StatementLine.suggestions` | description: "candidate transaction ids of a line with no automatic match (2 or more candidates, or one candidate also wanted by another line), closest date first; empty when it has none" |
| `0045-period-close.openapi.yaml`, `CanClose.month`, `ListTotal` | `month`: "for period_close_order: the account's next month to close; null when M is before the first month". `matched_total.count`: "matched statement lines" |
| `period-close-month.md:79` | Reaberta's button: "Fechar" (owner) when `can_close.ok`, else "Conciliar" or "Conferir saldo"; for others when `can_close.ok`, the line "Falta o dono fechar." (R7.4 state) |
| `reconciliation.md:58` | the transfer's link opens the extrato of `counterpart_account_id`; an intercompany row has no link (R7.1) |
| `reconciliation.md:60` | "n is always 2 or more, so no singular" becomes the singular "Sugestão: 1 lançamento" for a line whose one candidate is also suggested to another line (*proposed*) |
| `reconciliation.md:46`, `period-close-month.md:81` | `period_close_order` with `month` null (M before the first month) needs a reason line: "Esta conta só fecha a partir do primeiro mês escolhido nas configurações." (*proposed*), with "Configurar fechamento" for the owner. Today neither spec has a text for it |
| `reconciliation.md` (state "Saldo informado") | a caller without both reads gets `data: null`: the toast only, then the page the dialog opened from, as in "Upload without the full permissions" |

## Revision 8 (2026-12-19): the S1-C1 contract rulings

**Input:** S1-C1 as built (`agent/s1c129` 0d416ae9), its code review and its Database Architect review, and one user decision of 2026-12-19 (R8.4). This is a contract revision with no review round. Where R8 differs from the text above or from the fragment, R8 wins. The fragment carries R8 from version 0.4.0.

### R8.1 Match and undo answer a nullable `data` (amends R7.2)

- The manual match (`POST …/matches`, 201) and the undo (`DELETE …/matches/{match_id}`, 200) answer `StatementMatchResultBody`: `{ data: Reconciliation | null }`. `data` is in `required` and is sent as null (R5.4).
- `data` is null when the read after the committed write cannot be served: the busy gate refuses it (the per-company semaphore of F2), or the reconciliation is too large (`reconciliation_too_large`). The write stays committed and the status stays 201 or 200.
- On `data: null` the client refetches `GET …/reconciliations/{month}`. That read answers 503 or 422 by its own rules.
- **Reason.** A committed write never becomes an error. If it did, the client would retry: a retried match hits 409 `already_matched`, and a retried undo is a double undo.
- This amends R7.2's last sentence for match and undo only. `GET …/reconciliations/{month}` keeps a non-null `data`. The callers of match and undo still need both reads (F1); a null `data` is never a permission answer.

### R8.2 `period_closed` carries D9's fields (integration change)

- D9 gives `period_closed` the fields `scope`, `month` and, for `scope = account`, `account_id`. S1-C1 refuses with the generic `UseCaseError`, which has no place for them.
- **Integration change (`shared_kernel` and `app`, one integration task):** a new variant `UseCaseError::PeriodClosed { message, scope, month, account_id }`, where `scope` is `account`, `month` or `intercompany`, `month` is the refused month, and `account_id` is `Option<Uuid>`. The HTTP mapping (`http.rs`) answers 422 `period_closed` and fills `ErrorDetail.scope`, `ErrorDetail.month` (`yyyy-MM`) and `ErrorDetail.account_id` (only for `scope = account`; absent otherwise).
- Every writer's refusal builds this variant, whether it comes from `period_lock::commit` or from a trigger (R8.3 f).
- **Order.** It lands before S1-C2 writes any close: until then no month can be closed, so no user sees the generic body.

### R8.3 Rulings from the S1-C1 code review and DBA review

Accepted as built or as stated here:

| Item | Ruling |
|---|---|
| (a) The month named in the refusal | The refusal names **the month being written**, not the last closed month that covers it under the horizon (R2.1). One exception: a change of `opening_balance` or `opening_on` names **the account's last closed month**, since that is the balance it would move |
| (b) Lock order inside the transactions trigger | The period key of the row's month, then `finance.accounts … FOR SHARE`, then the horizon probe. This clarifies R2.1 ("the trigger takes that `FOR SHARE` itself before its probe") and is the same order as the closer: period key, then the account row lock. No cycle |
| (c) Q-34 and intercompany | The category/planting check of a paid title ignores an intercompany settlement with no account on the paying side: no balance of that company moves, so no close of it is touched. The offering side stays locked by the transactions trigger (D7.5) |
| (d) Undos | The undo paths are covered by the architecture test of the writer catalog plus the locked settlement remove (estorno). No separate refusal test per undo |
| (e) A new account whose `opening_on` falls in a month with a month close (AC-15) | Deferred to **S2-A1**, with a new migration: the `finance.accounts` INSERT trigger refuses an `opening_on` in a month with a live month close. S1-C1 does not cover this case |
| (f) Writers that bypass `period_lock::commit` | Any writer that bypasses `period_lock::commit` (the trigger refuses it) must still answer 422 `period_closed`, never 409. The mapping is central, to `UseCaseError::PeriodClosed` (R8.2), never per writer |

### R8.4 The intercompany refusal names the closed company (user, 2026-12-19)

- **Decided by the user (2026-12-19).** The `period_closed` text of an intercompany write is: "O mês {MM/AAAA} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas."
  - `{MM/AAAA}` is the closed month; `{nome}` is the name of the company whose month (or account horizon) is closed.
  - It replaces "O período está fechado em uma das companhias." in D7.5.
- The body carries `scope = intercompany` and `month` (`yyyy-MM`, the same closed month); `account_id` stays absent, as F8 says. Both sides of the payment get the same body.
- **F8 amended.** D7.5 kept the company unnamed so the other company's state would not leak. The user chose to name it. Both companies have the same owner (ADR 0025), and the user accepted that the refusal names the linked company. F8's residual risk is recorded as grown by that name.

## Revision 9 (2026-12-19): the user reverses R8.3 (c) and (e)

**Input:** two user decisions of 2026-12-19, the designer's texts on `main` (`frontend/docs/design/screens/finance/period-lock.md`, the rows "Contas e caixa" and "A title: category and planting, intercompany settlement…"), S1-C1 as built (`agent/s1c129`), its code review (m1) and the info notes I-1 and I-2 of the Database Architect and QA [Security]. This is a contract revision with no review round. Where R9 differs from the text above or from the fragment, R9 wins. The fragment carries R9 from version 0.5.0. Every item lands in **S1-C1**, as a delta to the branch now in QA.

### R9.1 A new account in a closed month is refused now (reverses R8.3 e)

**Decided by the user (2026-12-19).** A new account whose `opening_on` falls in a closed month of the company is refused in S1-C1, not deferred to S2-A1. The user's reason: an opening balance in a closed month changes a balance that was already reconciled.

### R9.2 An intercompany settlement with no account locks the title's category and planting (reverses R8.3 c)

**Decided by the user (2026-12-19).** A live intercompany settlement with no account on the paying side still locks the title's `category_id` and `planting_id`. The test is the **title's company** and the month of the **settlement's date** (not the title's due date). The user's reason: a category change in a closed month changes that month's result. The value, the due date, the installments and the description stay free (AC-17). When a settlement with an account is also under a closed account horizon, the account rule of D3 and Q-34 answers first, as the screen spec says.

### R9.3 What "a closed month of the company" is in slice 1

Slice 1 writes only account closes; month closes are S2-A1's. R9.1 and R9.2 both need a company-month state. The options weighed:

| Option | For | Against |
|---|---|---|
| (i) closed when **any** live account close of the company covers it | refuses from the first account close | one closed cash account locks every new account and every intercompany title of the month while the rest is still being reconciled. No single action unlocks it: the texts say "reabrir o mês", and slice 1 has no month reopen. It contradicts D2 ("only the month counts"; a month reopened alone is open for every module). S2-A1 must then narrow it to `month_closes`, a behaviour change in a later release |
| (ii) closed when **every** account with movement has a live close covering it | close to D6.5's meaning | it re-implements D6.5's required-accounts predicate in SQL inside a trigger, before S2-A1 builds it (first month, removed accounts, Q-23). It has a write skew: the new account is itself an account without a close, and checking "every account" race-free needs a company-wide lock. It still differs from `month_closes` once a month is closed by hand or reopened alone, so S2-A1 replaces it too |
| **(iii) bring `month_closes` forward** as an additive table, with no writer until S2-A1, and key the guards on it | **chosen** | until S2-A1 closes a month, no refusal of R9.1 or R9.2 can fire |

**Ruling: (iii).** A closed month of the company is **a live `finance.month_closes` row** (`reopened_at IS NULL`) for (company, month), in slice 1 as in slice 2.

- It is the definition D2, D3.3 and D6.5 already use, so the meaning never changes: no rework in S2-A1, and no release that narrows a lock.
- The table, the guards, the error and the tests land now in S1-C1. The tests insert `month_closes` rows as fixtures. The refusals are in force from the first month close that S2-A1 writes, with no code change then.
- The user's two reasons are about the company's month: its result, and the balances closed with it. In slice 1, account balances are already protected by R2.1. A new account has no close of its own. An intercompany settlement with no account moves no account. So nothing that R9.1 and R9.2 protect can be closed before a month close exists.
- (iii) also makes the texts actionable. "Um dono precisa reabrir o mês" can only show once a month can be reopened (S2-A1).
- **For the user (via the Maestro):** if they want refusals before any month close exists, only (i) gives that, at the cost in the table above.

### R9.4 R9.1 in detail: the new account and the opening fields

**Compared against:** the company's live month closes **at or after** `month(opening_on)`: `EXISTS (SELECT 1 FROM finance.month_closes WHERE company_id = $1 AND month >= date_trunc('month', $2) AND reopened_at IS NULL)`.

- This is R2.1's horizon at company level. A new account opened in March counts in every later month's accounts (D6.5: `opening_on ≤ M's last day`). An April that is already closed would then hold a required account with no close.
- The same probe runs on an `opening_balance` or `opening_on` change of an account **without** account closes, on the old and the new `opening_on` (D6.5 already lists the `opening_on` update). An account with account closes keeps S1-C1's account-scope refusal, which is checked first.

**Guard layers**, in the order key, then row, then probe:

1. **Usecase pre-check** (account `register` and `update`): `PeriodState::check_month_horizon(company_id, opening_on)`, read without a lock, for the early message.
2. **Unit of work (authoritative).**
   - The usecase adds `PeriodTouch { company_id, month, account_id: None }` for **every month from `month(opening_on)` to the current month (Brasília)**: old and new on an update, deduplicated.
   - `commit` takes them with `share_periods` (step −1), then its row locks, then probes `month_closes` for every account-less touch.
   - **Why the range.** A month closer holds the exclusive key of the month it closes, and that month has ended, so it is at most the previous month. Holding the shared key of every month in the range means a concurrent month close of any later month either waits for this write (and then sees the new account among its required accounts) or commits first (and this probe sees it). The range is bounded by the account's age in months. The write is rare and owner- or `account:create`-driven.
3. **Database backstop.** `finance.accounts_period_guard` becomes `BEFORE INSERT OR UPDATE OF opening_balance, opening_on`.
   - It takes the shared keys of the same range in ascending month order, which is the string order of D1 for one company.
   - On UPDATE, it first probes the account closes, as built.
   - It then probes `month_closes` as above.
   - It raises `SC001` with detail `month:<yyyy-mm>`.
   - Under the unit of work the keys are already held, so these are no-ops. A writer that bypasses the unit of work takes them after its row lock. D1 accepts that: at worst a detected deadlock, never a silent write.

**Error.** 422 `period_closed`, `scope = month` (the existing scope for a company's month: no `company` value is added, as it would mean the same thing), `month` = the **latest** live month close at or after `month(opening_on)` (R8.3 a's rule for opening fields), no `account_id`.

- Message, the approved text of the accounts row of `period-lock.md`: "O mês {mm/aaaa} está fechado no financeiro. Escolha uma data de um mês aberto."
- On an update of an account with account closes, the account-scope text stays ("Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura.").

### R9.5 R9.2 in detail: the title's category and planting

- **Which settlements.** The title's live settlements that have an `intercompany_payment_id` and no account on the paying side (no transaction of the title's company). For each one, its month is `month(settlement date)`.
- **Guard layers.**
  1. **Usecase pre-check:** title `update` checks `month_closes` of the title's company for those months, only when `category_id` or `planting_id` changes.
  2. **Unit of work:** the usecase adds `PeriodTouch { company_id: title's company, month, account_id: None }` for each such month. `commit` takes the shared keys first, then the title row lock, then probes `month_closes` (layer 2 of R9.4, the same code).
  3. **No database trigger.** The paying side has no `finance.transactions` row to guard, and the category is the title's (D3: a usecase check). The unit of work is the authority, and the writer catalog lists the title `update` as "locked (month), unit of work".
- **Error.** 422 `period_closed`, `scope = month`, `month` = the **oldest** closed month among those settlements (the screen spec's rule), no `account_id`. Message, the designer's save-refusal text:
  - "O mês {mm/aaaa} está fechado no financeiro. Um dono precisa reabrir o mês para mudar a categoria ou o talhão.";
  - for a caller who is an owner user, "Reabra o mês {mm/aaaa} para mudar a categoria ou o talhão." (the rule of 2026-12-16: a non-owner never reads "Reabra…").
  - These texts are *proposed* in `period-lock.md` and wait for the user's approval of the wording; a change of wording changes only the strings.
- **Not in R9.** The title read's lock fields that the screen spec asks for (`locks.category`, `locks.planting`). They belong to the titles contract, not to this fragment, and are left for a later revision with the S1-F2 task.

### R9.6 The migration (additive)

New files after S1-C1's `20261219100500`, so the reviewed files stay as they are:

| Migration | Content |
|---|---|
| `add_month_closes` | `finance.month_closes` exactly as D4: `id`, `company_id`, `month` (a 1st of month, `CHECK`), `closed_by`, `closed_at`, `close_cause` (`last_account`/`manual`), the four reopen fields (together, `CHECK`); unique `(company_id, month) WHERE reopened_at IS NULL` (the probe's index). In the company purge order and the export source list, empty until S2-A1 |
| `add_month_closes_append_only` | R2.5's guard on `month_closes` (UPDATE of the reopen fields once, DELETE only under `finance.purging_company`, TRUNCATE refused; `SC002`) |
| `replace_accounts_period_guard` | `CREATE OR REPLACE` of `finance.accounts_period_guard` per R9.4 and I-2 (R9.8); the trigger recreated as `BEFORE INSERT OR UPDATE OF opening_balance, opening_on`. The down file restores S1-C1's function and trigger |

No existing row changes; nothing is dropped or narrowed. S2-A1 keeps the writers of `month_closes` (automatic close, "Fechar mês", month reopen) and no longer creates the table. R8.3 (c) and (e) are superseded by R9.2 and R9.1.

### R9.7 The central 422 mapping (Code Reviewer, S1-C1 m1)

Recorded with R8.2 and R8.3 (f). One function in `finance` turns every period refusal into `UseCaseError::PeriodClosed { message, scope, month, account_id }`, and every writer path uses it:

- `PeriodClosed` from the unit of work;
- `SC001` from either trigger (its detail `account:<id>:<yyyy-mm>` or `month:<yyyy-mm>`);
- the pre-checks.

`period_lock::commit` is one caller of it, not the place of the mapping. A writer outside `period_lock::commit` that hits a trigger answers the same 422 body, never 409 or 500.

### R9.8 Company filters (Database Architect and QA [Security], info notes I-1 and I-2)

Adopted in the same delta, as defence in depth; no behaviour changes, since the ids are UUIDs of the company already resolved:

- `lock_periods` reads the stored rows of changed transactions with `company_id = ANY($2)` (the companies of the change) beside `id = ANY($1)`.
- The guard functions probe `account_period_closes` with `company_id = p_company_id` beside `account_id`. The new `month_closes` probes filter by `company_id` by construction.

### R9.9 Tests expected (S1-C1 delta)

| Case | Test |
|---|---|
| R9.1 register | the usecase with a fake month close refuses with `scope = month`, the latest month and the text; Postgres: an INSERT with `opening_on` in a closed month and one in an open month **before** a closed month are refused (`SC001`, 422); `opening_on` after the last closed month, a reopened month close, and another company's month close all pass |
| R9.1 update | `opening_on` moved into and out of a closed month on an account without account closes is refused (`scope = month`); with account closes the account-scope text answers first |
| R9.1 race | a test session holds the exclusive key of an earlier month and inserts a `month_closes` row; the account INSERT waits, then is refused after that commit; the reverse order passes and the account is visible to a later read of that month's accounts |
| R9.2 | a category change and a planting change on a title with an intercompany settlement without account dated in a closed month are refused (`scope = month`, the oldest month), owner and non-owner texts; the settlement's month decides, not the due date (due in a closed month with the settlement in an open one passes); value, due date and description changes pass; another company's month close and a reopened one pass; a settlement with an account under a closed horizon answers the account text |
| R9.2 race | a session holding the exclusive key of the settlement's month makes the title update wait, then refuse |
| R9.7 | a writer that bypasses `period_lock::commit` and hits each trigger answers 422 `period_closed` with its fields |
| Migrations | up and down of the three files; R2.5's guard on `month_closes` (UPDATE once, DELETE under purge only, TRUNCATE refused); the purge order test lists `month_closes` |
| Catalog | the writer catalog rows for account `register`/`update` and title `update` read "locked (month)" with their layers |

## Revision 10 (2026-12-20): the company key replaces R9.4's month range

**Input:** S1-C1 round 3 as built and approved (`agent/s1c129` `2676783f`; QA [Security], Code Reviewer and Database Architect), QA [Security] finding M1 and the matching QA finding. This is a docs-only revision with no review round: it records what was built and approved. Where R10 differs from R9.4, R10 wins. The API contract does not change (same 422 `period_closed`, `scope = month`, `month` = the latest live month close at or after `month(opening_on)`, same texts), so the fragment stays at version 0.5.0.

### R10.1 R9.4's month range is superseded

**Why.** R9.4 had an account insert, or an `opening_balance`/`opening_on` update, hold the shared key of **every month from `month(opening_on)` to the current month**. The number of advisory locks was unbounded: an `opening_on` far in the past takes one lock per month in one transaction, which can exhaust the lock table ("out of shared memory") and fail unrelated work on the server (QA [Security] M1; QA).

**The company key.** One more key per company, `period:<company_id>:company`, hashed like every period key of D1.

- **The hold.** An account insert, or an update of `opening_balance` or `opening_on`, holds, **shared**:
  - at most the old and the new opening month keys, `period:<company_id>:<yyyy-mm>` (one on an insert, at most two on an update, deduplicated);
  - plus the one company key.
  
  They are taken in **one batched call, in month-then-company order**. That is D1's string order: within one company, `period:<company_id>:<yyyy-mm>` sorts before `period:<company_id>:company` (digits before letters). So at most three keys, whatever the account's age.
- **The probe.** Under that hold, the write probes the live `finance.month_closes` rows of the company with `month >= month(opening_on)` (`reopened_at IS NULL`), on the old and the new `opening_on` for an update. A hit refuses with 422 `period_closed`, `scope = month`, and `month` = the **latest** such month (R9.4's error, unchanged).
- **Where it is taken.** The same rule is applied at both layers of R9.4:
  - **unit of work:** `unit_of_work::company_key` builds the key, `share_company_keys` takes the company keys in the same sorted batch as the month keys, and `PeriodTouch::from_month` marks the month-and-later probe of an account-less touch (it replaces the list of one touch per month);
  - **database backstop:** the trigger `finance.accounts_period_guard` builds the same key through `finance.period_company_key(uuid)` and takes it shared after the month keys, then probes `month_closes` as above. Under the unit of work the keys are already held, so the trigger's calls are no-ops. A writer that bypasses the unit of work takes them after its row lock, as R9.4 already accepted.
- **Why it is race-free.** A month closer takes the company key **exclusive** (R10.2). A new account or an opening change either holds the shared company key first, and the closer waits, then counts the account among the required accounts; or the closer commits first, and this probe sees its `month_closes` row. That holds for every month, past or future, with a single key, so the range is no longer needed.
- The usecase pre-check of R9.4 (`PeriodState::check_month_horizon`, no lock) is unchanged.

### R10.2 Binding condition for S2-A1: month closers take the company key exclusive

S1-C1 writes no `month_closes` row, so R10.1 is safe only if S2-A1's writers follow this. **Every writer that inserts a live `finance.month_closes` row** must take `period:<company_id>:company` **exclusive**. There are two such writers: the automatic close inside an account close, and "Fechar mês".

1. **Before it reads the required accounts or decides that the month closes.** The company key is what makes the required-accounts read stable against a new account or an opening change.
2. **In the same sorted hold as its month key, at the start of the transaction.** One `hold_periods`-style call with the exclusive month key `period:<company_id>:<yyyy-mm>` and the exclusive company key, sorted (month, then company), before any row lock.
3. **Never after the account row's `FOR NO KEY UPDATE`.** The automatic close runs inside an account close, which locks the account row (R2.1). The company key must already be held when that row lock is taken.

**The two failure modes:**

- **Taken late** (after the required accounts are read, or after deciding to close): a new account or an opening change can commit between that read and the key. The month then closes without the new account among its required accounts, and the account's probe ran before the `month_closes` row existed. This is the race R9.4 and R10.1 exist to prevent.
- **Taken after the row lock:** the closer holds the account row `FOR NO KEY UPDATE` and waits for the company key. An account `update` of `opening_balance`/`opening_on` on that same account holds the shared company key (unit of work, at the start) and then waits for the row. That is a lock cycle. PostgreSQL breaks it as a deadlock, which the period lock answers as 409, so an ordinary account close fails for no business reason. Taking both keys first, in one sorted hold, removes the cycle, because every writer then takes keys before rows and keys in one order (D1).

- **Un-removing an account is not supported.** No route brings a removed account back to live, so this condition does not cover it. A removed account never counts for a month (R14); if a restore is ever added, it changes the required set of closed months and needs its own ruling, at least the shared company key and the closed-month probe of `register` (R9.4).
- **An account reopen needs no company key.** It inserts no `month_closes` row and does not decide that a month closes. It keeps its account-period key and row lock as built (R2.1). A **month reopen** (S2-A1) only marks a row reopened, which widens what is open, so it needs no company key either.
- S2-A1's tests: a month close that waits on an account insert holding the shared company key, then counts the new account; an account insert that waits on a month closer holding the exclusive company key, then is refused with the latest month; an account close with its automatic month close, concurrent with an opening change on the same account, ends with no 409; a test that fails if the company key is taken after the account row lock.

### R10.3 Tests expected for R10.1 (S1-C1; the QA keeps the list as built in `backend/crates/finance/docs/period-close.md`)

| Case | Test |
|---|---|
| Bounded locks | an account insert with `opening_on` far in the past (the reported case, 0001-01-01, about 24 000 month keys under R9.4) succeeds and holds at most three advisory keys (opening month and company key; old and new month plus company key on an update) |
| Probe | an `opening_on` before a closed month and in a closed month are refused with the latest month; after the last closed month, a reopened month close, and another company's month close pass |
| Race | a session holding the company key exclusive and inserting a `month_closes` row makes the account insert wait, then refuse; the reverse order passes |
| Trigger | a writer that bypasses the unit of work hits `finance.accounts_period_guard`, which takes `finance.period_company_key(uuid)` and answers 422 `period_closed` (R9.7) |
| Migration | the `replace_accounts_period_guard` up and down, with `finance.period_company_key(uuid)` |

## Revision 11 (2026-12-20): the S1-C2 rulings

**Input:** S1-C2 as built (close settings, account close and reopen) and its reviews (Code Reviewer and Database Architect confirmed R11.1). This is a docs-only revision with no review round: it records rulings already accepted. Where R11 differs from the text above, R11 wins. The API contract follows the fragment as it is (R11.4), so the fragment's version does not change.

### R11.1 The account reopen's keys are bounded (replaces R2.8 item 8's range)

R2.8 item 8 had the account reopen lock "every month from M to the current month" of the company. With a very old `first_close_month`, that is an unbounded number of advisory locks, the same problem R10 solved for the opening fields.

**The reopen now does, in this order, in one transaction:**

1. read the months of **that account** with a live close (`account_period_closes`, `reopened_at IS NULL`) from M on;
2. take their **exclusive** period keys `period:<company_id>:<yyyy-mm>`, sorted (D1), in one `hold_periods` call;
3. lock the account row `FOR NO KEY UPDATE`;
4. re-read the same set. If it differs from step 1 in any way, answer 409 `conflict` and write nothing.

**Why it is safe** (accepted by the Maestro, confirmed by the Code Reviewer and the Database Architect):

- **Within one account**, the row lock and the re-read catch a close that slips in between steps 1 and 3. An account close takes the same row `FOR NO KEY UPDATE` (R2.1), so it either committed before step 3 and the re-read sees it (409), or it waits for the reopen.
- **What is reopened is covered.** The reopen changes only the account's own closes from M on, and the month closes they bring down (D7.1). Those are exactly the months whose keys it holds exclusive.
- **The months left out cannot cause a wrong write.** A reopen only widens what is open. A writer of a month the reopen did not lock can at worst be refused by a close that is about to be reopened (a spurious refusal, retried by the user), never write into a month that stays closed.

### R11.2 Lock timeout of close, reopen and settings

The account close, the account reopen and `PATCH /accounts/{id}/close-settings` run `SET LOCAL lock_timeout = '10s'` before `hold_periods`. Waiting on a held key or row past that answers 409 `conflict`, nothing written. This is the timeout of these owner actions. The writers' own key calls keep R2.7/CR-10's save-and-restore inside `share_periods`/`hold_periods`.

### R11.3 Items deferred out of S1-C2

| Item | Where it was | Lands in | Until then |
|---|---|---|---|
| `MonthReopened` for the month closes an account reopen brings down | D7.1 step 4 | **S2-K** (the event), emitted by S2-A1/S2-K | S1 writes only the audit record. No month close can exist before S2-A1 writes one (R9.3), so no event is lost in S1 |
| ~~Closing and reopening an account that is removed but still required~~ **Withdrawn** (R14, user 2026-12-21): a removed account is never required, and its close and reopen answer 404 for good | D6.4 step 2 | not built | 404, as for any removed account |
| `first_close_month_after_company` (Q-23 b) on the settings PATCH | Q-23 b | **S2-A1** | not checked |
| The 422 detail `differences` / `difference_cents` | the close's 422 `period_not_reconciled` (fragment) | **S1-I**, with a kernel `ErrorDetail` variant (shared_kernel) (superseded by R13.4) | the 422 carries its code and message only |

**Binding for S2-A1/S2-K:** the account reopen must emit `MonthReopened` for each month close it brings down, once the event exists.

### R11.4 Contract names as in the fragment

S1-C2 follows `0045-period-close.openapi.yaml`:

- the close's refusal when the counted balance does not match is 422 **`counted_balance_differs`**;
- the settings `PATCH` carries **`version`** (optimistic check against `close_settings_version`).

Where a section above uses another name, the fragment's name wins.

## Revision 12 (2026-12-20): the S1-E rulings

**Input:** S1-E as built (`agent/s1e129` at `5a6c41ec`: statements export, closes CSVs, statements retention) and its reviews (Code Reviewer with Database Architect, and QA [Security]: approved). The rules as built are in `backend/crates/finance/docs/period-close.md`, section "Export and retention (slice 1, S1-E)". This is a docs-only revision with no review round. Where R12 differs from the text above, R12 wins. The fragment does not change.

### R12.1 The export CSVs (amends D5.6)

- Page 1 of the company export carries five finance CSVs: `extratos.csv`, `linhas_dos_extratos.csv`, `conciliacoes.csv`, `fechamentos_das_contas.csv` and `fechamentos_dos_meses.csv`.
- **Exclusions are not exported.**
- **Month-close marks are not exported in S1.** `month_close_marks` does not exist yet. S2-A1 adds them to the export when it creates the table. The Code Reviewer recorded this as an S2-A1 follow-up.
- Every text goes through the kernel's CSV formula guard (R2.9 F13).

### R12.2 The retention audit holds no memo and no FITID (Q-27)

One `finance.bank_statement.purge` per statement, written as the `System` of its company. It holds `account_id`, `month`, `sha256`, `line_count` and `retain_until` only.

### R12.3 A failed batch stops the run

Each batch is one transaction. If a batch fails, it rolls back and the run stops. Batches already committed stay. The next daily run picks up what is left.

### R12.4 A lock timeout on the purge ends the run as "more left"

As shipped by S1-E (`agent/s1e129` at `bff66638`):

- The batch locks its statements first, with `SELECT … FOR UPDATE SKIP LOCKED`.
- A second statement, under that lock, counts their lines and deletes them. So the audit's `line_count` matches the purged file's `sha256`.
- Errors go through `shared_kernel::contention`. A lock timeout (55P03), a deadlock (40P01), a serialization failure (40001) or a statement timeout (57014) is not an error: the batch rolls back, the run ends early, and the report says `more_left = true`, as when the 60 s budget runs out.
- Any other error stops the run (R12.3). The warn logs only the purged count.
- Batches already committed stay (R12.3).

### R12.5 The paged OFX source never skips a file

`finance::export_statements_page` serves one statement file per page. A purge may run between two pages. The source must still serve every statement that survives the whole export, with no gap.

As shipped by S1-E (`agent/s1e129` at `bff66638`). Keyset was not used: the export's page API carries only a page number. Instead:

- Page 1 reads the company's statement ids in id order. It keeps them in a per-company store inside the process.
- Later pages take their id from that list by position. `has_more` comes from the list.
- Each page runs in one `REPEATABLE READ READ ONLY` transaction.
- A statement purged between pages gives an empty page. It never shifts the later pages.
- A statement uploaded after page 1 waits for the next export.
- Page 1 always refreshes the list, so an aborted export never leaves a stale list in use. The entry is dropped after the last page.
- The file query still filters by `company_id`.

**Binding for S1-I:**

- One export per company at a time.
- Every page of the source runs in the same process, in the same `files()` loop of `build_company_exports` (the job runs under its advisory lock).
- Never paged from a request handler, never across instances.
- A missing list (a restart mid-export) falls back to re-reading the ids. That carries the old risk; it is accepted.

**Known, non-blocking:** `extratos.csv` (finance page 1) and the file id list (the statements source's page 1) are read at different moments. A purge or an upload in between can make them differ by one file. This existed before S1-E.

### R12.6 S1-C2 items already recorded

The Code Reviewer asked that the bounded reopen keys and the `MonthReopened` deferral be recorded. They are: R11.1 and R11.3.

## Revision 13 (2026-12-20): the S1-I rulings

**Input:** S1-I as built (`agent/s1i129` at `ae1bf32c`: router, uploads, retention job, export wiring, `openapi.json`, `assistant-operations.txt`) and its reviews (Code Reviewer with Database Architect, and QA [Security]: approved). The Maestro made these rulings; the Code Reviewer and Database Architect agreed. This is a docs-only revision with no review round. Where R13 differs from the text above, R13 wins. The fragment does not change.

### R13.1 The dedicated port pool moves to S2-I (amends R2.3, R2.11)

- S1-I does not build the pool. S1 has no consumer, so a pool built now would be dead code.
- S2-I builds it together with the `FinanceClosedPeriods` adapter, its first consumer.
- The pool is as R2.3 says: at most 4 connections, `acquire_timeout` 2 s, `min_connections` 0.
- An acquire timeout answers `UseCaseError::Unavailable`.
- The 4 extra connections are recorded in `app/docs/startup.md`, in S2-I.

### R13.2 K3: hidden characters first, then NFC (amends D5.2)

- `shared_kernel::text::without_hidden` removes `Cc`, `Cf`, `Zl` and `Zp` characters first, then composes to NFC. It does not trim.
- The result is always NFC. NFC first would leave a hidden character between a letter and its combining mark, and the pair would stay uncomposed.
- `OriginalName` and finance's OFX text use it.
- It applies to new input only. Stored rows are not rewritten.

### R13.3 `finance_statement_match_remove` in `assistant-operations.txt` (amends R2.14 CR-14)

- While the operation is `closed`, its delete kind is `soft`. The coverage test (ADR 0004 Q-A) allows `physical` only with class `write` or `purge`.
- When the operation opens to the assistant, it becomes `write` with delete kind `physical`.

### R13.4 Close refusal errors (amends D9, R11.3)

- `UseCaseError::CloseRefused { code, message, month, differences, difference_cents, open_accounts }` answers 422. It is the single kind for:
  - `period_close_order`, with `month`;
  - `period_not_reconciled`, with `differences` and `difference_cents`, or neither when the statement or its balance is missing;
  - `counted_balance_differs`;
  - `statement_incomplete_period`, with `month`;
  - `month_accounts_open`, with `open_accounts` (S2-A1).
- **As built (S2-A1):** `differences` is `Option<u16>`, saturating at 65535, and rendered in the JSON as an integer. `open_accounts` is boxed inside the variant (`Option<Box<Vec<ErrorOpenAccount>>>`, to keep `UseCaseError` small); the JSON is unchanged (`open_accounts: [{id, name}]`). Source: `crates/shared_kernel/docs/errors-and-http.md`.
- `period_closed` uses `UseCaseError::PeriodClosed { scope, month, account_id }`.
- Every refusal is built through `period_close::refusal`.

### R13.5 The retention job

- `app/src/jobs/expired_statements.rs` runs daily at 03:30 Brasília (wall clock).
- It runs under the job advisory lock, as `Actor::system`.
- Today is taken in `America/Sao_Paulo`.

### R13.6 The statements export source (satisfies R12.5's binding)

- `FinanceStatementsData` is its own source in the `financeiro` folder, right after `FinanceCompanyData`.
- Only `build_company_exports` pages it.
- Paths: `financeiro/extratos/<uuid>.ofx`.

### R13.7 `OwnerCount` counts without loading the contacts

- The app adapter `PartyOwnerCount` must count, not load.
- A count query `party::count_owners(pool, company_id)` replaces the use of `find_owner_contacts`.
- So a stored contact that fails validation can't make the reconciliation GET answer 500.
- This is a Code Reviewer LOW, being fixed on `agent/s1i129`.

## Revision 14 (2026-12-21): removed accounts out of period close

The user decided (2026-12-21, "Somem e não contam") that a removed account (`deleted_at` set) leaves period close:

- It appears on no period-close screen: not in the months list's counts, the month page's `accounts[]` or the reconciliation account choices. The month page's `account.removed` stays in the contract, unused (always `false`).
- It is never required for a month: neither the automatic month close, "Fechar mês" nor `month_accounts_open` counts it, whatever movement it had (D6.5, R2.13 amended).
- Its account close and reopen answer 404, like any account that is not live (D6.4 step 2): removing an account freezes its closes. An account close racing a concurrent removal answers 409 `conflict`, and a retry 404.
- The month page's `history[]` skips its closes and reopens; the month closes stay.
- The months list starts at the oldest of the live accounts' oldest closable month and the oldest live month close, so a closed month stays listed after its account is removed (D8). "Fechar mês" keeps the live-account bound.
- Its data stays stored and goes in the export (statements, lines, matches, closes); nothing is deleted.
- R11.3's row "closing and reopening an account that is removed but still required" is withdrawn. Un-removing an account is not supported (R10.2 note).

Canonical rule: `backend/crates/finance/docs/period-close.md` ("Removed accounts").

## Questions for the user (pt-BR, Revision 2: one list)

**Answered by the user on 2026-12-15: every recommendation accepted (R4.3).** The list stays as the record of what was asked.

As perguntas Q-21 a Q-24 e Q-26 do spec continuam como o PO escreveu. O desenho serve para qualquer resposta. Abaixo, as que dependem desta ADR, cada uma com uma recomendação.

- **Q-31 Meses antes do primeiro mês fechado da conta.** Se a conta Sicredi começa a fechar em 10/2026, um lançamento novo datado de 08/2026 muda o saldo de 10/2026 já fechado. Esses meses anteriores:
  - (a) ficam travados também, enquanto a conta tiver mês fechado;
  - (b) ficam livres, e o sistema recusa fechar de novo um mês cujo saldo anterior mudou.

  **Recomendo (a).** O saldo fechado nunca muda; para lançar em 08/2026, o dono reabre a conta.
- **Q-25 Guarda do extrato por 5 anos: a partir de quando?**
  - (a) do fim do mês do extrato;
  - (b) do envio do arquivo;
  - (c) de 1º de janeiro do ano seguinte ao mês do extrato, a regra que o sistema já usa para documentos fiscais (prazo do CTN).

  **Recomendo (c)**, igual aos outros documentos guardados por lei.
- **Q-32 Quem pode dar as permissões "Enviar extrato" e "Conciliar extrato"?**
  - (a) só o dono;
  - (b) quem já pode dar permissões hoje.

  **Recomendo (a).** O extrato traz nomes e CPFs de terceiros.
- **Q-33 Folha num mês fechado: guias e rateios.** Com o mês fechado, a folha da competência fica travada. E as guias (registrar, alterar, remover) e os rateios por centro de custo?
  - (a) travam junto;
  - (b) ficam livres.

  **Recomendo (a)**, porque mudam o custo do mês. A importação da folha conta como lançar a folha e trava junto.
- **Q-34 Mudar o talhão (plantio) de uma conta a pagar já paga num mês fechado.**
  - (a) travado, como a categoria;
  - (b) liberado.

  **Recomendo (a)**: muda o custo do talhão naquele mês.
- **Q-35 Tickets de mês fechado na balança, por enquanto.** Até a fila de revisão da balança existir, esses tickets ficam como "recusados pelo estoque: mês fechado no financeiro", num filtro da lista de tickets com um aviso, e entram sozinhos quando o mês é reaberto. Isso serve como solução provisória? **Recomendo sim.** Quando a fila de revisão existir, eles passam a aparecer nela.
- **Q-27 Nomes nos memorandos do extrato e a exclusão de um parceiro (LGPD).**
  - (a) o extrato fica como veio do banco até o fim do prazo, e aparece na revisão de nomes como "Guarda obrigatória por lei";
  - (b) o sistema procura o nome e apaga.

  **Recomendo (a).**
- **Q-28 "Reabrir mês" sozinho e os meses seguintes.**
  - (a) os meses seguintes continuam fechados;
  - (b) reabrem junto.

  **Recomendo (a)** (AC-37). Atenção: com o mês reaberto, o estoque e o Funrural daquele mês podem mudar, e com eles as posições acumuladas mostradas nos meses seguintes.
- **Q-29 Conciliar à mão valores com sinais diferentes** (por exemplo, um estorno do banco).
  - (a) sim, vale a soma com sinal;
  - (b) não.

  **Recomendo (a).**
- **Q-30 Funrural segurado por "Mês fechado", depois da reabertura.**
  - (a) corrige quando o dono roda o recálculo;
  - (b) corrige sozinho ao reabrir.

  **Recomendo (a).**
- **Q-D2 Mudar "sem extrato" ou o primeiro mês depois.** **Recomendo** permitir só enquanto a conta não tem mês fechado.
- **Q-D3 "Marcar como conferida".** **Recomendo** não fazer agora.

Not a question: the user's sample Sicredi OFX is still needed (AC-2, D5.3, F5).

### Revision 5 (2026-12-16): open

- **Q-36 (fech.) Quem abre as telas de Fechamento.** Hoje a regra (AC-29) diz que a lista de meses e a página do mês são vistas pelo dono e por quem tem "Ver contas" (`account:read`). Essas telas mostram saldos e diferenças das contas. O desenho das telas abria também para quem só tem "Enviar extrato" ou "Conciliar extrato".
  - (a) só o dono e quem tem "Ver contas"; "Enviar extrato" e "Conciliar extrato" só liberam os botões nessas telas. Quem envia extrato precisa ter também "Ver contas";
  - (b) quem tem só "Enviar extrato" ou "Conciliar extrato" também abre as telas, mas sem saldos, diferenças e motivos de reabertura.

  **Recomendo (a)**: é a regra já aprovada (AC-29), não mostra saldos a quem não pode ver contas, e é mais simples.

## Revision 15 (2026-12-29): the owners are told in the bell

D7.1 "Told" is replaced by the bell (user, 2026-12-29). The other owners see every reopen, of an account or of the month alone, in the system's bell with sound, read from the close tables (no new table). `notification` keeps the `AccountPeriodReopened` subscriber, which only records the event as handled; template rows and past deliveries stay.
