# staff: expected hours

The hours a registered employee should work, beside the ones he did. Spec: `docs/product/features/expected-hours.md` (#170); slices 1 to 3 are built: the schedule, the national holidays, the absences, the difference, the day view, the notice and the export.

**It only shows the difference** (user, 2026-12-29, FOL-P7). It is never called overtime, never reaches a payment, and publishes no event. Tolerance, overtime, night hours and the hour bank wait for the accountant. The system never calls a day "Falta": only a person does.

## WorkSchedule

| Field | Type | Rules |
|---|---|---|
| company_id, employee_id | `Uuid` | a registered employee of the company (`only_registered`) |
| starts_on | `NaiveDate` | its key, with the employee: setting the same day again replaces it |
| minutes | `[i32; 7]` | from Monday to Sunday, 0 to 1,440 each; no entry or exit times |
| saved_at | `DateTime<Utc>` | when it was last saved, to the microsecond; `updated_at` in the API |

The one in force on a day is the latest already started. One with every day at 0 ends the expected hours. "Mudar tipo" starts another record, without schedules and absences.

## Absence

Whole days in a row, with what a person says about them. **Nothing else is asked or kept: no reason, no text, no file** (AC-8), as a reason can be about his health.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | |
| company_id, employee_id | `Uuid` | a registered employee of the company (`only_registered`) |
| kind | `AbsenceKind` | `Vacation` "Férias", `DayOff` "Folga" (also for Carnival, Corpus Christi and city holidays), `JustifiedAbsence` "Falta justificada", `Absence` "Falta" |
| starts_on, ends_on | `NaiveDate` | both included; the last not before the first; past or coming |

- No two of the same employee share a day (`absence_overlaps`).
- It is never changed: a wrong one is removed and registered again.
- A punch during one is accepted and counts.

## What a day expects

`ExpectedHours::of_month` answers, for each day:

- nothing (`null`) without a schedule in force, before the admission, or after the termination. Out of the employment an absence doesn't count either: vacation from 19/10 to 30/10 with the last day on 23/10 is 5 days, while the month's `absences` keep the whole record;
- 0 on a national holiday (`shared_kernel::calendar::national_holidays`: no Carnival, Corpus Christi, or city holiday), on vacation, and on a day off;
- the weekday's minutes otherwise, "Falta" and "Falta justificada" included.

The sheet compares it with the punches (`SheetDay`, `TimeSheet::totals`):

- **A day is over** when it is before Brasília's today and no Entrada of it is in progress. Before that it has no difference.
- **Difference:** the day's worked minutes less the expected ones, with no rounding. An incomplete day counts its closed pairs, and a night shift counts on the day of its Entrada, as in the hours.
- **Situation,** the first that applies: the kind of the absence that covers the day, coming days and days without a schedule included, except "Falta" and "Falta justificada" on a day that expects 0 (a Sunday, a holiday); `holiday`; `missing` ("Sem marcação"): a day over that expects hours and has no punch, a disregarded one apart.
- **Totals:** until the last day before the first one not over, `null` when nothing was expected and no absence was registered until then. The hours sum only the days with expected hours, so the difference is always worked less expected, and are `null` when there are only absences; `total_minutes` stays the whole month's. The days of each situation are counted one by one, so vacation and days off count their Sundays.

## A closed month keeps its numbers

- **A schedule** is refused (`month_closed`), set or removed, when a day of a closed month would expect something else, and accepted when none would, whatever the first day. The message names every month that would change, and the first day after every closed one.
- **An absence** is refused (`month_closed`), registered or removed, with any day in a closed month.
- **The employee's dates**, changed by an admission, a termination (set, moved or undone) or "Mudar tipo", are refused (`month_closed`) when a day of a closed month would expect something else or gain or lose an absence, and accepted when none would. A day at 0h00 that no holiday or absence explains says no more than a day out of the employment: João works from Monday to Friday and leaves on Friday 29/01/2027, and January, already closed, accepts it. The message names every month that would change.
- **Removing him** is refused with any closed month (`employee_has_records`): his signed sheet would no longer open.

Both messages are in `docs/employees.md`. The check is `keep_closed_months`, under the lock of his row.

Every write of a schedule or an absence locks the employee's row and compares his record's version, closed months, schedules and absences with the ones the check read: a difference is a 409 `conflict`. So does the closing with his record, punches, schedules and absences as they were before the sheet it checked (`SheetRead`).

**Nobody erases a schedule he hasn't seen.** Setting or removing one takes the `updated_at` that the person had read, `null` when that day had none: another one is a 409 `conflict`. Without the field nothing is compared, for the pages opened before it existed. The same minutes again answer the stored schedule whatever was sent, so a retry after a lost answer isn't refused. An absence needs none of it, as it is never changed.

## Usecases and routes

| Usecase | Who can | Route |
|---|---|---|
| list schedules | owner or `time_punch:read`, an integration key too | `GET /employees/{id}/work-schedules`, newest first, not paginated |
| set schedule | owner or `time_punch:update`, never an integration key | `PUT /employees/{id}/work-schedules/{yyyy-mm-dd}` with `minutes` and the optional `updated_at`; the same minutes again write nothing |
| remove schedule | as setting one | `DELETE /employees/{id}/work-schedules/{yyyy-mm-dd}` (204), with the optional `?updated_at=`: its days go back to the schedule before it, or to none |
| register absence | as setting a schedule | `POST /employees/{id}/absences` (201) with `kind`, `starts_on`, `ends_on`; any other field is a 400 |
| remove absence | as setting a schedule | `DELETE /absences/{id}` (204) |

`GET /employees/{id}/time-sheets/{yyyy-mm}` and the employee's own sheet carry `expected_minutes`, `difference_minutes`, `situation` and `absence_id` on each day, `absences` (those with a day in the month) and `totals`; there is no other list of absences. The assistant reads and writes none of it (`closed`), and doesn't see their records in the audit (`EMPLOYEE_ROUTES` and `EMPLOYEE_ACTIONS` in `backend/mcp/src/privacy.rs`).

- **The day view** (`GET /time-sheets/day`) has each employee's `situation` on that day, as in his sheet.
- **The bell** tells the others who manage the time clock that someone changed his own schedule or absences (`own_expected_changes`, see The notices in `docs/time-clock.md`).
- **An integration key gets the hours alone** (`told_of_absences`), because "Falta justificada" can hint at someone's health and the keys in use were made before absences existed: `absences` and `situations` empty, `situation` and `absence_id` `null` (a holiday and a missing punch too, or what is hidden could be told from what is not), no `totals` when there are only absences, and nothing in `own_expected_changes`. The audit hides the kind and the days of an absence from it as well (Protected values in `crates/audit/CLAUDE.md`).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `only_registered` | 422 | Só funcionário registrado tem horário previsto e ausências. | a schedule or an absence for a diarista or a PJ |
| `month_closed` | 422 | O ponto de {mm/aaaa} já está fechado, e este horário mudaria esse mês. Comece em {dd/mm/aaaa} ou peça ao dono para reabrir o mês. | a schedule set or removed that would change a closed month; with several, "O ponto de 08/2026 e 09/2026 já está fechado, e este horário mudaria esses meses. […] reabrir os meses." |
| `month_closed` | 422 | Este mês já foi fechado. Para ajustar, o dono precisa reabrir o mês. | an absence with a day in a closed month |
| `absence_overlaps` | 422 | Já existe uma ausência em {dd/mm/aaaa}. Remova a outra antes. | an absence on a day of another one; the first day they share |
| `invalid` (`minutes`) | 422 | Informe de 0h00 a 24h00 em cada dia. | not 7 amounts, or one out of 0 to 1,440 |
| `invalid` (`kind`, `starts_on`, `ends_on`) | 422 | Escolha o tipo. / Informe o primeiro dia. / Informe o último dia. / O último dia não pode ser antes do primeiro. | an absence without a field, or with the days inverted |

## Audit

`staff.employee.work_schedule_set`, `staff.employee.work_schedule_remove`, `staff.employee.absence_register` and `staff.employee.absence_remove`, on the employee, with the schedule or the absence before and after. The first day and the minutes, and the kind and the days, are personal fields, and the records are readable with `time_punch:read`.

## Tables

- `staff.work_schedules`: primary key `(employee_id, starts_on)`; `minutes`, 7 integers with their `CHECK`; `saved_by`, `saved_at`; `removed_by`, `removed_at` (a removed one keeps its row until the day is set again).
- `staff.absences`: `kind`, `starts_on` and `ends_on` with their `CHECK`s; `created_by`, `created_at`; `removed_by`, `removed_at` (a removed one keeps its row). That no two share a day is checked under the employee's lock, not by the database.

Both go with the employee's row (`ON DELETE CASCADE`), so a version that doesn't know the tables still purges.
