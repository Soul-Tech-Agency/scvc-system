# Time clock (ponto digital)

**Status:** ready (slice 1); slice 2 decided, waiting for file storage (#33) and the choice of the face-verification provider · **Modules:** `staff` (punches, adjustments, the monthly sheet, closed months; slice 2: consent, reference photo, face check); slice 2 also: the shared file storage, a face-verification gateway, the frontend's camera (`Permissions-Policy`) · **Company kinds:** `Farm`, `GrainMerchant`

Backlog #36, employees 3 of 3. Depends on [employees](employees.md) (#34); slice 2 on [file-storage](file-storage.md) (#33).

Rules: [staff](../../../backend/crates/staff/CLAUDE.md) ([The employee himself](../../../backend/crates/staff/CLAUDE.md#the-employee-himself), [permissions](../../../backend/crates/staff/CLAUDE.md#this-modules-permissions), [To confirm](../../../backend/crates/staff/CLAUDE.md#to-confirm-with-the-accountant-or-a-labor-lawyer-doesnt-block), [Pending](../../../backend/crates/staff/CLAUDE.md#pending-do-not-implement-until-defined)), [staff, time clock](../../../backend/crates/staff/docs/time-clock.md) (Legal frame, TimePunch, TimePunchAdjustment, TimeSheetClosing, Pairs and hours, The monthly sheet, Usecases, Routes, Errors, Audit), [staff, face check](../../../backend/crates/staff/docs/face-check.md), [staff, integration](../../../backend/crates/staff/docs/integration.md), [shared_kernel, file storage](../../../backend/crates/shared_kernel/docs/file-storage.md), [data_export, Contents](../../../backend/crates/data_export/docs/contents-and-format.md#contents).

## Problem

The time clock is on paper. The user wants it digital: each employee punches on his phone and sees his own punches, and at the end of the month a printed sheet is signed by the employee, agreeing. A photo at each punch, checked by AI that it is really the person: "I want the photo only to check it's the person and then discard it."

## Decisions

| Topic | Decision | Where |
|---|---|---|
| Medium | digital, on the employee's own phone; online only (there is signal where they work) | Legal frame |
| Legal nature | an internal control with the signed monthly sheet as the record, not a REP-P (Portaria 671); to confirm with the accountant or a labor lawyer, doesn't block | Legal frame; staff, To confirm |
| A punch | just the server's time; paired in order (Entrada, Saída, ...); the employee may pick the other role, and the office checks it (user, 2026-12-29) | Pairs and hours |
| Long shifts | shifts over 12 hours happen: a punch closes the open Entrada within 24 hours, the same for every company; a pair over 12 hours is marked for the manager to check (it is also how a forgotten Saída shows up) | Pairs and hours |
| Night shifts | a pair crossing midnight counts on the day of its Entrada | Pairs and hours |
| Diaristas | punch like any employee when they have an account; one without an account has his days on his pay (`Diária`) | staff, Diaristas |
| Own punches | each employee sees his own punches and sheets, without any permission | staff, The employee himself |
| Adjustments | a manager adds, changes, or disregards a punch with a reason; the original stays; the employee sees the mark and the reason; nobody adjusts his own | TimePunchAdjustment |
| The sheet | per calendar month, printed on A4, with the declaration "Declaro que as marcações acima correspondem à minha jornada de trabalho neste mês." and the lines `Funcionário` and `Empregador` | The monthly sheet |
| Closing | once signed, the month is closed with the date of the signature; its punches no longer change, not even through the employee's own punch (one that would close an Entrada of a closed month starts a new pair); reopening needs a reason | TimeSheetClosing; Pairs and hours |
| After the termination | a Saída after the termination date is neither punched nor added until the manager extends the date; the former employee loses "Meu ponto" and his sheets | TimePunch; staff, Terminating |
| Documents on the sheet | the CPF and the company's document only for the employee himself, the owners, and members with `employee:read` | Routes |
| Duplicate punch | the screen asks to confirm a punch less than 5 minutes after the previous one | Routes |
| Photo | at each punch, with the AI check, both in slice 2 | face check |
| Consent | written, revocable; who refuses or revokes punches without a photo ("Sem foto") | FaceConsent |
| Reference photo | taken by the manager in person after the consent; kept while he works there, deleted when the termination takes effect or the consent is revoked | ReferencePhoto |
| Punch photo | a match keeps only the result (the photo is never stored); a failed check keeps the punch ("Conferência pendente") and the photo until a manager reviews it, then deletes it; never reviewed, deleted after 30 days or at the month's close, whichever first | How a punch is checked |
| Telling the manager | a counter of pending checks on his screen, no message | How a punch is checked |
| Headcount | 3 registered at the cerealista, 3 at the farm, plus diaristas: CLT art. 74 §2 doesn't oblige either (whether diaristas count is for the accountant) | Legal frame |

## Slices

| Slice | Delivers |
|---|---|
| 1 | the punch, "Meu ponto" (own punches and sheet, month by month), the manager's view per day and per employee, adjustments, hours, the printable monthly sheet, closing and reopening a month, the audit and the export |
| 2 | consent, reference photo, the punch photo with the face check, the review and the counter, every deletion; needs #33 and the provider |

## User stories

- As an employee, I want to punch the clock on my phone and see my punches, so that I know my hours are right without asking anyone.
- As a manager, I want to see everyone's punches by day and fix a forgotten punch with a reason, so that the record matches what happened and the employee sees why it changed.
- As a manager, I want the days that need checking (long shifts, incomplete days) of the last 30 days in one list, so that I fix them before the month is signed.
- As a manager, I want a printed monthly sheet per employee, and to close the month once he signs it, so that the paper and the system never disagree.
- As an owner, I want each punch checked to be the employee himself, without keeping his photos, so that nobody punches for a colleague and the company holds the least biometric data.

## Acceptance criteria

Rules in [staff, time clock](../../../backend/crates/staff/docs/time-clock.md) unless noted.

**Slice 1**

- **AC-1** Given José, a current employee linked to his account, when he taps "Registrar ponto" and the server's time is 07:58, then a punch at 07:58 is saved and he sees "Ponto registrado às 07:58."; a phone whose clock says 07:30 still records 07:58 ([TimePunch](../../../backend/crates/staff/docs/time-clock.md#timepunch)).
- **AC-2** Given a member not linked to a current employee of the company, or an integration key, when he punches, then 422 `not_an_employee` ("Você não está cadastrado como funcionário ativo desta companhia."); the same before the admission date and after the termination date ([Errors](../../../backend/crates/staff/docs/time-clock.md#errors)).
- **AC-3** Given José's punches on 16/10/2026 at 07:58, 11:30, 13:00, and 17:32, then "Meu ponto" shows Entrada 07:58, Saída 11:30, Entrada 13:00, Saída 17:32, and 8h04 worked ([Pairs and hours](../../../backend/crates/staff/docs/time-clock.md#pairs-and-hours)).
- **AC-4** Given 07:58, 11:30, and 13:00 on 16/10 and nothing else for more than 24 hours, then 16/10 shows "Marcação incompleta" and 3h32 worked.
- **AC-4b** (user, 2026-12-29) Given an open Entrada and the suggestion "Saída", when José switches to Entrada and punches, then the punch is an Entrada marked "Conferir", the open one becomes incomplete, and the manager accepts the choice or goes back to the system's order with a reason. A Saída with no Entrada counts 0h00 and shows as incomplete. Punches made before this keep their pairs, and a closed month never changes its hours: it still takes the acceptance of a choice, and the choice stays listed until checked.
- **AC-4a** Given 07:58, 11:30, and 13:00 on 16/10 and 07:00 on 17/10, then 13:00–07:00 is a pair of 18h00 on 16/10, marked "Jornada com mais de 12 horas" for the manager; when he adds the forgotten Saída at 17:30 on 16/10 with a reason, then 16/10 has 8h02 and 07:00 is an Entrada of 17/10. A real shift of 14h (06:00 to 20:00) counts 14h00 with the same mark.
- **AC-5** Given an Entrada at 22:00 on 16/10 and a punch at 06:00 on 17/10, then they are a pair of 8h00 counted on 16/10; a night shift crossing the month's end counts in the month of its Entrada.
- **AC-6** Given José, then he sees only his own punches and sheets; another employee's answers 404.
- **AC-7** Given a member with `time_punch:read`, then he sees every employee's punches by day and by month, and their sheets; without it, 403.
- **AC-7a** Given 16/10 with José's four punches, Maria without any, and Antônio (a diarista) who didn't come, when the manager opens the day view for 16/10, then José shows his pairs and 8h04, Maria shows no punch, and Antônio isn't listed. Below, "Dias para conferir" lists every day of the last 30 days, in months not closed, with a pair over 12 hours or an incomplete mark, newest first, with the employee and the reason, and every day, however old and in a closed month too, with a picked role nobody checked. A day with more than one reason shows them all. Names are in pt-BR order, accents and case ignored ("Álvaro" before "Bruno") ([The day view](../../../backend/crates/staff/docs/time-clock.md#the-day-view)). Who appears without a punch can be chosen for each person, on his record (user 2026-12-29, FOL-P12): a PJ or a diarista who must punch then shows "Sem marcação", and a registered employee who needn't punch isn't listed on a day without one; until someone chooses, everyone stays as above, and "Conforme o tipo" goes back to that. Who punched always appears, and the choice changes no hour and no salary.
- **AC-7b** The punch lists, the sheets, and the day view carry `meta.server_time`. "Em andamento desde {HH:mm}", the 5-minute confirmation, and "Folha parcial" (a month not ended) use it, never the phone's clock. `POST /time-punches` answers 201 with `{ "data": { "id", "punched_at", "role" } }`, `role` being `entrada` or `saida`. Each adjustment carries `adjusted_by_name`, each pair its `long` mark, and the sheet's header the employee's kind ([Routes](../../../backend/crates/staff/docs/time-clock.md#routes)).
- **AC-8** Given José didn't punch his exit on 16/10, when the manager adds a punch at 17:30 with the reason "Esqueceu de bater a saída", then it counts, shows "Ajustado" with who, when, and the reason, and José sees the mark and the reason ([TimePunchAdjustment](../../../backend/crates/staff/docs/time-clock.md#timepunchadjustment)).
- **AC-9** Given the punch at 07:58, when the manager changes it to 07:50 with a reason, then the sheet shows 07:50 "Ajustado" and the history keeps 07:58; when he disregards a punch, it stays visible as "Desconsiderado" and leaves the pairs and hours. Without a reason (or under 3 characters), 422 `invalid` on `reason` ("Informe o motivo do ajuste."); a time in the future or outside the employee's dates, 422 `invalid` on `punched_at`.
- **AC-10** Given José without `time_punch:update`, when he tries to add, change, or disregard any punch, his own included, then 403.
- **AC-11** Given José's October, when the manager prints his sheet, then A4 pages, never cut mid-line, show the company's name and document, José's name, CPF, function, and admission, every day with its pairs and hours, the adjusted and disregarded punches marked with a legend, the totals, the declaration, and the two signature lines; in an open month with a missing punch or a picked role to check, the page and the paper name those days before the declaration, and printing stays free ([The monthly sheet](../../../backend/crates/staff/docs/time-clock.md#the-monthly-sheet-espelho-de-ponto)).
- **AC-12** Given José signed October's sheet on 03/11, when the manager closes October with that date, then October's punches can't be added, changed, or disregarded (422 `month_closed`, "Este mês já foi fechado. Para ajustar, o dono precisa reabrir o mês."), nor the Saída on 01/11 of a pair begun on 31/10; reopening needs a reason, is audited, and is only an owner's (403 to anyone else; user, 2026-12-29). Closing the current month answers 422 `month_not_ended`; closing it twice, 409 `month_already_closed` ([TimeSheetClosing](../../../backend/crates/staff/docs/time-clock.md#timesheetclosing)).
- **AC-12a** (a month closed before 2026-12-29's rule, AC-12d) Given José's Entrada at 22:00 on 31/10 still open, and October closed at 01:00 on 01/11, when José punches at 06:00 on 01/11, then his punch answers `role: entrada` and starts a pair of 01/11, and October keeps 31/10's "Marcação incompleta", unchanged; when the manager adds a Saída at 06:00 on 01/11 for the 31/10 pair, then 422 `month_closed` (AC-12). A manager's change of the 06:00 punch that would make it close the 31/10 Entrada (06:00 to 06:10) also gets `month_closed`; moving it beyond 24 hours of the Entrada, or disregarding it, is allowed. After October is reopened, the 06:00 punch closes the 31/10 Entrada as usual; it keeps doing so after October is closed again, and the sheet changes at the new closing ([Pairs and hours](../../../backend/crates/staff/docs/time-clock.md#pairs-and-hours)).
- **AC-12b** Given José terminated on 30/11 with an Entrada at 22:00 that day, then the 06:00 Saída on 01/12 can be neither punched by him (`not_an_employee`) nor added by the manager (422 `invalid` on `punched_at`) until the manager moves the termination to 01/12. From the day his termination takes effect, "Meu ponto" and his own sheets answer `not_an_employee`, and the managers still see his sheets ([TimePunch](../../../backend/crates/staff/docs/time-clock.md#timepunch), [staff, Terminating](../../../backend/crates/staff/docs/employees.md#terminating)).
- **AC-12c** Given a member with `time_punch:read` but without `employee:read`, when he opens José's sheet, then `employee_document` and `company_document` are `null` and the screen shows no CPF or CNPJ; José himself, the owners, and members with `employee:read` see both ([Routes](../../../backend/crates/staff/docs/time-clock.md#routes)).
- **AC-12d** (user, 2026-12-29) Given an Entrada without Saída on 16/10, when the manager closes October, then 422 `month_incomplete` names José and lists 16/10. Given 13:00 on 16/10 paired with 07:00 on 17/10, then October closes only once the punches are corrected or that pair is confirmed with a reason (`long_nights_unconfirmed`); a pair of 14h within the day only asks for a confirmation (`long_days_unconfirmed`); a picked role not checked refuses the closing, with the count, until someone checks it (`roles_to_check_unconfirmed`; user, 2026-12-30); 22:00 to 06:00 closes as usual. Months already closed stay closed ([Closing only a right month](../../../backend/crates/staff/docs/time-clock.md#the-monthly-sheet-espelho-de-ponto)).
- **AC-13** Given José punched at 07:58, when he taps "Registrar ponto" again at 08:01, then the screen asks "Você já registrou o ponto às 07:58. Registrar outro?" and punches only when he confirms ([Routes](../../../backend/crates/staff/docs/time-clock.md#routes)).
- **AC-14** Given no connection, when José taps "Registrar ponto", then nothing is recorded and the screen says the punch wasn't registered and to try again or tell his manager (texts by `ux-ui-designer`).
- **AC-15** Every punch, adjustment, closing, and reopening is audited (`staff.time_punch.register`, `.change`, `.disregard`, `staff.time_sheet_closing.register`, `.reopen`), the reasons as personal fields, the employee's partner and user in `subject_ids` ([Audit](../../../backend/crates/staff/docs/time-clock.md#audit)).
- **AC-16** The company's data export adds `funcionarios/marcacoes_de_ponto.csv`, `ajustes_de_ponto.csv`, and `meses_fechados.csv` ([staff, Public queries](../../../backend/crates/staff/docs/integration.md#public-queries)).
- **AC-17** The punch screen and "Meu ponto" work on a phone 360 px wide, one-handed; both company kinds.
- **AC-17a** Given Antônio, a `Diarista` with an account, when he punches on the days he works, then his sheet shows those days and their hours, and "Dias com marcação" is his days worked; on the days he doesn't come, nothing is missing or incomplete ([Diaristas](../../../backend/crates/staff/docs/employees.md#diaristas)).
- **AC-17b** (user, 2026-12-29) Given José's Entrada open for more than 24 hours on 16/10, in a month not closed, then the bell of the owners and of whoever reads and edits the Ponto shows "Marcação incompleta" with his name and the day, once for that employee and day, until it is corrected or the month closes. No WhatsApp and no e-mail.
- **AC-17c** (user, 2026-12-29) Given a member who edits the Ponto and adjusts or disregards his own punch, or closes his own month, then the others who read and edit the Ponto are told in the bell for 7 days, with who, before, after, and the reason; he isn't. With a single owner there is nobody to tell, and the audit keeps it. The assistant never reads these notices.

**Slice 2**

Rules in [staff, face check](../../../backend/crates/staff/docs/face-check.md).

- **AC-18** Given José without a consent, then his punches take no photo and show "Sem foto", and his reference photo can't be registered (422 `consent_missing`, "Registre o consentimento do funcionário antes da foto.").
- **AC-19** Given José's consent and his reference photo taken by the manager, when he punches and the check matches, then the punch shows "Conferido" and the photo was never stored; only the result, date, and time are kept.
- **AC-20** Given a check that doesn't match, a liveness failure, or the service down or slow (10 seconds), then the punch is saved as "Conferência pendente", the photo is kept, the managers' counter grows, and a member with `face_check:update` sees it beside the reference photo; after "É o funcionário" or "Não é o funcionário", the photo is deleted and the punch keeps who reviewed it and when. A rejected punch stays until the manager disregards it with a reason. Without `face_check:read`, the photos answer 403.
- **AC-21** Given a pending photo not reviewed for 30 days, or its month closed first, then the photo is deleted and the punch shows "Não revisada".
- **AC-22** Given José's termination takes effect, then his reference photo is deleted that day; given he revokes the consent, then it is deleted at once and his next punches show "Sem foto".
- **AC-23** No photo appears in an audit record, an event, a log, or the data export; photos are served with `Cache-Control: no-store`; a company purge deletes the module's folder in the storage, and a partner purge deletes the person's photos ([data_export, Contents](../../../backend/crates/data_export/docs/contents-and-format.md#contents)).

## Out of scope

- Overtime, night hours (rural night work has its own hours, Lei 5.889/1973), the hour bank, tolerances: later, with the payroll. The work schedule: [expected hours](expected-hours.md) (#170).
- The employee asking for an adjustment in the app; his signature or agreement in the app.
- An offline punch; location (GPS) at the punch; a shared device (a tablet at the office).
- A REP-P (Portaria 671's files and INPI registration), unless the accountant or lawyer says otherwise.
- Uploading the signed sheet's scan.

## Open questions

1. **For the accountant or a labor lawyer (doesn't block):** may a company with up to 20 workers keep its electronic time record as an internal control, with the signed monthly sheet as the record, without a REP-P? Do diaristas count towards the 20? And the declaration's text and the consent term for the photos.
2. **The face-verification provider (blocks slice 2):** to choose with the user: cost per check, a liveness check, data kept in Brazil, and a contract that it keeps no copy. General-purpose AI assistants don't do face recognition.

## Notes for the team

- `next.config.ts` sends `Permissions-Policy: camera=()`, which blocks the live camera: slice 2 needs `camera=(self)`, a shared frontend change for `security-qa` to review.
- Slice 2 adds the `FaceVerification` gateway (a trait, an implementation, a fake, its settings in `app`) and the daily job's deletions (see Jobs in [staff, integration](../../../backend/crates/staff/docs/integration.md#jobs)).
- Additive only: new tables in `staff`; slice 2 adds nullable columns to `staff.time_punches`.
