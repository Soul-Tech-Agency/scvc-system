# staff: expected hours

The hours a registered employee should work, beside the ones he did. Spec: `docs/product/features/expected-hours.md` (#170); slice 1 is built: the schedule, the national holidays and the difference.

**It only shows the difference** (user, 2026-12-29, FOL-P7). It is never called overtime, never reaches a payment, and publishes no event. Tolerance, overtime, night hours and the hour bank wait for the accountant. The system never calls a day "Falta": only a person does.

## WorkSchedule

| Field | Type | Rules |
|---|---|---|
| company_id, employee_id | `Uuid` | a registered employee of the company (`only_registered`) |
| starts_on | `NaiveDate` | its key, with the employee: setting the same day again replaces it |
| minutes | `[i32; 7]` | from Monday to Sunday, 0 to 1,440 each; no entry or exit times |

The one in force on a day is the latest already started. One with every day at 0 ends the expected hours. "Mudar tipo" starts another record, without schedules.

## What a day expects

`ExpectedHours::of_month` answers, for each day:

- nothing (`null`) without a schedule in force, before the admission, or after the termination;
- 0 on a national holiday (`shared_kernel::calendar::national_holidays`: no Carnival, Corpus Christi, or city holiday);
- the weekday's minutes otherwise.

The sheet compares it with the punches (`SheetDay`, `TimeSheet::totals`):

- **A day is over** when it is before Brasília's today and no Entrada of it is in progress. Before that it has no difference.
- **Difference:** the day's worked minutes less the expected ones, with no rounding. An incomplete day counts its closed pairs, and a night shift counts on the day of its Entrada, as in the hours.
- **Situation:** `holiday`, or `missing` ("Sem marcação"): a day over that expects hours and has no punch, a disregarded one apart.
- **Totals:** until the last day before the first one not over, `null` when nothing was expected until then. They sum only the days with expected hours, so the difference is always worked less expected; `total_minutes` stays the whole month's.

## A closed month keeps its numbers

`set` and `remove` are refused (`month_closed`) when a day of a closed month would expect something else, and accepted when none would, whatever the first day. The message has the latest month that would change and the first day after every closed one. The write locks the employee's row and compares his closed months and schedules with the ones the check read: a difference is a 409 `conflict`.

## Usecases and routes

| Usecase | Who can | Route |
|---|---|---|
| list | owner or `time_punch:read`, an integration key too | `GET /employees/{id}/work-schedules`, newest first, not paginated |
| set | owner or `time_punch:update`, never an integration key | `PUT /employees/{id}/work-schedules/{yyyy-mm-dd}` with `minutes`; the same values again write nothing |
| remove | as `set` | `DELETE /employees/{id}/work-schedules/{yyyy-mm-dd}` (204): its days go back to the schedule before it, or to none |

`GET /employees/{id}/time-sheets/{yyyy-mm}` and the employee's own sheet carry `expected_minutes`, `difference_minutes` and `situation` on each day, and `totals`. The assistant reads and writes none of it (`closed`).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `only_registered` | 422 | Só funcionário registrado tem horário previsto e ausências. | `set` for a diarista or a PJ |
| `month_closed` | 422 | O ponto de {mm/aaaa} já está fechado, e este horário mudaria esse mês. Comece em {dd/mm/aaaa} ou peça ao dono para reabrir o mês. | `set` or `remove` that would change a closed month |
| `invalid` (`minutes`) | 422 | Informe de 0h00 a 24h00 em cada dia. | not 7 amounts, or one out of 0 to 1,440 |

## Audit

`staff.employee.work_schedule_set` and `staff.employee.work_schedule_remove`, on the employee, with the schedule before and after. The first day and the minutes are personal fields, and the record is readable with `time_punch:read`.

## Table

`staff.work_schedules`: primary key `(employee_id, starts_on)`; `minutes`, 7 integers with their `CHECK`; `saved_by`, `saved_at`; `removed_by`, `removed_at` (a removed one keeps its row until the day is set again). It goes with the employee's row (`ON DELETE CASCADE`), so a version that doesn't know the table still purges.
