# Funrural guide due date, #26 slice 5

**Status:** specified (rules decided by the user on 2026-11-27; slices 5a and 5c ready; 5b and 5d wait for the open questions marked) · **Modules:** `finance` (writes), `shared_kernel` (reads `calendar::banking_holidays`; DD-7 may add event fields) · **Company kinds:** as #26 · **Parent:** [purchase-tax-withholding](purchase-tax-withholding.md), [withholding-competence-by-nf](withholding-competence-by-nf.md) · **Tracker:** 3.1.a to 3.1.c (`docs/delivery/directive-tracker.md`)

Rules: [The due date](../../../backend/crates/finance/docs/withholdings.md#the-due-date), [Existing months](../../../backend/crates/finance/docs/withholdings.md#existing-months-operational-2026-11-27), [WithholdingTax](../../../backend/crates/finance/docs/withholdings.md#withholdingtax), [MonthlyWithholding](../../../backend/crates/finance/docs/withholdings.md#monthlywithholding), [Moves](../../../backend/crates/finance/docs/withholdings.md#moves), [Routes](../../../backend/crates/finance/docs/withholdings.md#routes), [production data](../../../backend/docs/production-data.md).

## Problem

The financial clerk pays each month's Funrural guide (DARF) on the 20th of the following month, and earlier when the 20th has no bank service. Today the month's payable is due on the tax's `due_day` of the next month, never moved off a weekend or holiday, so the clerk fixes dates by hand. The withheld-amounts screen shows "Conta de MM/AAAA" from the purchase's date, not the competence, and no due date, so the clerk can't match a row to the guide he pays.

## Decisions (user, 2026-11-27)

| # | Decision |
|---|---|
| U-1 | Competence stays the month of the NF issue date ([withholding-competence-by-nf](withholding-competence-by-nf.md)). |
| U-2 | A competence month's guide is due on the tax's `due_day` (20 for the Funrural) of the following month: competence 11/2026 → 20/12/2026. |
| U-3 | A due day that is not a business day moves to the previous business day; to be confirmed with the accountant, so it is a per-tax setting `due_day_adjustment` (`previous_business_day` default, or `none`), next to `due_day` (rejected: a company setting). |
| U-4 | Calendar: banking (weekends, national holidays, Carnival Monday and Tuesday, Corpus Christi) (rejected: national only). |
| U-5 | The screen shows "Competência 11/2026 · vence 20/12/2026". |
| U-6 | A month is "paid" for the L-2/Q-8 guard only when its guide payable is settled, never because the competence month ended or the due date passed. |
| U-7 | Existing month payables with no settlement at all get their due date recalculated (rejected: keep them); read-only query first (DEV-4), change only after "pode aplicar". |
| U-8 | Tests are named after the rule. |

## Slices

| Slice | Delivers | State |
|---|---|---|
| 5a | the due date of new months by the rule; the per-tax adjustment setting (API and registry screen) | ready |
| 5b | the withheld list shows "Competência · vence" | ready for `ux-ui-designer`; the date's source for a payable moved by hand or split waits for DD-8 (default below) |
| 5c | "paid" only by settlement: ACs and tests over the current guard | ready (already the code's behavior) |
| 5d | recalculation of existing unpaid months (operational) | blocked by DD-2, DD-3, DD-4, DD-9, then the user's "pode aplicar" |

## User stories

- As a financial clerk, I want each month's Funrural payable due on the day the guide is really due (the 20th of the next month, earlier when there's no bank service), so that I don't fix dates by hand and never pay late.
- As an owner, I want the business-day adjustment to be a setting of the tax, so that I can follow what the accountant confirms without a new release.
- As a financial clerk, I want each withheld row to show its competence and its guide's due date, so that I match it to the guide I pay.
- As an owner, I want a month to count as paid only when its guide was actually paid, so that an overdue unpaid month never locks the purchases in it.
- As an owner, I want the unpaid months that already exist to get the right due date, only after I see the list and approve it.

## Acceptance criteria

R-D = [The due date](../../../backend/crates/finance/docs/withholdings.md#the-due-date); R-M = [Moves](../../../backend/crates/finance/docs/withholdings.md#moves); R-E = [Existing months](../../../backend/crates/finance/docs/withholdings.md#existing-months-operational-2026-11-27). Dates checked against the calendar: 20/12/2026 is a Sunday, 20/11/2026 a Friday (Consciência Negra), 20/01/2027 a Wednesday.

### Slice 5a: due date of new months

- **AC-1** (U-2) Given the Funrural with `due_day` 20 and `due_day_adjustment` `none`, when the first priced purchase of competence 11/2026 creates the month, then its `due_on` and its payable's single installment are 20/12/2026 (R-D). Test: `funrural_for_november_is_due_on_december_20th`.
- **AC-2** (U-2) Given `due_day` 20 with either adjustment, when competence 12/2026 is created, then it is due 20/01/2027 (the next year; a business day, so nothing moves) (R-D). Test: `funrural_for_december_is_due_on_january_20th_of_the_next_year`.
- **AC-3** (U-3, U-4) Given `due_day` 20 and `previous_business_day`, when competence 11/2026 is created, then it is due 18/12/2026 (20/12 is a Sunday, 19/12 a Saturday) (R-D). Test: `funrural_due_on_a_weekend_or_holiday_moves_to_the_previous_business_day`.
- **AC-4** (U-3, U-4) Given the same, when competence 10/2026 is created, then it is due 19/11/2026 (20/11/2026 is Consciência Negra) (R-D). Test: `funrural_due_on_a_national_holiday_moves_to_the_previous_business_day`.
- **AC-5** (U-4) Given `previous_business_day`, when `due_day` 9 and competence 01/2027, then it is due 05/02/2027 (09/02 Carnival Tuesday, 08/02 Carnival Monday, then the weekend); when `due_day` 27 and competence 04/2027, then 26/05/2027 (27/05/2027 is Corpus Christi) (R-D). Test: `funrural_due_on_carnival_or_corpus_christi_moves_to_the_previous_business_day`.
- **AC-6** (existing rule, then U-3) Given `due_day` 31, when competence 03/2027, then it is due 30/04/2027 (April's last day, a Friday); when competence 01/2027 with `previous_business_day`, then 26/02/2027 (28/02/2027 is a Sunday); with `none`, 28/02/2027 (R-D). Test: `a_due_day_the_month_lacks_is_its_last_day_then_moved_to_a_business_day`.
- **AC-7** (U-3) Given two taxes of one company, one with `due_day` 20 and `previous_business_day`, the other `due_day` 15 and `none`, when each creates competence 11/2026, then each month's due date follows its own tax: 18/12/2026 and 15/12/2026 (R-D). Test: `funrural_due_day_comes_from_the_company_setting` (the setting is per tax).
- **AC-8** (U-3) Given a tax registered without `due_day_adjustment`, then it is `previous_business_day`; given a tax that existed before the release, then it is `previous_business_day` too. A value other than `none` or `previous_business_day` answers 422 `invalid` on `due_day_adjustment`, "Escolha como ajustar o vencimento em dia sem expediente." (proposed) ([WithholdingTax](../../../backend/crates/finance/docs/withholdings.md#withholdingtax), [Errors](../../../backend/crates/finance/docs/withholdings.md#errors)). Test: `a_new_withholding_tax_moves_its_due_date_to_the_previous_business_day_by_default`.
- **AC-9** (existing rule) Given a month created due 18/12/2026, when later purchases grow or shrink its payable, or the tax's `due_day` or `due_day_adjustment` changes, then its `due_on` and installment date don't change; only months created afterwards use the new setting (until DD-5 says otherwise) (R-D). Test: `a_tax_due_day_change_reaches_only_months_created_after_it`. The hand edit stays covered by `the_month_payable_due_date_moves_by_hand_while_unpaid_and_its_total_stays`.
- **AC-10** (U-3) Given the tax registry screen, then the tax form shows, next to "Dia de vencimento", the choice "Se o vencimento cair em dia sem expediente" with "Antecipar para o dia útil anterior" (default) and "Manter o dia, mesmo sem expediente" (proposed texts; layout by `ux-ui-designer`). Test (frontend): `withholding_tax_form_sets_the_due_date_adjustment`.

### Slice 5b: competence and due date on screen

- **AC-11** (U-5) Given a withheld row of competence 11/2026 whose month's payable is due 18/12/2026, when the clerk opens `/financeiro/impostos-retidos`, then the row shows "Competência 11/2026 · vence 18/12/2026", from the row's `competence` and new `due_on`, instead of "Conta de MM/AAAA" from the purchase date. A row whose month has no payable (`title_id` null) shows "Competência 11/2026" only ([Routes](../../../backend/crates/finance/docs/withholdings.md#routes)). Tests: `withholding_month_shows_competence_and_due_date` (frontend); `purchase_withholdings_rows_carry_their_month_payable_due_date` (backend).
- **AC-12** (default of DD-8, blocked until answered) Given a month payable whose date the clerk moved by hand to 15/12/2026, then the row shows "vence 15/12/2026" (the payable's own date, what the clerk pays by); split into installments, the earliest open installment's date, or the last one's when all are settled.

### Slice 5c: "paid" means settled

- **AC-13** (U-6) Given September's Funrural payable due 20/10/2026, today 27/11/2026, with no settlement, when a September purchase is linked to an October note, then its withholding moves to October: the month is not paid because its competence ended or its due date passed (R-M). Test: `a_month_past_its_due_date_with_nothing_settled_is_not_paid`.
- **AC-14** (U-6; D-9) Given September's payable with one settlement of R$ 10,00 (any part), when the same link would take September below R$ 10,00 withheld, then the move is held, "Mantida no mês já pago"; what was paid is the sum of the settlements on the payable's installments (R-M). Test: `a_month_is_paid_only_when_its_guide_payable_is_settled`.

### Slice 5d: existing months (operational, DEV-4)

- **AC-15** (U-7) Before any change, the user receives a read-only query (`BEGIN READ ONLY; … ROLLBACK;`, no writes) listing every month payable with no settlement whose due date by R-D (its tax's current `due_day` and `previous_business_day`) differs from its current one: company, tax, competence, current and new due date, and whether its date was moved by hand or it has several installments. Months with any settlement are not listed (R-E). Operational, not code.
- **AC-16** (U-7; blocked by DD-2, DD-3, DD-4, DD-9) After the user's "pode aplicar" on that list, exactly the listed months get the new `due_on` and installment date, audited; no amount, installment count, settlement, or other month changes; a month that got a settlement between the list and the run is skipped (R-E). Test (when written through code): `existing_unpaid_month_due_dates_are_recalculated_and_paid_ones_stay`.

## Out of scope

- State and municipal holidays; a calendar per company.
- Changing the competence rule, or the guards of L-2/Q-8 beyond AC-13 and AC-14.
- Generating the DARF itself, or its code of revenue.
- ADR 0028 changes (no contract change to the recompute).

## Open questions

| # | Question | Options | Recommendation | Blocks |
|---|---|---|---|---|
| DD-1 | The user's example "vence 20/12/2026" falls on a Sunday: with the default `previous_business_day` the November guide is due 18/12/2026, and the existing-months recalculation would move November's unpaid payable from 20/12 to 18/12. | (a) keep the default; the screen shows 18/12/2026; (b) start every tax with `none` until the accountant confirms | (a): paying two days early costs nothing, paying late costs a fine | the example's wording; AC-3 |
| DD-2 | An unpaid month whose date the clerk moved by hand: does the recalculation overwrite it? | (a) overwrite; (b) keep it: change only months whose installment date still equals their `due_on` | (b): a hand edit is a deliberate decision; the list shows them apart | 5d |
| DD-3 | An unpaid month payable split into several installments. | (a) skip it and list it for the clerk; (b) move only the last installment; (c) move all by the same days | (a) | 5d |
| DD-4 | How the change is written. `production-data.md` says past records are corrected through usecases (audited), never by a migration recomputing them. | (a) a one-off command calling finance's due-date usecase per month, audited; (b) the clerk edits each date on screen when the list is short; (c) a SQL data migration (against `production-data.md`, needs your explicit approval) | (b) when the list has up to about 10 months, else (a) | 5d |
| DD-5 | Changing a tax's `due_day` or adjustment later: only new months (today's rule), or also the unpaid existing ones? | (a) only new months; (b) also months with no settlement and no hand edit | (b): matches U-7, so a "none" from the accountant fixes the open months at once; the change goes through the usecase, audited | nothing now (built as (a)) |
| DD-6 | When the previous business day falls inside the competence month itself (e.g. `due_day` 1: competence 12/2026 → 01/01/2027, a holiday → 31/12/2026). | (a) allow it; (b) never earlier than the next month: use the next business day instead; (c) restrict `due_day` to a range (e.g. 5 to 31) | (b): a month's guide can't be due before the month ends | rare settings only |
| DD-7 | Does changing `due_day_adjustment` tell the owners (`WithholdingTaxPaymentChanged`, as the due day does)? | (a) yes, the event gains the old and new adjustment (additive `shared_kernel` change); (b) no | (a): it changes when the guide is paid, same risk as the day | 5a's event only |
| DD-8 | Which date the withheld list shows for a month payable moved by hand or split. | (a) the payable's own date (AC-12); (b) the computed `due_on`, ignoring hand edits | (a) | AC-12 |
| DD-9 | A month whose only settlement was reversed: paid for the guard, and "with a settlement" for the recalculation? | (a) not paid and recalculated (settled sum 0); (b) guard by settled sum, but the recalculation skips any settlement row, reversed included; (c) paid and skipped | (b): the guard matches the code; the recalculation stays conservative, as "no settlement at all" | 5d, AC-14 edge |
| DD-10 | The banking calendar has no 31/12 (banks have no public service that day) and no local holidays. | (a) keep it as is; (b) add 31/12 | (a), unless the accountant says otherwise: it only matters for `due_day` 31 in December | nothing |
