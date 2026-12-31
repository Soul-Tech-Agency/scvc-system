# The expense report

**No screen since 2026-12-24** (user, improvement round item 2): the route stays for the assistants and the integration keys. It is the only place with the total of "Perdoado pelo credor".

The company's expenses for the sócios (ADR 0020, spec `docs/product/features/partner-expense-report.md`, #76; the user's answers Q-1 to Q-11 are all (a)). One company per read: the `Actor`'s, and no parameter names another one.

## Usecase

| Usecase | Who can | Rules |
|---|---|---|
| report | owner or `finance_report:read` | `ExpenseReportUseCase`, `GET /finance/reports/expenses?from=&to=` (both required): see below |

- **Pago** (`paid`) in a range: the settlements not removed of payables not removed in an expense category, by `settled_on`, as `amount + interest − discount`, barter offsets included (and also in `offset_paid`), what someone else paid included (`paid_by_other` offsets, also in the field `paid_by_other`, not in `offset_paid`), never a "Não cobrar" (`not_charged`, `creditor_forgave`, `intercompany_not_charged`, #140); plus the manual `Out` lançamentos not removed in an expense category, by `occurred_on`. This is the category report's `done`.
- **Venceu** (`due`): the installments of those payables by `due_on`, paid or not, for the period only; of an undone purchase's bill, only what was paid once `UNDONE_LEFT_ZERO_ACTIVE` (`docs/titles-and-settlements.md`). The comparisons are on `paid` only.
- **Periods** (`ExpensePeriods`, computed by the server): a calendar month, quarter or year compares with the previous one of the same unit; other dates with the same number of days ending the day before `from`. The year before is the same dates a year earlier, 29 February mapped to 28 February. When the period includes today (Brasília), `compared_until` is today and each comparison is cut to the same number of days, within its own range; the period itself is not cut. At most 366 days, both ends counted.
- **Fixed order for every row** (ADR 0020 D1-6): removed rows are left out; payroll is taken out (a title in `finance.payroll_titles`, `origin = 'employee_payment' OR category.is_payroll`, whatever its status or the category's removal; a manual lançamento whose category `is_payroll`); then the outside categories by `system_key` (`grain_purchase`, `withheld_tax`), whatever their name; the inter-company categories (`intercompany_receivable`, `intercompany_payable`, ADR 0025) are left out entirely, in no line, total or supplier; then `categories`, `total` and the suppliers.
- **`personnel`**: every payroll amount, only when `actor.has(PAYROLL_SUMMARY_READ) || actor.has(PAYROLL_READ)` (no separate owner check: for an assistant connection `app` has already narrowed the `Actor`). Otherwise `null`, and no payroll amount is in any other field. The same in a call of the assistant, whatever the permission, unless the period is whole months that ended (`DateRange::covers_whole_months`): the total of a day could be one person's pay (2026-12-31, the user's rule of 2026-12-13 for the balances of a period, `docs/accounts-and-transactions.md`). Each comparison follows the rule by itself: April and May together keep `personnel`, but its `previous_paid` is zero, as the previous 61 days start in the middle of a month. `payroll_left_out: true` marks each range without payroll (`period`, `previous`, `year_before`; `ExpenseReportResponse.payroll_left_out`), only for the assistant, whose answer says it in words (`backend/mcp/src/payroll_note.rs`). Q-10 (a): this is presentation only, because the category report still shows the payroll categories' totals; the subtraction of the two reports gives Pessoal back.
- **`categories`**: one row per expense category with a non-zero amount in the period or a comparison, removed ones included (`removed: true`), by `paid` descending, then name. **`total`** is the sum of `categories` plus `personnel` when it is not `null`. **`outside`** is never in `total`; each line is `null` when all its amounts are zero.
- **`encontro_paid`** (ADR 0048 D10.3): the part of `paid` settled by an encontro de contas; it is not in `offset_paid`.
- **`forgiven`** ("Perdoado pelo credor", #140 ADR 0042 amendment A14; the screen's help line, approved by the user 2026-12-16: "Contas a pagar que o credor perdoou. Não entram em Pago nem no total."; the API carries no text), after `outside`: the live `creditor_forgave` settlements of the same payables, by `settled_on`, `amount + interest − discount`, in the same buckets and the same periods and comparisons (`forgiven`, `previous_forgiven`, `year_before_forgiven`; no `due`). `categories`: the visible categories with any non-zero figure, removed ones included, by `forgiven` descending, then name, then id; `personnel` with the report's `personnel` gate (`null` otherwise, and then in no field); `outside` (`grain_purchase`, `withheld_taxes`, each `null` at zero, never in `total`; "Não cobrar" refuses every withheld-taxes title, so `withheld_taxes` stays `null` unless a record slips through, which then stays visible, user 2026-12-16); `total` is `categories` plus `personnel` when not `null`. The block is `null` when every figure the caller may see is zero. It changes no other figure: `paid`, `offset_paid`, `total`, `categories` and `suppliers` never count it, and a line with only a forgiven amount adds no row there.
- **`suppliers`** (owner or `title:read`, otherwise `null`): `top` is the 10 payees with the largest `paid` (ties by name, then id; `payee_name` `null` for a partner the directory no longer finds) with their `previous_paid`; `none` is the manual lançamentos (they have no payee), `null` at zero; `others` is the count and `paid` of the remaining payees with a payment in the period, and the previous `paid` of every payee not in `top`. So `Σ top + none + others` is `total` without `personnel`, for both `paid` and `previous_paid`.
- **Reads, no audit** (AC-19), no cache, no pagination. The assistant reads it as `finance_expense_report_get` (class `read`).

## The queries

`ExpenseReportRepository::sums` runs three aggregate statements over one range, grouped by category, payroll flag and payee: settlements, manual transactions, and, for the period only, installments. Each runs with `persistent(false)`, so Postgres plans it with its real parameters (ADR 0020 D3-2). Each range is its own scan (D3-3): at most the period, the previous range and the year before, once when those two are equal (a calendar year).

`finance.installments.company_id` (ADR 0020 D3-1, D4-1 to D4-3) is filled by the only production writer, `unit_of_work.rs` `insert_installments`, from the title; the composite foreign key `(title_id, company_id)` → `finance.titles (id, company_id)` refuses another company's id. A test fails when any `INSERT INTO finance.installments` in the workspace lacks the column (except the old-shape fixtures of migration tests).

## Pending (do not implement until defined)

The release is decoupled (ADR 0020 Delta 5): R1 ships the expand step, the writer and the backfill job, and the installments statement filters through `t.company_id`. After the backfill and the contract step, a follow-up:

1. **Backfill**: `app backfill-installment-companies [--batch 5000..10000] [--pause-ms 500]` (keyset by `(title_id, number)`, one transaction per batch, idempotent; exits with an error while rows are left). The WAL/replica-lag pauses are DevOps's, with the DBA's threshold. Gate: `SELECT count(*) FROM finance.installments WHERE company_id IS NULL` is 0. Counting production needs the user's authorization.
2. **Contract** (only when no old instance is running): `CHECK (company_id IS NOT NULL) NOT VALID`, `VALIDATE`, `SET NOT NULL`, drop the check; `VALIDATE` the foreign key; `CREATE INDEX CONCURRENTLY installments_company_due_idx (company_id, due_on)` with the invalid-index gate. Timestamps reserved by the DBA: 20261107140000 to 20261107140300.
3. **Switch** the installments statement, and the `due` part of the two totals by category (`category_repository.rs` `report` and `queries.rs` `find_category_expenses`, which read each source once), and `TITLE_TOTALS` (`dashboard_queries.rs`), to `i.company_id = $1`, with the DBA's new measurement.
4. `installments_due_idx` stays until the category report (`category_repository.rs`), `queries.rs`, `title_repository.rs` and `TITLE_TOTALS` (`dashboard_queries.rs`) also filter by `company_id`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `invalid` (`to`) | 422 | A data final não pode ser antes da inicial. | `to < from` |
| `invalid` (`to`) | 422 | Escolha um período de até um ano. | more than 366 days |

## Tables

| Table | Description |
|---|---|
| `finance.installments.company_id` | the title's company, nullable until the contract step; foreign key `installments_title_company_fkey (title_id, company_id)` → `finance.titles (id, company_id)` `ON DELETE NO ACTION NOT VALID`; `finance.titles` already has `UNIQUE (id, company_id)` (`titles_id_company_key`, from ADR 0016 `20261105130000`). Migrations `20261107130000` and `20261107130300` |
