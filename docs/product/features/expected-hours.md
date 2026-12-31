# Expected hours, absences and holidays on the time clock (backlog #170)

**Status:** slices 1 to 5 built (2026-12-31) · **Track:** Full (new tables, personal data) · **Modules:** `staff` (owner), frontend (`staff`) · **Company kinds:** both · **Input:** user, 2026-12-29 (FOL-13, FOL-P7) · **Replaces:** "The work schedule (jornada)" in the Out of scope of [time-clock](time-clock.md); the rest of that line stays out · **Rules:** [Expected hours](../../../backend/crates/staff/docs/expected-hours.md), [Pairs and hours, The monthly sheet](../../../backend/crates/staff/docs/time-clock.md)

All names and figures here are invented.

## Problem

Rita's sheet of October says 89h04. It doesn't say how many hours were expected, that the 12th was a holiday, or that she was on vacation from the 19th to the 30th. The manager has to remember it.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| Showing it | expected hours, absences, holidays and vacation "de forma explícita" on the time clock | FOL-13 |
| How far it goes | "O ponto deve calcular hora extra, faltas, feriados e tolerância?", recommendation "Cadastrar o horário e só mostrar as diferenças": "SIM" | FOL-P7 |
| Hours worked | minute by minute, with no rounding | FOL-11 |
| Closed month | only the owner reopens it | FOL-18 |
| A manager changing his own record | allowed, and the other responsible people are told | FOL-15, FOL-P8 |

**Reading taken:** "SIM" is yes to the recommendation: register the hours, show the difference. It is never called overtime and never reaches a payment. Tolerance, overtime, night hours and the hour bank are the accountant's question C1; nothing here waits for it.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- Only for **Registrado**. A diarista who didn't come isn't absent, and a PJ isn't held to a schedule: their sheets stay as today.
- The schedule is **hours per weekday**, without entry and exit times: the difference needs nothing else.
- **Holidays** are the national ones the system already has (`shared_kernel::calendar::national_holidays`, used for the 5th business day). Carnival, Corpus Christi and city holidays are marked by hand as "Folga".
- The system never calls a day without punches "Falta". Only a person does.
- "Falta" and "Falta justificada" count only the days with expected hours: from Friday 09/10 to the holiday of Monday 12/10 they are 2, not 4. "Férias" and "Folga" count every day.
- An absence counts only within the employment: vacation until 30/10 with the last day on 23/10 ends there.
- What a closed month shows also holds the admission, the termination and "Mudar tipo": a date that would change it is refused, and so is removing the employee.

## What each day shows

Rita is Registrado. Her schedule, from 01/10/2026: Monday to Friday 8h00, Saturday 4h00, Sunday 0h00. Read on 03/11/2026:

| Day | Previsto | Trabalhado | Diferença | Situação |
|---|---|---|---|---|
| Friday 16/10, 07:58–11:30 and 13:00–17:32 | 8h00 | 8h04 | +0h04 | |
| Tuesday 13/10, no punch, nothing registered | 8h00 | 0h00 | −8h00 | Sem marcação |
| Wednesday 14/10, absence registered | 8h00 | 0h00 | −8h00 | Falta justificada |
| Monday 12/10, national holiday, worked | 0h00 | 5h00 | +5h00 | Feriado |
| Saturday 17/10 | 0h00 | 0h00 | 0h00 | Folga |
| 19/10 to 30/10 | 0h00 | 0h00 | 0h00 | Férias |
| "Marcação incompleta" | as the weekday | closed pairs only, as today | shown, with the mark | Marcação incompleta |
| Today, or an Entrada in progress | as the weekday | so far | "—" | as today |
| A coming day | as the weekday | "—" | "—" | |
| Before the first schedule, the admission, or after the termination | "—" | as today | "—" | as today |

"Férias", "Folga" and "Feriado" expect nothing. "Falta" and "Falta justificada" keep the expected hours. A night shift counts on the day of its Entrada, as today.

## User stories

- **US-1** As a manager, I want the expected hours beside the worked ones, so that I know what to check before the sheet is signed.
- **US-2** As a manager, I want vacation, days off and absences on the sheet, so that a day without a punch has its explanation.
- **US-3** As an employee, I want the same numbers on "Meu ponto", so that I know what I sign.

## Acceptance criteria

- **AC-1** Given Rita without a schedule and without absences, then her sheet, its print and "Meu ponto" are today's, with no new column.
- **AC-2** Given her schedule and no absence, then October expects 188h00: 21 weekdays (168h00, the 12th left out) and 5 Saturdays (20h00).
- **AC-3** Given a second schedule of 7h30 from 19/10/2026, then the days until 18/10 still expect 8h00. The one in force is the latest already started. One with every day at 0h00 ends the expected hours.
- **AC-4** Given September closed, when someone saves, corrects or removes a schedule that would change a day of September, then 422 `month_closed`, nothing saved: "O ponto de 09/2026 já está fechado, e este horário mudaria esse mês. Comece em 01/10/2026 ou peça ao dono para reabrir o mês." One that touches no closed month can be corrected or removed. With several closed months, the message names them all.
- **AC-5** Given a day above 24h00, then 422 `invalid`: "Informe de 0h00 a 24h00 em cada dia." For a diarista or a PJ, 422 `only_registered`: "Só funcionário registrado tem horário previsto e ausências."
- **AC-6** Given the six dated lines of the table and every other day worked as expected, then the total is "Previsto 100h00 · Trabalhado 89h04 · Diferença −10h56", with "1 feriado, 1 folga, 12 dias de férias, 1 falta justificada, 1 dia sem marcação" and "A diferença é só a conta entre o previsto e o trabalhado. Não é hora extra nem banco de horas, e não muda nenhum pagamento."
- **AC-7** Given today is 16/10/2026, then the total goes "até 15/10" and expects 88h00 (10 weekdays and 2 Saturdays).
- **AC-8** Given "Registrar ausência", then it asks for the type ("Férias", "Folga", "Falta justificada", "Falta"), the first and the last day, and nothing else: no text and no file, on the screen, in the API or in the database. The dialog says "Não informe o motivo aqui, e guarde atestados fora do sistema."
- **AC-9** Given vacation from 19/10 to 30/10, when another absence covers the 30th, then 422 `absence_overlaps`: "Já existe uma ausência em 30/10/2026. Remova a outra antes." Last day before the first: "O último dia não pode ser antes do primeiro." Any day in a closed month: 422 `month_closed`, today's text. A wrong absence is removed and registered again.
- **AC-10** Given a pair of 3h00 punched on 20/10, then the punch is accepted, and the day shows "Férias", 3h00 worked and +3h00.
- **AC-11** Given the closing of October, then its dialog says "Sem marcação e sem ausência registrada: 13/10. A folha fecha assim." and doesn't stop it. A closed month keeps its numbers, because nothing that makes them can change until the owner reopens it.
- **AC-12** Given the print, then it has "Previsto" and "Diferença" beside "Horas", the day's word in "Observação", and the total and the sentence of AC-6. The declaration and the signatures don't change.
- **AC-13** Whoever has `time_punch:read` sees it; `time_punch:update`, and a person, never a key, changes it (403 otherwise). The employee sees his own. An integration key with `time_punch:read` gets the hours alone, without the absences, the situation of each day and their counts: "Falta justificada" can hint at health, and today's keys were made before absences existed (security, 2026-12-30; more only if the owner asks). "Ponto do dia" shows the registered absence ("Férias", "Folga", "Falta justificada" or "Falta") or, on a national holiday, "Feriado" in place of a missing punch.
- **AC-14** Given an employee of another company, then every route answers 404, and no schedule or absence of one company appears in another.
- **AC-15** Every change is in the audit, before and after. The hours, the type and the dates are personal fields (`read_permission` `time_punch:read`), because "Falta justificada" can hint at health. When a manager changes his own schedule or absence, the others who manage the time clock are told for 7 days, as with his punches; the notice doesn't say the type.
- **AC-16** The assistant reads and writes none of it, not even the owner's (`closed`), as the rest of the time clock (FOL-44).
- **AC-17** Given any schedule or absence, then no salary, payment, bill, payroll or cost changes.
- **AC-18** The export brings `funcionarios/horarios_previstos.csv` and `funcionarios/ausencias.csv`; purging the employee or the company takes both away.
- **AC-19** Given two managers with Rita's schedule open, when one saves or removes it over a change of the other that he hadn't seen, then 409 `conflict`, and nothing is saved. The API compares what the screen sends (`updated_at`), and the window "Horário previsto" sends the one of the day it saves or removes.

## What exists, and what an older version does

Two new tables; no column and no row of today changes. Months closed before the release never get expected hours (AC-4). An older version ignores the tables, so nothing needs to be read by one release first. Both reference `staff.employees` with `ON DELETE CASCADE`: without it, an older version could no longer purge an employee.

## Notes for the Architect

- Names are *proposed*: `GET /employees/{id}/work-schedules`, `PUT` and `DELETE …/work-schedules/{starts_on}` (seven amounts of minutes), `POST /employees/{id}/absences`, `DELETE /absences/{id}`. Each day of the sheet gains `expected_minutes`, `difference_minutes`, `situation` and `absence_id`; new fields only.
- It is computed in `TimeSheet::compute`; no total is stored. The writes take the employee's lock and check the closed months again, as the punches do. The bell computes its notices at each read and stores none, so a removed schedule or absence keeps its row, with who and when.
- Docs in the same change: `time-clock.md` (sheet, routes, errors, notices, audit, tables), `integration.md` (export), `staff/CLAUDE.md` (glossary), and the five time clock screens.

## Slices

| # | What goes live (at most a day each) | Module | Depends on |
|---|---|---|---|
| 1 | Schedules, holidays and the difference, in the API (AC-1 to AC-5, AC-7, AC-14 to AC-17) | `staff` | nothing |
| 2 | Absences, in the API (AC-6, AC-8 to AC-10) | `staff` | 1 |
| 3 | Day view, days without a punch at the closing, notice, export, purge (AC-11, AC-13, AC-15, AC-18) | `staff` | 2 |
| 4 | The sheet, "Horário previsto", "Registrar ausência", "Meu ponto" | frontend | 2 |
| 5 | The print, "Ponto do dia", the closing's dialog. Before anyone signs the first sheet with a difference, the accountant sees one | frontend | 3, 4 |

## Out of scope

Tolerance, overtime, night hours, hour bank (C1); rotating shifts such as 12x36; vacation balance and its deadlines; the reason of an absence; anything about payments.
