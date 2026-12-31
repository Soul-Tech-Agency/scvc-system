# staff: time clock

Decided by the user: the paper time clock becomes digital. Each employee punches on his own phone and sees his own punches. At the end of the month a printed sheet is signed by the employee, agreeing. Each punch will also carry a photo checked by AI, in a second slice (`docs/face-check.md`).

## Legal frame

- **CLT art. 74 §2:** time records are mandatory only above 20 workers per establishment. The cerealista and the farm have 3 registered employees each, so the record is the company's choice, as the paper sheet is today. Diaristas (day laborers) may punch too (see Employee in `docs/employees.md`); whether they count towards the 20 is for the accountant (see `CLAUDE.md`).
- **Portaria MTP 671/2021** regulates electronic time records (REP-C, REP-A, and REP-P, a program registered at the INPI, with the AFD and AEJ files and a receipt per punch). This module is an **internal control, not a REP-P**: the monthly sheet signed by the employee is the record, as with paper, and no screen calls it "REP" or claims compliance with the Portaria. Whether a company with up to 20 workers may do so is to be confirmed with the accountant or a labor lawyer (see `CLAUDE.md`).
- The punch time is always the server's, never the phone's. There is signal where the employees work, so there is no offline punch: without a connection, no punch, and the manager adds the missing one with a reason.

## Entities

### TimePunch

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| employee_id | `Uuid` | an employee of the company |
| punched_at | `DateTime<Utc>` | its current time: for the employee's own punch, the server's time when it arrives; for a punch a manager adds or changes, the time typed (to the minute), not in the future, on a day between the employee's `admitted_on` and `terminated_on` (Brasília). A Saída after `terminated_on` (a night shift ending the morning after his last day) can be neither punched nor added: the manager extends `terminated_on` first (see Terminating in `docs/employees.md`), then adds it |
| origin | `PunchOrigin` | `Employee` (his own punch) or `Manager` (added by a manager) |
| disregarded | `bool` | set by a `Disregard` adjustment; a disregarded punch leaves the pairs and the hours, and stays on the sheet as "Desconsiderado" |
| choice | `Option<RoleChoice>` | the role the employee picked against the suggestion, and the office's check of it (see The employee's choice); `None` for every punch before it existed |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |

The face check's fields are in `docs/face-check.md`. A punch is never removed or purged by a usecase: a wrong one is disregarded.

### TimePunchAdjustment

One change a manager made to a punch, so its history keeps the original.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| punch_id | `Uuid` | |
| kind | `AdjustmentKind` | `Add` (the punch was added by a manager), `Change` (its time changed), or `Disregard` |
| before | `Option<DateTime<Utc>>` | the time before a `Change`; `None` for the others |
| after | `Option<DateTime<Utc>>` | the time after an `Add` or a `Change`; `None` for `Disregard` |
| reason | `String` | required, at least 3 characters ("Informe o motivo do ajuste."); see Text fields in `CLAUDE.md` |
| adjusted_by | `Uuid` | the user |
| created_at | `DateTime<Utc>` | set in `new` |

A punch with an `Add` or a `Change` shows "Ajustado", with who, when, and why; the employee sees the same.

### TimeSheetClosing

A month closed after the employee signed its printed sheet.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| employee_id | `Uuid` | |
| month | `NaiveDate` | the first day of the month; only a month already ended (`DomainError::Rule` with code `month_not_ended`); one closing not reopened per employee and month (`month_already_closed`) |
| signed_on | `NaiveDate` | the day the employee signed the sheet; not before the month's last day, not in the future |
| closed_by | `Uuid` | the user |
| created_at | `DateTime<Utc>` | set in `new` |
| reopened_at | `Option<DateTime<Utc>>` | set by `reopen`, with `reopened_by` and `reopen_reason` (required, see Text fields in `CLAUDE.md`); a reopened month can be closed again, with a new closing |

### Value objects

- `PunchOrigin`: `Employee` or `Manager`. Stored as `employee` / `manager`.
- `AdjustmentKind`: `Add`, `Change`, or `Disregard`. Stored as `add` / `change` / `disregard`.

## Pairs and hours

- **Pairs:** an employee's punches not disregarded, in the order of `punched_at`, form pairs, regardless of the day. The first is an `Entrada`. The next punch is its `Saída` when it comes at most 24 hours after it. Otherwise the Entrada stays open and that punch is a new Entrada. After a Saída, the next punch is an Entrada. That is the suggestion; the employee may pick the other role (see The employee's choice). Decided by the user: shifts over 12 hours happen. The window is the same for every company: no shift lasts a whole day, so a setting would add nothing.
- **The employee's choice (FOL-08, user 2026-12-29):** the screen shows the suggestion and lets him pick the other role. Only a choice different from the suggestion at the server's time is stored (`chosen_role`), so the punches without one keep following the order. It decides the pair at once and is marked "Conferir":
  - an Entrada he picked, with another Entrada open, leaves that one incomplete and starts a new pair;
  - a Saída he picked closes the open Entrada under the usual rules (24 hours, closed month). With none to close, it stands alone: `without_entrada`, incomplete, zero hours, on its own day, and it blocks the closing like any incomplete pair.
  - Who has `time_punch:update` checks it once: accepts it, or goes back to the system's order with a reason. What he picked stays recorded, with who checked it and when. A closed month still takes the acceptance, which changes no pair, and refuses going back to the order (`month_closed`): reopen it first.
- **Long pair:** a pair over 12 hours is marked "Jornada com mais de 12 horas" on the screens, for the manager to check. It counts in full. The mark is how a forgotten Saída shows up: without it, the next punch would silently close the Entrada as a long shift and shift the order of the punches after it. Adding the missing punch (an `Add` adjustment) sets them right, because pairs are always computed again from the punches.
- **The day of a pair** is the Brasília date of its Entrada, also when its Saída is on the next day (a night shift at the dryer counts on the night it began). A month's sheet shows the pairs whose Entrada is in that month.
- **Hours:** a pair counts its Saída minus its Entrada, both truncated to the minute ("8h04"). A day sums its pairs, and a month sums its days.
- **Incomplete:** an Entrada still open more than 24 hours after it shows "Marcação incompleta" on its day and counts nothing. One open for less than that is "Em andamento".
- **A closed month never changes:** a punch recorded (`created_at`) after the closing of its open Entrada's month doesn't close that Entrada. It starts a new pair, as an Entrada of its own month, and the closed month keeps its "Marcação incompleta". So an employee's own punch never changes a closed month. A manager adding that Saída gets `month_closed` (see Closing). Once the month is reopened, the pairs are computed as usual again.
- Example: 07:58, 11:30, 13:00, 17:32 on 16/10 are Entrada, Saída, Entrada, Saída: 3h32 + 4h32 = 8h04. With only 07:58, 11:30, 13:00 on 16/10 and 07:00 on 17/10, 13:00–07:00 is a pair of 18h00 marked "Jornada com mais de 12 horas"; the manager adds the forgotten Saída at 17:30 on 16/10, and the day becomes 3h32 + 4h30 = 8h02, with 07:00 an Entrada of 17/10.

## The monthly sheet (espelho de ponto)

`TimeSheet`, computed for an employee and a calendar month. It holds:

- **Header:** the company's name and document (`CompanyDirectory`), the employee's name and CPF (`PartnerDirectory`), his kind (Registrado or Diarista), his function and admission date, and the month.
- **One line per day of the month:** the date and weekday, its pairs as Entrada and Saída (each marked when adjusted, and when over 12 hours), its disregarded punches, its hours, and "Marcação incompleta" when it applies.
- **Totals:** the days with punches and the hours.
- **The expected hours and the absences** of a registered employee: what each day expected, the difference, what explains the day, and their totals (`docs/expected-hours.md`).
- **The closing,** when the month is closed: `signed_on` and who closed it.
- **Partial:** a sheet of a month not ended yet shows "Folha parcial", judged by `meta.server_time` (see Routes).

The screen prints it on A4, never cutting a line between pages, with a legend for the marks, the declaration "Declaro que as marcações acima correspondem à minha jornada de trabalho neste mês.", and two signature lines: `Funcionário` and `Empregador`. In an open month with a missing punch or a picked role to check, the page and the paper name the days before the declaration, because the hours may still change; printing is never held. Once the month has ended, a shift still in progress is a missing punch too, as for the closing; before that it isn't.

**Closing:** after the employee signs the printed sheet, a manager closes the month with the date he signed. A closed month's punches can't be added, changed, or disregarded. That includes an adjustment that would change a pair counted in that month, such as a Saída early on the next month's first day (`DomainError::Rule` with code `month_closed`). A manager's change of a punch recorded after the closing that would make it close the closed month's Entrada (06:00 to 06:10) also gets `month_closed`. Moving it beyond 24 hours of the Entrada, or disregarding it, is allowed. The employee's own punches never touch it (see A closed month never changes in Pairs and hours), and neither do his dates, schedules and absences (see A closed month keeps its numbers in `docs/expected-hours.md`). Reopening needs a reason and is audited.

**Closing only a right month (user, 2026-12-29):** the server checks the month's pairs when it closes, not the number of punches on each calendar day, so a normal night shift (22:00 to 06:00) closes:

- **An Entrada without Saída**, in progress or incomplete, refuses the closing (`month_incomplete`). The message names the employee and lists the days.
- **A pair over 12 hours that crosses midnight** (13:00 to 07:00: how a day with 3 punches looks once the next day's punch closes its last Entrada) must be corrected, or confirmed on its own with a reason, in `long_nights` (`long_nights_unconfirmed`). The reasons are kept in the closing's audit record, in `long_nights`.
- **Any other pair over 12 hours** only asks for one confirmation, `confirm_long_days` (`long_days_unconfirmed`).
- **A role the employee picked and nobody checked** refuses the closing, confirmed or not (`roles_to_check_unconfirmed`, with the count; user, 2026-12-30), until someone with `time_punch:update` accepts it or goes back to the order. `confirm_roles_to_check` is still accepted, from pages opened before, and lifts nothing. Months already closed stay closed. The switch is `ROLES_TO_CHECK_REFUSE` in `close.rs`, and the sheet tells the screen with `roles_to_check_refuse`.

Months closed before this rule stay closed and unchanged. A punch recorded or adjusted while the month is being closed answers 409 `conflict` to whichever of the two comes second. So do a punch and a dismissal (or "Mudar tipo") that would leave the punch after the last day of the record; punching again goes to the new record. The closing compares the employee's record, punches, schedules and absences it read with the ones stored, under his lock.

**Reopening:** only an owner reopens (user, 2026-12-29); `time_punch:update` is not enough. A punch recorded after a closing is held only while that closing stands. After a reopening and a new closing, it counts as usual: it was recorded before the new closing, so it closes the Entrada again, and the sheet changes at the new closing.

**After the termination:** once the termination takes effect, the former employee is no longer current. "Meu ponto" and his own sheets answer `not_an_employee`. His sheets stay with the managers (`time_punch:read`) and on the printed copies.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register_own | the employee himself | `RegisterOwnPunchUseCase`: a punch at the server's time, origin `Employee`; a caller who isn't a current employee of the company gets `DomainError::Rule` with code `not_an_employee`; answers the punch and its role (`entrada` or `saida`). With `last_punch_id` in the request, it is recorded only if that is still his latest punch not disregarded, whatever the day (`null` for none), compared under the employee's lock; otherwise `punches_changed` and nothing is recorded |
| add | owner or `time_punch:update` | `AddPunchUseCase`: a punch at the time typed, origin `Manager`, with its `Add` adjustment and reason |
| change | owner or `time_punch:update` | `ChangePunchUseCase`: a new time, with its `Change` adjustment and reason; a disregarded punch can't change (`punch_disregarded`) |
| disregard | owner or `time_punch:update` | `DisregardPunchUseCase`: with its `Disregard` adjustment and reason; once only (`punch_disregarded`). Without `time_punch:read`, `change` and `disregard` answer with their own adjustment only, never the earlier reasons |
| check_role | owner or `time_punch:update` | `CheckRoleUseCase`: accepts the role the employee picked, or goes back to the order with a reason; once per choice (`role_not_to_check`) |
| list | owner or `time_punch:read` | filters: `employee_id`, a period of dates (`from`, `to`, Brasília), `adjusted`; ordered by `punched_at, id`; each punch with its adjustments |
| list_own | the employee himself | his own punches in a period, as `list` |
| time_sheet get | owner or `time_punch:read` | `GetTimeSheetUseCase` (operation `staff_time_sheet_get`): an employee's sheet for a month |
| time_sheet get_own | the employee himself | `GetOwnTimeSheetUseCase` (operation `staff_time_sheet_get_own`): his own sheet for a month |
| day | owner or `time_punch:read` | `GetTimeSheetDayUseCase`: the manager's view of one day and the days to check (see The day view) |
| close | owner or `time_punch:update` | `CloseTimeSheetUseCase`: see TimeSheetClosing and Closing only a right month |
| reopen | owner | `ReopenTimeSheetUseCase`: with a reason |

Adding, changing, disregarding, closing, and reopening are never the employee's own: an employee without `time_punch:update` gets 403 on them and on checking a picked role, even for his own punches. Reopening answers 403 to anyone but an owner.

## Routes

| Usecases | Routes |
|---|---|
| register_own | `POST /time-punches`, with an optional `last_punch_id` and `role` (`entrada` or `saida`) (201, or 200 for a retry; the answer is below) |
| list_own, time_sheet get_own | `GET /employees/me/time-punches?from=&to=`, `GET /employees/me/time-sheets/{yyyy-mm}` |
| add | `POST /employees/{id}/time-punches`, with `punched_at` and `reason` |
| change, disregard | `PATCH /time-punches/{id}` with `punched_at`, `reason`, and an optional `version`; `POST /time-punches/{id}/disregard` with `reason` |
| check_role | `POST /time-punches/{id}/check-role` with `accept`, `reason` and an optional `version` |
| list | `GET /time-punches` |
| time_sheet get, close, reopen | `GET /employees/{id}/time-sheets/{yyyy-mm}`; `POST /employees/{id}/time-sheets/{yyyy-mm}/close` with `signed_on`, and optional `confirm_long_days`, `long_nights` (`punch_id` of the pair's Entrada, `reason`) and `confirm_roles_to_check` (from pages opened before; it lifts nothing); `POST /employees/{id}/time-sheets/{yyyy-mm}/reopen` with `reason` |
| day | `GET /time-sheets/day?date=` (`yyyy-mm-dd`; Brasília's today when absent) |
| notices | `GET /time-sheets/notices` |

- `POST /time-punches` answers 201 with `{ "data": { "id", "punched_at", "role" } }`, `role` being `entrada` or `saida` (its place in the pairs right after it is saved). The screen shows "Ponto registrado às {HH:mm}.".
- **The server's time:** the punch lists, the sheets, and the day view carry `meta.server_time`, the server's time when it answered (the sheet and the day view are single answers, `{ "data", "meta" }`, an exception to `backend/docs/http.md`, where only lists have `meta`). Every screen rule that depends on "now" uses it, never the phone's clock: the 5-minute confirmation, "Em andamento desde {HH:mm}", and "Folha parcial" (a sheet of a month not ended yet).
- **One tap, one punch:** `GET /employees/me/time-sheets/{yyyy-mm}` also carries `meta.last_punch_id`, his latest punch not disregarded, whatever the month, or `null`. The screen sends it back as read in `POST /time-punches`. `null` means none; an absent field isn't checked (a page opened before this rule). Any other field in the body is refused (400), so a misspelt one never turns the check off. After a `punches_changed` the screen reads the sheet again and shows it; it never punches by itself.
- The screen asks to confirm a punch less than 5 minutes after the employee's previous one ("Você já registrou o ponto às {HH:mm}. Registrar outro?"). It asks too, whatever the time between them, when the tap before wasn't confirmed and the list brings a new punch. These are screen rules only: the API takes both.
- **A pair**, in the sheets and the day view: `{ "entrada": { "punch_id", "at", "adjusted" }, "saida": { "punch_id", "at", "adjusted" } | null, "minutes", "long", "in_progress", "incomplete", "without_entrada" }`, each mark also with `to_check`. `long` is the mark of a pair over 12 hours; `saida` is `null` for an open Entrada, `in_progress` within 24 hours, `incomplete` after. A disregarded punch is listed apart, in its day's `disregarded`.
- **Names:** each adjustment carries `adjusted_by_name`, and a closing `closed_by_name` and `reopened_by_name`, the users' names (`MembershipDirectory.user_names`); `null` for a user no longer found.
- **The sheet's header** carries `company_name`, `company_document`, `employee_name`, `employee_document`, `employee_kind` (`registered` or `day_laborer`, "Registrado" or "Diarista" on the screen), `job_title`, `admitted_on`, and `month`. The two documents (a farm's document can be its owner's CPF) go only to the employee himself, the owners, and members with `employee:read`; to anyone else (`time_punch:read` alone) they are `null`.

## Retries of a register

`POST /time-punches` and `POST /employees/{id}/time-punches` take an optional `Idempotency-Key` (`crates/shared_kernel/docs/register-retries.md`), kept in `staff.write_idempotency` for 7 days. The same key again answers 200 with the punch the first request saved, and saves nothing. The key is of one punch: two punches on purpose, even minutes apart, are two keys.

- **The time of an own punch:** a retry of a saved punch, however late, answers that punch at its own time, never the retry's. When the first request saved nothing, the retry is the punch, and takes the server's time when it arrives, like any own punch; the manager adjusts it if needed.
- **register_own** looks the key up before `last_punch_id`: a retry of a saved punch answers it whatever `last_punch_id` it brings, and never `punches_changed`. A request refused with `punches_changed` leaves its key free. The employee gets his punch as it is now, a manager's change of the time included. A punch disregarded since answers 422 `idempotency_record_removed`. If his account was linked to another employee since, the key answers 422 `idempotency_key_reused`. Who isn't a current employee anymore gets `not_an_employee`.
- **add:** a caller with `time_punch:read` gets the punch as it is now, a disregarded one included. Without it, a punch adjusted since answers 422 `idempotency_key_reused`. A closed month doesn't stop a replay.

## The day view

`GET /time-sheets/day?date=` answers, for the manager's screen:

- **The day:** each employee current on that date (admitted on or before it, not terminated before it, not removed), with his name, kind, the day's pairs, its disregarded punches, its minutes, and what explains the day (`situation`: an absence, a holiday, or a missing punch, as in his sheet; `null` to an integration key; see `docs/expected-hours.md`). Who punched that day always appears. Who didn't appears according to the choice made for the person (`expected_to_punch`, see `docs/employees.md`), so a missing one shows; without a choice, registered employees appear, and a PJ or a diarista doesn't, because a diarista who didn't come isn't missing. The choice decides only this list: the days to check, the notices, and the closing never read it. Ordered by name in pt-BR collation (case and accents ignored: "Álvaro" before "Bruno"), then by id.
- **The days to check:** across the employees, every day of the last 30 days up to the server's today (Brasília) with a pair marked `long` or `incomplete`, or a picked role not checked, as `{ employee_id, employee_name, date, reasons: ["long_pair" | "incomplete" | "chosen_role"] }`, newest first. Days in a closed month are left out: they can't be adjusted anymore. A picked role not checked is the exception: it stays listed, closed month or older than 30 days, until someone checks it or the employee is removed.
- Not paginated: a company's employees fit one answer. `meta.server_time` as above.

## The notices

`GET /time-sheets/notices` (`ListTimeSheetNoticesUseCase`, operation `staff_time_sheet_notices`) feeds the bell, inside the system only. It needs `time_punch:update` and `time_punch:read`, because it shows the punches and the reasons. Nothing is stored: each read computes it.

- **`incomplete`:** the days to check above that are `incomplete`, one per employee and day. A day leaves by itself when it is corrected or its month closes.
- **`own_adjustments` and `own_closings`:** what the user linked to an employee did to that employee's own punches or month in the last 7 days: who, before, after, and the reason. A disregarded punch has its time in `before`. The caller's own are left out, so with a single owner who adjusts his own punches nobody is told; the audit keeps it.
- **`own_expected_changes`:** the same for his own schedule or absences (AC-15 of #170): who, which of the two, set or removed, and the days, never the kind of the absence. Only the last change of each one counts: one that somebody else corrected or removed after him is no longer told. Empty to an integration key.
- No amount is there, and the assistant can't read it (`closed`).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `not_an_employee` | 422 | Você não está cadastrado como funcionário ativo desta companhia. | `register_own`, `list_own`, or `time_sheet get_own` by a caller who isn't a current employee (an integration key, and a former employee once his termination takes effect, included) |
| `punches_changed` | 409 | Seus pontos mudaram. Confira a lista antes de registrar de novo. | `register_own` with a `last_punch_id` that isn't his latest punch any more; nothing is recorded |
| `month_closed` | 422 | Este mês já foi fechado. Para ajustar, o dono precisa reabrir o mês. | an adjustment that touches a closed month |
| `month_not_ended` | 422 | O mês ainda não terminou. | `close` of the current or a future month |
| `month_incomplete` | 422 | Falta marcação de {nome} em: {dias}. Corrija antes de fechar o mês. | `close` of a month with an Entrada without Saída |
| `long_nights_unconfirmed` | 422 | Jornada de {nome} com mais de 12 horas que passa da meia-noite em: {dias}. Corrija ou confirme cada uma com o motivo. | `close` with such a pair and no reason for it |
| `long_days_unconfirmed` | 422 | Jornada de {nome} com mais de 12 horas em: {dias}. Confira e confirme para fechar o mês. | `close` with such a pair and without `confirm_long_days` |
| `roles_to_check_unconfirmed` | 422 | {nome} tem {n} marcações com Entrada ou Saída escolhida no ponto e ainda sem conferir. Confira antes de fechar o mês. | `close` with a picked role not checked, with or without `confirm_roles_to_check` |
| `invalid` (`reason`) | 422 | Informe o motivo da jornada. | `close` with a reason in `long_nights` empty or under 3 characters |
| `month_already_closed` | 409 | Este mês já foi fechado. | `close` of a month already closed and not reopened |
| `role_not_to_check` | 422 | Esta marcação não tem escolha para conferir. | `check_role` of a punch without a picked role, or already checked |
| `punch_disregarded` | 422 | Esta marcação foi desconsiderada. | `change` or `disregard` of a disregarded punch |
| `invalid` (`punched_at`) | 422 | O horário não pode ser no futuro nem fora do período de trabalho do funcionário. | `add` or `change` with such a time |
| `invalid` (`signed_on`) | 422 | A data da assinatura deve ser depois do fim do mês e não pode ser no futuro. | `close` with such a date |

## Audit

`staff.time_punch.register` (the own punch and an added one), `.change`, `.disregard`, and `.check_role`; `staff.time_sheet_closing.register` and `.reopen`. The reasons are personal fields and need `time_punch:read` too (`read_permission`), because they can mention health; records written before 2026-12-29 stay as they were; the employee's partner and linked user are in `subject_ids`.

## Tables

| Table | Description |
|---|---|
| `staff.time_punches` | punches; with `version`; `chosen_role` and its check (`role_accepted`, `role_checked_by`, `role_checked_at`, `role_reason`), all `NULL` without a choice; index on `(company_id, employee_id, punched_at)`, and a partial one on `(company_id, punched_at)` of the picked roles nobody checked, which the bell reads |
| `staff.time_punch_adjustments` | each punch's adjustments; index on `punch_id` |
| `staff.write_idempotency` | the `Idempotency-Key`s of the punches' registers (see Retries of a register) |
| `staff.time_sheet_closings` | closed months; a partial unique index on `(employee_id, month)` among those not reopened; `CHECK` that `reopened_at`, `reopened_by`, and `reopen_reason` are set together |
