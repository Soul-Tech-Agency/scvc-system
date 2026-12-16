# The expense report

The company's expenses for the sócios (ADR 0020, spec `docs/product/features/partner-expense-report.md`, #76; the user's answers Q-1 to Q-11 are all (a)). One company per read: the `Actor`'s, and no parameter names another one.

## Usecase

| Usecase | Who can | Rules |
|---|---|---|
| report | owner or `finance_report:read` | `ExpenseReportUseCase`, `GET /finance/reports/expenses?from=&to=` (both required): see below |

- **Pago** (`paid`) in a range: the settlements not removed of payables not removed in an expense category, by `settled_on`, as `amount + interest − discount`, barter offsets included (and also in `offset_paid`); plus the manual `Out` lançamentos not removed in an expense category, by `occurred_on`. This is the category report's `done`.
- **Venceu** (`due`): the installments of those payables by `due_on`, paid or not, for the period only. The comparisons are on `paid` only.
- **Periods** (`ExpensePeriods`, computed by the server): a calendar month, quarter or year compares with the previous one of the same unit; other dates with the same number of days ending the day before `from`. The year before is the same dates a year earlier, 29 February mapped to 28 February. When the period includes today (Brasília), `compared_until` is today and each comparison is cut to the same number of days, within its own range; the period itself is not cut. At most 366 days, both ends counted.
- **Fixed order for every row** (ADR 0020 D1-6): removed rows are left out; payroll is taken out (a title in `finance.payroll_titles`, `origin = 'employee_payment' OR category.is_payroll`, whatever its status or the category's removal; a manual lançamento whose category `is_payroll`); then the outside categories by `system_key` (`grain_purchase`, `withheld_tax`), whatever their name; the inter-company categories (`intercompany_receivable`, `intercompany_payable`, ADR 0025) are left out entirely, in no line, total or supplier; then `categories`, `total` and the suppliers.
- **`personnel`**: every payroll amount, only when `actor.has(PAYROLL_SUMMARY_READ) || actor.has(PAYROLL_READ)` (no separate owner check: for an assistant connection `app` has already narrowed the `Actor`). Otherwise `null`, and no payroll amount is in any other field. Q-10 (a): this is presentation only, because the category report still shows the payroll categories' totals; the subtraction of the two reports gives Pessoal back.
- **`categories`**: one row per expense category with a non-zero amount in the period or a comparison, removed ones included (`removed: true`), by `paid` descending, then name. **`total`** is the sum of `categories` plus `personnel` when it is not `null`. **`outside`** is never in `total`; each line is `null` when all its amounts are zero.
- **`suppliers`** (owner or `title:read`, otherwise `null`): `top` is the 10 payees with the largest `paid` (ties by name, then id; `payee_name` `null` for a partner the directory no longer finds) with their `previous_paid`; `none` is the manual lançamentos (they have no payee), `null` at zero; `others` is the count and `paid` of the remaining payees with a payment in the period, and the previous `paid` of every payee not in `top`. So `Σ top + none + others` is `total` without `personnel`, for both `paid` and `previous_paid`.
- **Reads, no audit** (AC-19), no cache, no pagination. The assistant reads it as `finance_expense_report_get` (class `read`).

## Forgiven amounts in withheld taxes and payroll (#140)

The `forgiven` block ("Perdoado pelo credor", ADR 0042 amendment #140 A14) puts each forgiven amount in the bucket its payable's `paid` would use, by the payable's category of the moment. A payable in the withheld-taxes category, or a payroll title, is never forgiven (`docs/titles-and-settlements.md`, Waiving a charge or debt), so a non-zero `forgiven.outside.withheld_taxes` or `forgiven.personnel` only comes from a payable forgiven elsewhere and moved there afterwards (or, for payroll, its category turned payroll), which is allowed (user, 2026-12-16, D-34, D-37):

| Rule | Source |
|---|---|
| The row "Impostos retidos repassados" of the block's "Fora do total" is drawn only when `forgiven.outside.withheld_taxes` is not `null`, never in `forgiven.total` | user, 2026-12-16 |
| That row, whenever drawn, carries a mark and a note saying the amount was forgiven in another category and moved afterwards (texts proposed in spec AC-43); no new field is needed, since any amount there came from such a move (the Architect confirms) | user, 2026-12-16 (D-34) |
| The block's "Pessoal" row (only when `forgiven.personnel` is not `null`, the report's payroll gate) carries the same mark and its own note whenever any of its three figures is above 0 (texts proposed in spec AC-47); no new field (the Architect confirms) | user, 2026-12-16 (D-37) |
| A payable moved back out, or a payroll toggle turned off, leaves the row: the report follows the category of the moment | spec AC-44, AC-47 |

## The queries

`ExpenseReportRepository::sums` runs three aggregate statements over one range, grouped by category, payroll flag and payee: settlements, manual transactions, and, for the period only, installments. Each runs with `persistent(false)`, so Postgres plans it with its real parameters (ADR 0020 D3-2). Each range is its own scan (D3-3): at most the period, the previous range and the year before, once when those two are equal (a calendar year).

`finance.installments.company_id` (ADR 0020 D3-1, D4-1 to D4-3) is filled by the only production writer, `unit_of_work.rs` `insert_installments`, from the title; the composite foreign key `(title_id, company_id)` → `finance.titles (id, company_id)` refuses another company's id. A test fails when any `INSERT INTO finance.installments` in the workspace lacks the column (except the old-shape fixtures of migration tests).

## Pending (do not implement until defined)

The release is decoupled (ADR 0020 Delta 5): R1 ships the expand step, the writer and the backfill job, and the installments statement filters through `t.company_id`. After the backfill and the contract step, a follow-up:

1. **Backfill**: `app backfill-installment-companies [--batch 5000..10000] [--pause-ms 500]` (keyset by `(title_id, number)`, one transaction per batch, idempotent; exits with an error while rows are left). The WAL/replica-lag pauses are DevOps's, with the DBA's threshold. Gate: `SELECT count(*) FROM finance.installments WHERE company_id IS NULL` is 0. Counting production needs the user's authorization.
2. **Contract** (only when no old instance is running): `CHECK (company_id IS NOT NULL) NOT VALID`, `VALIDATE`, `SET NOT NULL`, drop the check; `VALIDATE` the foreign key; `CREATE INDEX CONCURRENTLY installments_company_due_idx (company_id, due_on)` with the invalid-index gate. Timestamps reserved by the DBA: 20261107140000 to 20261107140300.
3. **Switch** the installments statement to `i.company_id = $1`, with the DBA's new measurement.
4. `installments_due_idx` stays until the category report (`category_repository.rs`), `queries.rs` and `title_repository.rs` also filter by `company_id`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `invalid` (`to`) | 422 | A data final não pode ser antes da inicial. | `to < from` |
| `invalid` (`to`) | 422 | Escolha um período de até um ano. | more than 366 days |

## Tables

| Table | Description |
|---|---|
| `finance.installments.company_id` | the title's company, nullable until the contract step; foreign key `installments_title_company_fkey (title_id, company_id)` → `finance.titles (id, company_id)` `ON DELETE NO ACTION NOT VALID`; `finance.titles` already has `UNIQUE (id, company_id)` (`titles_id_company_key`, from ADR 0016 `20261105130000`). Migrations `20261107130000` and `20261107130300` |
