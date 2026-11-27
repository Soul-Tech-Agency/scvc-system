# Funrural guide due date, #26 slice 5

**Status:** ready (rules decided by the user on 2026-11-27; DD-1 to DD-10 answered the same day; one edge, DD-11, keeps its safe default) · **Modules:** `finance` (writes), `shared_kernel` (reads `calendar::banking_holidays`; `WithholdingTaxPaymentChanged` gains the old and new adjustment, additive), `notification` (the owners' message names the adjustment) · **Company kinds:** as #26 · **Parent:** [purchase-tax-withholding](purchase-tax-withholding.md), [withholding-competence-by-nf](withholding-competence-by-nf.md) · **Tracker:** 3.1.a to 3.1.c (`docs/delivery/directive-tracker.md`)

Rules: [The due date](../../../backend/crates/finance/docs/withholdings.md#the-due-date), [Changing the setting](../../../backend/crates/finance/docs/withholdings.md#changing-the-setting), [Existing months](../../../backend/crates/finance/docs/withholdings.md#existing-months-operational-2026-11-27), [The owners are told](../../../backend/crates/finance/docs/withholdings.md#the-owners-are-told), [WithholdingTax](../../../backend/crates/finance/docs/withholdings.md#withholdingtax), [MonthlyWithholding](../../../backend/crates/finance/docs/withholdings.md#monthlywithholding), [Moves](../../../backend/crates/finance/docs/withholdings.md#moves), [Routes](../../../backend/crates/finance/docs/withholdings.md#routes), [production data](../../../backend/docs/production-data.md).

## Problem

The financial clerk pays each month's Funrural guide (DARF) on the 20th of the following month, and earlier when the 20th has no bank service. Today the month's payable is due on the tax's `due_day` of the next month, never moved off a weekend or holiday, so the clerk fixes dates by hand. The withheld-amounts screen shows "Conta de MM/AAAA" from the purchase's date, not the competence, and no due date, so the clerk can't match a row to the guide he pays.

## Decisions (user, 2026-11-27)

| # | Decision |
|---|---|
| U-1 | Competence stays the month of the NF issue date ([withholding-competence-by-nf](withholding-competence-by-nf.md)). |
| U-2 | A competence month's guide is due on the tax's `due_day` (20 for the Funrural) of the following month. |
| U-3 | A due day that is not a business day moves to the previous business day; to be confirmed with the accountant, so it is a per-tax setting `due_day_adjustment` (`previous_business_day` default, or `none`), next to `due_day` (rejected: a company setting). |
| U-4 | Calendar: banking (weekends, national holidays, Carnival Monday and Tuesday, Corpus Christi) (rejected: national only). |
| U-5 | The screen shows "Competência {mm/aaaa} · vence {dd/mm/aaaa}". |
| U-6 | A month is "paid" for the L-2/Q-8 guard only when its guide payable is settled, never because the competence month ended or the due date passed. |
| U-7 | Existing months with no settlement get the right due date, after a read-only list (DEV-4) and the user's "pode aplicar". |
| U-8 | Tests are named after the rule. |
| DD-1 | (a) The default stays `previous_business_day`: November 2026's guide is due 18/12/2026 (20/12 is a Sunday) (rejected: start every tax on `none`). |
| DD-2 | (a) Recalculation also overwrites an unpaid month's date moved by hand (rejected: keep hand edits). |
| DD-3 | (a) An unpaid existing month payable split into several installments is skipped and listed apart for the clerk. |
| DD-4 | (b) Existing months are corrected by the finance clerk on screen; the system only lists them, through a read-only query to the user first (rejected: a one-off command; a SQL data migration). |
| DD-5 | (b) Changing a tax's due day or adjustment also recalculates its existing months with no settlement, hand-edited dates included. |
| DD-6 | (b) A due date never falls before the month after the competence: when the previous business day would, the next business day is used. |
| DD-7 | (a) Changing the adjustment publishes `WithholdingTaxPaymentChanged` with the old and new rule (additive `shared_kernel` change). |
| DD-8 | (a) The withheld list shows the payable's own date: the earliest open installment, or the last one when all are settled. |
| DD-9 | (b) The guard uses the settled sum (a month whose settlements were all reversed is not paid); a recalculation skips any month that ever had a settlement row and lists it apart. |
| DD-10 | (a) The banking calendar stays as is: no 31/12, no state or local holidays, unless the accountant asks. |

## Slices

| Slice | Delivers | State |
|---|---|---|
| 5a | the due date of new months by the rule; the per-tax adjustment setting (API and registry screen); the owners told of an adjustment change | ready |
| 5b | the withheld list shows "Competência · vence" with the payable's own date | ready for `ux-ui-designer`, then backend and frontend |
| 5c | "paid" only by a settled sum: ACs and tests over the current guard | ready |
| 5d | a tax's setting change recalculates its existing unsettled months | ready (the split case keeps its dates, DD-11) |
| 5e | existing months at the release: read-only list, the clerk corrects on screen | operational, no code; after the release of 5a |

## User stories

- As a financial clerk, I want each month's Funrural payable due on the day the guide is really due (the 20th of the next month, earlier when there's no bank service), so that I don't fix dates by hand and never pay late.
- As an owner, I want the business-day adjustment to be a setting of the tax, and to be told when anyone changes it, so that I can follow what the accountant confirms without a new release and no one moves the guide's date unseen.
- As an owner, I want changing the tax's due day or adjustment to fix the months not yet paid, so that the open guides follow the new rule at once.
- As a financial clerk, I want each withheld row to show its competence and its guide's due date, so that I match it to the guide I pay.
- As an owner, I want a month to count as paid only when its guide was actually paid, so that an overdue unpaid month never locks the purchases in it.
- As an owner, I want to see the list of existing months whose date is wrong before the clerk corrects them.

## Acceptance criteria

R-D = [The due date](../../../backend/crates/finance/docs/withholdings.md#the-due-date); R-C = [Changing the setting](../../../backend/crates/finance/docs/withholdings.md#changing-the-setting); R-O = [The owners are told](../../../backend/crates/finance/docs/withholdings.md#the-owners-are-told); R-M = [Moves](../../../backend/crates/finance/docs/withholdings.md#moves); R-E = [Existing months](../../../backend/crates/finance/docs/withholdings.md#existing-months-operational-2026-11-27). Dates checked against the calendar: 20/12/2026 is a Sunday, 20/11/2026 a Friday (Consciência Negra), 15/11/2026 a Sunday (Proclamação da República), 31/12/2026 a Thursday, 20/01/2027 a Wednesday, 01/01/2027 a Friday.

### Slice 5a: due date of new months

- **AC-1** (U-2) Given the Funrural with `due_day` 20 and `due_day_adjustment` `none`, when the first priced purchase of competence 11/2026 creates the month, then its `due_on` and its payable's single installment are 20/12/2026 (R-D). Test: `funrural_for_november_is_due_on_december_20th`.
- **AC-2** (U-2) Given `due_day` 20 with either adjustment, when competence 12/2026 is created, then it is due 20/01/2027 (the next year; a business day, so nothing moves) (R-D). Test: `funrural_for_december_is_due_on_january_20th_of_the_next_year`.
- **AC-3** (U-3, U-4, DD-1) Given `due_day` 20 and `previous_business_day`, when competence 11/2026 is created, then it is due 18/12/2026 (20/12 is a Sunday, 19/12 a Saturday) (R-D). Test: `funrural_due_on_a_weekend_or_holiday_moves_to_the_previous_business_day`.
- **AC-4** (U-3, U-4) Given the same, when competence 10/2026 is created, then it is due 19/11/2026 (20/11/2026 is Consciência Negra) (R-D). Test: `funrural_due_on_a_national_holiday_moves_to_the_previous_business_day`.
- **AC-5** (U-4, DD-10) Given `previous_business_day`: `due_day` 9, competence 01/2027 → 05/02/2027 (09/02 Carnival Tuesday, 08/02 Carnival Monday, then the weekend); `due_day` 27, competence 04/2027 → 26/05/2027 (27/05/2027 is Corpus Christi); `due_day` 31, competence 11/2026 → 31/12/2026 (31/12 is not a holiday in this calendar) (R-D). Test: `funrural_due_on_carnival_or_corpus_christi_moves_to_the_previous_business_day`.
- **AC-6** (existing rule, then U-3) Given `due_day` 31, when competence 03/2027, then it is due 30/04/2027 (April's last day, a Friday); when competence 01/2027 with `previous_business_day`, then 26/02/2027 (28/02/2027 is a Sunday); with `none`, 28/02/2027 (R-D). Test: `a_due_day_the_month_lacks_is_its_last_day_then_moved_to_a_business_day`.
- **AC-7** (DD-6) Given `due_day` 1 and `previous_business_day`, when competence 12/2026 is created, then it is due 04/01/2027 (Monday): 01/01/2027 is a holiday, the previous business day, 31/12/2026, is in the competence month, so the next business day is used (02 and 03/01 are the weekend). With `none`, 01/01/2027 (R-D). Test: `a_due_date_never_falls_in_its_competence_month_and_moves_to_the_next_business_day`.
- **AC-8** (U-3) Given two taxes of one company, one with `due_day` 20 and `previous_business_day`, the other `due_day` 15 and `none`, when each creates competence 11/2026, then each month's due date follows its own tax: 18/12/2026 and 15/12/2026 (R-D). Test: `funrural_due_day_comes_from_the_company_setting` (the setting is per tax).
- **AC-9** (U-3, DD-1) Given a tax registered without `due_day_adjustment`, then it is `previous_business_day`; given a tax that existed before the release, then it is `previous_business_day` too. A value other than `none` or `previous_business_day` answers 422 `invalid` on `due_day_adjustment`, "Escolha como ajustar o vencimento em dia sem expediente." (proposed) ([WithholdingTax](../../../backend/crates/finance/docs/withholdings.md#withholdingtax), [Errors](../../../backend/crates/finance/docs/withholdings.md#errors)). Test: `a_new_withholding_tax_moves_its_due_date_to_the_previous_business_day_by_default`.
- **AC-10** (existing rule) Given a month created due 18/12/2026, when later purchases grow or shrink its payable, then its `due_on` and installment date don't change (R-D). Test: `a_month_payable_due_date_stays_when_purchases_grow_or_shrink_it`. The hand edit stays covered by `the_month_payable_due_date_moves_by_hand_while_unpaid_and_its_total_stays`.
- **AC-11** (DD-7) Given the Funrural with `previous_business_day`, when a member changes it to `none` (and nothing else), then `WithholdingTaxPaymentChanged` is published in the same transaction with the old and the new adjustment (payee and day unchanged), and the owners are told by e-mail and WhatsApp. An event stored before the new fields still reads (R-O). Tests: `a_due_day_adjustment_change_tells_the_owners`; `a_withholding_tax_payment_changed_event_without_adjustment_still_reads`.
- **AC-12** (U-3) Given the tax registry screen, then the tax form shows, next to "Dia de vencimento", the choice "Se o vencimento cair em dia sem expediente" with "Antecipar para o dia útil anterior" (default) and "Manter o dia, mesmo sem expediente" (proposed texts; layout by `ux-ui-designer`). Test (frontend): `withholding_tax_form_sets_the_due_date_adjustment`.

### Slice 5b: competence and due date on screen

- **AC-13** (U-5, DD-8) Given a withheld row of competence 11/2026 whose month's payable has one open installment due 18/12/2026, when the clerk opens `/financeiro/impostos-retidos`, then the row shows "Competência 11/2026 · vence 18/12/2026", from the row's `competence` and new `due_on`, instead of "Conta de MM/AAAA" from the purchase date. A row whose month has no payable (`title_id` null) shows "Competência 11/2026" only ([Routes](../../../backend/crates/finance/docs/withholdings.md#routes)). Tests: `withholding_month_shows_competence_and_due_date` (frontend); `purchase_withholdings_rows_carry_their_month_payable_due_date` (backend).
- **AC-14** (DD-8) Given a month payable whose date the clerk moved by hand to 15/12/2026, then `due_on` is 15/12/2026. Given one split into installments due 10/12 and 18/12/2026, then `due_on` is 10/12/2026 while the first is open, 18/12/2026 once the first is settled, and 18/12/2026 (the last) when both are settled (R-D). Test: `purchase_withholdings_due_on_is_the_earliest_open_installment_or_the_last_when_all_are_settled`.

### Slice 5c: "paid" means settled

- **AC-15** (U-6) Given September's Funrural payable due 20/10/2026, today 27/11/2026, with no settlement, when a September purchase is linked to an October note, then its withholding moves to October: the month is not paid because its competence ended or its due date passed (R-M). Test: `a_month_past_its_due_date_with_nothing_settled_is_not_paid`.
- **AC-16** (U-6) Given September's payable with one settlement of R$ 10,00 (any part), when the same link would take September below R$ 10,00 withheld, then the move is held, "Mantida no mês já pago"; what was paid is the sum of the settlements on the payable's installments (R-M). Test: `a_month_is_paid_only_when_its_guide_payable_is_settled`.
- **AC-17** (DD-9) Given September's payable whose only settlement, R$ 10,00, was reversed (settled sum R$ 0,00), when the same link is made, then the move happens: the month is not paid (R-M). Test: `a_month_whose_settlements_were_all_reversed_is_not_paid`.

### Slice 5d: changing the setting recalculates existing months

- **AC-18** (DD-5) Given the Funrural with `due_day` 20 and `previous_business_day`, and its months 10/2026 (one installment, due 19/11/2026, overdue, never settled) and 11/2026 (one installment, due 18/12/2026, never settled), when a member changes the adjustment to `none`, then in the same transaction both months' `due_on` and installment dates become 20/11/2026 and 20/12/2026; nothing else changes (amounts, installments, payee); months created afterwards use `none` (R-C). Test: `a_due_day_adjustment_change_recalculates_the_tax_months_never_settled`.
- **AC-19** (DD-5) Given the same months with `previous_business_day`, when the `due_day` changes from 20 to 15, then they become 13/11/2026 (15/11/2026 is a Sunday and a holiday) and 15/12/2026 (R-C). Test: `a_due_day_change_recalculates_the_tax_months_never_settled`.
- **AC-20** (DD-2, DD-5) Given month 11/2026 whose installment the clerk moved by hand to 10/12/2026, when the setting changes, then the hand-moved date is overwritten by the computed one (R-C). Test: `a_tax_setting_change_overwrites_a_due_date_moved_by_hand_while_never_settled`.
- **AC-21** (DD-9, DD-5) Given month 09/2026 whose payable has a settlement, or had one that was reversed, when the setting changes, then its `due_on` and installment dates stay (R-C). Test: `a_tax_setting_change_keeps_the_dates_of_a_month_that_ever_had_a_settlement`.
- **AC-22** (DD-11 default) Given month 11/2026 never settled whose payable is split into two installments, when the setting changes, then its dates stay until DD-11 is answered (R-C). Test: `a_tax_setting_change_keeps_the_dates_of_a_month_split_into_installments`.
- **AC-23** (existing rule) Given a change of the tax's payee only, then no existing month changes (only new months take the new payee); each month recalculated by AC-18 to AC-20 gets its audit record, with the tax update as cause (R-C). Test: `a_payee_change_reaches_only_months_created_after_it`.

### Slice 5e: existing months at the release (operational, DEV-4)

- **AC-24** (U-7, DD-2, DD-3, DD-4, DD-9) After 5a is released and before anything is touched, the user receives a read-only query (`BEGIN READ ONLY; … ROLLBACK;`, no writes) listing, per company and tax, the month payables whose date differs from the one The due date gives (current `due_day`, `previous_business_day`), in three parts: **to correct** (never had a settlement row, one installment, hand-moved dates included), **several installments** (never settled, split; listed apart), and **ever settled** (any settlement row, reversed included; listed apart). Each row: company, tax, competence, current installment date, computed date; no producer data (R-E). Operational, not code.
- **AC-25** (DD-4) After the user's "pode aplicar" on that list, the finance clerk moves each "to correct" installment to its computed date on screen, through the existing title edit (audited); the system writes nothing by itself; the other two parts are left to the clerk's judgement (R-E). Operational, not code; the hand edit stays covered by `the_month_payable_due_date_moves_by_hand_while_unpaid_and_its_total_stays`.

## Out of scope

- State and municipal holidays, 31/12, a calendar per company (DD-10).
- Changing the competence rule, or the guards of L-2/Q-8 beyond AC-15 to AC-17.
- Generating the DARF itself, or its revenue code.
- A screen listing the existing months to correct (DD-4: the read-only query is the list).
- ADR 0028 changes (no contract change to the recompute).

## Open questions

| # | Question | Options | Recommendation | Blocks |
|---|---|---|---|---|
| DD-11 | When a tax's due day or adjustment changes (DD-5), an existing month never settled whose payable is split into several installments. | (a) keep its dates (as DD-3 does for existing months); (b) move every installment by the same number of days; (c) move only the last | (a): a split is the clerk's deliberate choice; built as (a) until answered | AC-22 only |
