# Ponto (o dia de todos)

**Route:** `/ponto` (`?dia=yyyy-MM-dd`) · **Layout:** App · **Users:** the manager (gestor) and the owner; works on a phone too · **Permission to open:** owner or `time_punch:read`, and `employee:read` (the page lists the employees); adjusting needs `time_punch:update` · **Company kinds:** farm and grain merchant · Desktop first

Rules: `backend/crates/staff/docs/time-clock.md` (TimePunch, TimePunchAdjustment, Pairs and hours, Usecases: `list`, `sheet`, `add`, Routes, Errors), `backend/crates/staff/docs/employees.md` (Current employee, `list`). Features: `docs/product/features/time-clock.md` (AC-4, AC-4a, AC-5, AC-7, AC-8, AC-17a). Patterns: `design-system.md` 6.1, 6.6, 6.9, 6.16, 7.4, 8, 9.

## Purpose

See, for one day, what every employee punched, and fix a forgotten punch without hunting for it. It is the manager's home for the time clock: it opens on **today**, one row per employee, with his pairs, his hours, and what needs attention.

One job: *look at a day and fix what is wrong with it.* The adjustments themselves (include, change, disregard) are in `punch-adjustments.md`, opened from here; the month, the sheet to print, and closing are in `employee-time-sheet.md`.

## Layout

Desktop:

```
+------------------------------------------------------------------------------+
| Ponto                                                                        |
| O que cada funcionário registrou no dia.                                     |
|                                                                              |
| (!) Marcações para conferir (2)                                              |
|     José da Silva · 13/10/2026 · jornada com mais de 12 horas                |
|       Confira se faltou uma Saída                          [ Ver o dia ]     |
|     Pedro Alves · 09/10/2026 · marcação incompleta        [ Ver o dia ]     |
|                                                                              |
| [<] [ 16/10/2026 ] [cal] [>]   quinta-feira      [ Hoje ]                    |
| 3 funcionários · 2 em andamento · 1 sem marcação                             |
| +--------------------------------------------------------------------------+ |
| | Funcionário       Marcações                 Horas     Situação        [..]| |
| |--------------------------------------------------------------------------| |
| | José da Silva     07:58 → 11:30              3h32     [Em andamento]  [..]| |
| | [Registrado]      13:00 → …                                              | |
| | Maria Souza       08:00 → 12:00              8h00     [Ajustado]      [..]| |
| | [Registrado]      13:00 → 17:00                                          | |
| | Pedro Alves       Sem marcação                  —                      [..]| |
| | [Registrado]                                                             | |
| | Antônio Lima      06:00 → 20:00             14h00     [Jornada com mais de 12 horas] [..]| |
| | [Diarista]                                                               | |
| +--------------------------------------------------------------------------+ |
| > Diaristas sem marcação neste dia (2)                                       |
+------------------------------------------------------------------------------+
```

Phone (360 px): the strip is collapsed to its title and count ("2 marcações incompletas") with the lines under it; the navigator is one row ("‹", the date, "›", the date taking the free width), the day of the week on its own line under it and "Hoje" below, `outline`, full width; each employee is a list item: the name as the first line and the situation badge at its right; the pairs under it (`tabular-nums`); the hours at the end; the whole item opens the day's sheet.

- **The row** is the employee: name (link to the day's sheet), his pairs counted on that day ("07:58 → 11:30", one per line; an open one is "13:00 → …"), the hours of the closed pairs, and the situation. A night shift appears on the day of its Entrada, with the Saída's date when it falls on another: "22:00 → 06:00 (17/10)".
- **Who is listed:** the employees whose admission (start, for a diarista) is on or before the day and whose `terminated_on` is empty or on or after the day (read with `status=all`), so a former employee appears on the days he worked; an employee who has a punch on the day appears whatever his dates say. The order is the admission, oldest first, so the rows do not move from day to day. Each name carries its kind as a small `outline` badge (Registrado, Diarista).
- **Diaristas who did not come** are not rows: a diarista with no punch on the day is not a problem and would crowd the page in the harvest (they may outnumber the registered team). They are in a closed group under the table, "Diaristas sem marcação neste dia (2)" (a `Collapsible`, drawn only when there is any), whose rows have the name and the menu item "Incluir marcação" for a day he did work and forgot to punch. A diarista **with** punches is a row like the others. A registered employee with no punch is a row ("Sem marcação"). The choice "Ponto do dia" on the person's record (`employee-form.md`; user 2026-12-29, FOL-P12) wins over the kind: with "Aparece mesmo sem marcação", a diarista or a PJ is a row even without a punch; with "Aparece só quando bate o ponto", a registered employee without one is neither a row nor in the closed group, like a PJ, and a punch he forgot is included from his month (`employee-time-sheet.md`).
- **Situation** (6.9, staff): **Em andamento** (an Entrada open for less than 24 hours), **Marcação incompleta** (open for more than 24 hours), **Jornada com mais de 12 horas** (a pair over 12 hours: it counts in full and the mark asks the manager to check; a forgotten Saída shows up this way), **Ajustado** (any punch of the day was added or changed), **Desconsiderado** (any was disregarded). More than one shows together. A day with no punch reads "Sem marcação" in `text-muted-foreground` and no badge: it is not an error. **Férias**, **Folga**, **Falta justificada** or **Falta**, when registered (`expected-hours-dialogs.md`), has its badge there, and "—" in "Marcações" (nothing, on a phone), and so does **Feriado** on a national holiday, the same words as the month's sheet; a day with pairs keeps its marks.
- **The summary line** under the navigator is text: "{n} funcionários · {a} em andamento · {b} sem marcação" (the middle part only for today; for another day, "· {c} para conferir" when there are any). It counts the rows of the table; the diaristas of the closed group, and who has a registered absence or a holiday, are not in "sem marcação". With one employee, "1 funcionário".
- **The strip** (6.16, title "Marcações para conferir ({n})", with the total) lists, from the last 30 days, each day on which an employee has **a pair over 12 hours** ("{nome} · {dd/mm/aaaa} · jornada com mais de 12 horas" with the second line "Confira se faltou uma Saída") or **a role the employee picked and nobody checked** ("{nome} · {dd/mm/aaaa} · o funcionário escolheu Entrada ou Saída", second line "Aceite a escolha ou volte à ordem do sistema"; this one stays until checked, even in a closed month or after the 30 days) or **an incomplete pair** ("{nome} · {dd/mm/aaaa} · marcação incompleta"); a day with more than one reason is one line with all of them, "{nome} · {dd/mm/aaaa} · jornada com mais de 12 horas · o funcionário escolheu Entrada ou Saída", and the second lines joined the same way; up to 5 lines, each with the button "Ver o dia" (sets `dia`). With more than 5, the button "Ver todas ({n})" opens the others in place, and "Ver menos" closes them. It is not drawn when there is none. It is derived from the same sheets the page already reads (the months of the last 30 days), so it adds no endpoint. A long pair is listed first because it is how a forgotten Saída shows up: without it, the next punch would silently close the old Entrada.
- **Row actions** (`MoreHorizontal`, named "Ações de {nome}"): "Ver as marcações do dia" (opens the sheet), "Incluir marcação" (owner or `time_punch:update`; `punch-adjustments.md`), "Ver o mês" (`/funcionarios/{id}/ponto?mes=yyyy-MM`), "Ver funcionário" (`/funcionarios/{id}`).

## Components

`PageHeader`, `Button` (`outline`, icon), `DateInput`, `Table` (not `DataTable`: it has no pager), `Badge` (6.9, staff), `Alert` (the strip, 6.16), `DropdownMenu`, `Sheet` (`DayPunchesSheet` of `punch-adjustments.md`), `Duration`, `Empty`, `Skeleton`, `RequirePermission`. Local to `features/staff`: `DayNav`.

## Filters

| Control | Label | Options | URL | API |
|---|---|---|---|---|
| Dia | the date button, "16/10/2026" with the weekday beside it | `DateInput` with the calendar; "Hoje" (`outline`); "‹" and "›" (the next-day button is disabled on today; a future day cannot be chosen) | `dia` (`yyyy-MM-dd`, default today in Brasília) | see Actions |

There is no search or other filter: the team is small.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page; change the day | puts `dia` in the URL, reads the employees, and each one's sheet for the month of the day (also the previous month's when the day is the 1st, for a night shift still open, and the months of the strip) | `GET /employees?status=all&per_page=100` (`staff_employee_list`); for each employee `GET /employees/{id}/time-sheets/{yyyy-mm}` (`staff_time_sheet_get`), in parallel |
| Open a day or an employee | opens `DayPunchesSheet` for that employee and day | `GET /time-punches?employee_id=&from=&to=` (`staff_time_punch_list`) |
| Incluir marcação | `punch-adjustments.md` | `POST /employees/{id}/time-punches` |
| Ver o dia (the strip) | sets `dia` | none |
| Tentar de novo (a row) | reads that employee's sheet again | the sheet call |

Why N sheets and not one call: the pairs, the 24-hour pairing window, the mark for a pair over 12 hours, and the night shifts are computed by the API's sheet; the list of punches only has the punches, and the screen would have to repeat that rule. With 3 registered employees per company the N calls are small, but **diaristas can outnumber them in the harvest** (dozens of calls per page open), so the N calls are the fallback and the recommendation is a day endpoint (open points).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the navigator, and 3 skeleton rows |
| Loading, again (another day) | the rows at `opacity-60`, `aria-busy="true"` |
| A row's sheet fails | that row reads "Não foi possível carregar o ponto de {nome}." with the button "Tentar de novo"; the other rows show |
| Empty (nobody punched and nobody is listed without a punch) | `Empty` with icon `CalendarClock`, title "Nenhum funcionário neste dia", text "Ninguém bateu o ponto nem precisava bater em 16/10/2026.", button "Cadastrar funcionário" (only with `employee:create`). When only diaristas without punches were active, the table is replaced by the line "Nenhum ponto registrado neste dia." and the closed group stays |
| Today, nobody punched yet | the rows with "Sem marcação ainda" (today only) |
| Error loading the employees | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` without `time_punch:read`; with it but without `employee:read`, `Alert` (`info`): "Para ver o ponto do dia, você também precisa de permissão para ver Funcionários. Fale com um dono da companhia." |
| A month closed | the day's rows look the same; the sheet marks the closed month (`punch-adjustments.md`) |

## Responsive

360 px as above: rows are list items of at least 64 px; the tap target is the whole item. From 768 px the table shows its columns. Between 768 and 1023 px "Horas" goes under the pairs.

## Accessibility

- `h1` "Ponto"; the table has a hidden `caption` "Ponto de 16/10/2026"; the actions column header is the hidden text "Ações".
- The day's navigator buttons are named "Dia anterior" and "Próximo dia"; changing the day announces politely "Ponto de 17/10/2026: 3 funcionários".
- The situation is a word with an icon; the pairs are text ("Entrada às 07:58, saída às 11:30").
- The strip is `role="status"`; its buttons are named "Ver o dia 13/10/2026 de José da Silva". The group of diaristas is a disclosure button named "Mostrar os diaristas sem marcação neste dia (2)" with `aria-expanded`.

## Acceptance criteria covered

| AC | Where |
|---|---|
| time-clock AC-4 (an Entrada open for more than 24 hours: "Marcação incompleta", hours of the closed pairs) | the row and the strip |
| AC-4a (13:00 to 07:00 is a pair of 18h00 marked "Jornada com mais de 12 horas"; the manager adds the forgotten Saída with a reason; a real 14h shift counts in full with the same mark) | the mark on the row, the first line of the strip, and "Incluir marcação" |
| AC-17a (a diarista with an account punches; the days he does not come are not missing) | the closed group "Diaristas sem marcação neste dia" and the kind badge |
| AC-5 (a night shift counts on the Entrada's day) | the row of the Entrada's day |
| AC-7 (`time_punch:read` sees every employee by day; without it, 403) | the page and its `ForbiddenState` |
| AC-8 (the manager adds the forgotten punch with a reason) | "Incluir marcação", from the row or the sheet |
| expected-hours AC-13 (the registered absence, or the holiday, in place of a missing punch) | "Situation" |

## Open points

- **A day endpoint (decided: asked of the product-owner).** With diaristas the number of employees to read per page can reach dozens, so the page is written for `GET /time-sheets/day?date=` (every employee's line for the day: pairs, hours, marks, kind) and for the days to check in the last 30 days, instead of N sheets. Until the endpoint exists, the page reads N sheets in parallel (the fallback described above), which is fine up to about ten employees. The names of the endpoint and of its fields are the product-owner's.
- **Permissions.** The page also needs `employee:read`; the manager and the owner have both. If a role should read the ponto without reading employees, the API needs to send the employee's name with the punches.
- Slice 2 adds a counter of pending photo checks (`face_check:read`) to this page; not designed.
