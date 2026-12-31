# Ponto de um funcionário (o mês)

**Route:** `/funcionarios/{id}/ponto` (`?mes=yyyy-MM`) · **Layout:** App · **Users:** the manager (gestor) and the owner · **Permission to open:** owner or `time_punch:read` and `employee:read`; including punches, the expected hours, the absences, and closing a month need `time_punch:update`; only the owner reopens one · **Company kinds:** farm and grain merchant · Desktop first (a phone works)

Rules: `backend/crates/staff/docs/time-clock.md` (Pairs and hours, The monthly sheet, TimeSheetClosing, Usecases: `sheet`, `close`, `reopen`, Routes, Errors, Audit). `backend/crates/staff/docs/expected-hours.md` (What a day expects, Absence). Features: `docs/product/features/time-clock.md` (AC-3, AC-4, AC-5, AC-7, AC-11, AC-12), `docs/product/features/expected-hours.md` (AC-1, AC-6, AC-7, AC-10, AC-13). Patterns: `design-system.md` 3.5, 6.1, 6.9, 7.4, 8, 9.

## Purpose

One employee, one month: every day with its pairs and hours, what needs fixing, and the month's life cycle: **print the sheet, have it signed, close the month**. At the end of the month the printed sheet is the record; once the employee signs it, the month is closed and its punches stop changing.

The page makes the cycle visible in one block, so the manager never has to remember the order:

```mermaid
stateDiagram-v2
    [*] --> EmAndamento : o mês ainda não terminou
    EmAndamento --> Aberto : passou o último dia
    Aberto --> Aberto : ajustar marcações (incluir, alterar, desconsiderar)
    Aberto --> Fechado : imprimir, o funcionário assina, Fechar mês (data da assinatura)
    Fechado --> Aberto : Reabrir mês (com motivo)
```

## Layout

Desktop, a month that ended and is still open:

```
+------------------------------------------------------------------------------+
| Funcionários / José da Silva / Ponto                                         |
|                                                                              |
| Ponto de José da Silva                                                       |
| [<]  Outubro de 2026  [>]                                                    |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (i) Folha de outubro: aberta                                             | |
| |     Imprima a folha, peça para José assinar e feche o mês com a data da  | |
| |     assinatura. Depois de fechado, as marcações não mudam.               | |
| |     [ Imprimir folha ]  [ Fechar mês ]                                   | |
| +--------------------------------------------------------------------------+ |
| (!) 2 dias para conferir: 13/10/2026 (jornada com mais de 12 horas),         |
|     09/10/2026 (marcação incompleta).  Ver o dia                             |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Dia          Marcações                       Horas   Situação        [..]| |
| |--------------------------------------------------------------------------| |
| | 01 qua       07:58 → 11:30 · 13:00 → 17:32    8h04                    [..]| |
| | 02 qui       07:50 → 11:30 · 13:00 → 17:30    8h40   [Ajustado]       [..]| |
| | 03 sex       Sem marcação                       —                     [..]| |
| | ...                                                                      | |
| | 09 sex       07:58 → 11:30 · 13:00 → …        3h32   [Marcação incompleta][..]| |
| | 13 seg       06:00 → 20:00                   14h00   [Jornada com mais de 12 horas][..]| |
| |--------------------------------------------------------------------------| |
| | Total do mês                                  142h30   18 dias com marcação | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

`max-w-4xl`. Phone (360 px): the block's buttons are full width at 44 px, "Imprimir folha" first; each day is a list item (date and weekday, the pairs below, the hours at the right, the marks under), tapping opens the day's sheet; the total is the last item.

**The month block (the heart of the page)** is an `Alert` whose title is the state of the sheet, with the buttons for what comes next:

| State | Variant and title | Text | Buttons |
|---|---|---|---|
| The month has not ended (the current one) | `info`, "Folha de outubro: o mês ainda não terminou" | "A folha só pode ser assinada e fechada depois de 31/10/2026. Você já pode ver como ela está." | "Ver a folha" (`outline`, goes to the print page, which prints it as partial); "Fechar mês" is not drawn |
| The month has not begun | `info`, "Folha de novembro: o mês ainda não começou" | "Você já pode ver aqui as ausências registradas para este mês." | none: an empty sheet with signature lines is never offered |
| Ended, open | `info`, "Folha de outubro: aberta" | "Imprima a folha, peça para {nome} assinar e feche o mês com a data da assinatura. Depois de fechado, as marcações não mudam."; without `time_punch:update`, "Imprima a folha, peça para {nome} assinar e entregue a quem ajusta o ponto, para fechar o mês. Depois de fechado, as marcações não mudam." | "Imprimir folha" (`default`), "Fechar mês" (`outline`, owner or `time_punch:update`) |
| Closed | `success`, "Folha de outubro: mês fechado" | "Assinada em 03/11/2026. Fechado por Ana Souza em 03/11/2026 às 10:12." | "Imprimir folha" (`outline`), "Reabrir mês" (`outline`, only the owner) |

The title always carries the hidden prefix "Situação: ". A month reopened is an open month again (who reopened it and why are in the audit).

**Days to check** are listed in a second `Alert` (`warning`, 6.16 style) right under the block, only when there are any: "{n} dias para conferir:" followed by each date with its reason in words, "13/10/2026 (jornada com mais de 12 horas)", "09/10/2026 (marcação incompleta)", "16/10/2026 (escolha do funcionário para conferir)", and every reason of a day that has more than one, "13/10/2026 (jornada com mais de 12 horas, escolha do funcionário para conferir)", each date a link "Ver o dia" that opens the day's sheet. A **pair over 12 hours** (the pairing window is 24 hours) counts in full and carries the mark "Jornada com mais de 12 horas" because it is how a forgotten Saída shows up; an **Entrada open for more than 24 hours** is "Marcação incompleta" and counts nothing; a **role the employee picked and nobody checked** holds the closing. It is a reminder before printing: a real long shift keeps its mark and prints with it. Closing the month checks these days (`time-sheet-closing-dialogs.md`).

**The table** has one row per day of the month, in order, from the 1st: day and weekday ("01 qua"), the pairs (each "07:58 → 11:30", joined by " · " on a desktop, one per line on a phone), the hours (`Duration`, `text-right`), the marks (6.9, staff: Ajustado, Desconsiderado, Jornada com mais de 12 horas, Marcação incompleta, Em andamento), and the row menu. A pair over 12 hours is written in full ("13:00 → 07:00 (17/10)") on the day of its Entrada. A night shift appears on the day of its Entrada: "22:00 → 06:00 (17/10)". A day with no punch is "Sem marcação" in `text-muted-foreground`. The `tfoot` has the totals: the hours, and "{n} dias com marcação" ("1 dia com marcação"). For a **diarista** the label reads "{n} dias com marcação (dias trabalhados)" ("1 dia com marcação (dia trabalhado)"): his days with punches are his days worked, and a day with no punch is plain "Sem marcação", never "incompleta" or "falta" (AC-17a). The kind (a `Badge` Registrado or Diarista) sits beside the title, and the start is "Início" in the printed sheet.

**Row actions** (named "Ações do dia 13/10/2026"): "Ver as marcações" (opens `DayPunchesSheet`, `punch-adjustments.md`), "Incluir marcação" (owner or `time_punch:update`; only until today, there and in the day's sheet), and, for a Registrado, "Registrar ausência" with that day, or "Remover ausência" (destructive) on a day of an absence. In a closed month all but the first are disabled with the second line "Mês fechado. Para ajustar, o dono precisa reabrir o mês.".

**Header.** Breadcrumb "Funcionários / {nome} / Ponto" (below 640 px a single link "Funcionários"); title "Ponto de {nome}"; the `MonthNav` (the same as `my-time.md`), whose limits are the admission month and, for a Diarista or a PJ, the current month: for a Registrado the coming months open too, because an absence registered ahead is seen and removed there; "Mais ações": "Ver funcionário" (`/funcionarios/{id}`, with `employee:read`) and, for a Registrado with `time_punch:update`, "Horário previsto" and "Registrar ausência" (today in the current month, the 1st in another one), disabled in a closed month with the same second line. The history of every adjustment is already in the day's sheet (`punch-adjustments.md`); the audit list is reached from the employee's page.

### Expected hours and absences

A Registrado with a schedule (`expected-hours-dialogs.md`) has them beside the worked ones. **Without a schedule and without an absence, the page is the one above** (also with a server from before the fields).

```
| Dia     Marcações       Previsto Trabalhado Diferença  Situação             [..]|
| 12 seg  08:00 → 13:00       0h00       5h00     +5h00  [Feriado]            [..]|
| 13 ter  Sem marcação        8h00       0h00     −8h00  [Sem marcação]       [..]|
| 14 qua  —                   8h00       0h00     −8h00  [Falta justificada]  [..]|
| 16 sex  07:58 → 11:30 · …   8h00       8h04     +0h04                       [..]|
| 19 seg  —                   0h00       0h00      0h00  [Férias]             [..]|
| Total até 31/10           100h00      89h04   −10h56                            |
| Total do mês                          89h04  13 dias com marcação               |
```

- **The columns** "Previsto", "Trabalhado" (the "Horas" of today), and "Diferença" are there when any day of the month has expected hours; with only absences, just the word in "Situação". The server makes every number; the screen adds nothing up.
- **Previsto** is "—" ("sem horário previsto") on a day out of a schedule or of the employment. **Diferença** has its sign ("+0h04", "−8h00", "0h00") and is read in words ("4 minutos a mais", "8 horas a menos", "nenhuma"); "—" ("não calculada") today, on a coming day, and with an Entrada in progress.
- **Situação** starts with the day's word, a badge of `patterns-badges.md`: Feriado, Folga, Férias, Falta justificada, Falta, Sem marcação. "Marcações" is "—" where a word explains the day.
- **The totals block**, above the table and last on a phone, only with expected hours: the heading "Outubro" ("Outubro, até 15/10" while the month goes on; "Outubro, de 05/10 até 31/10" when the hours start later), "Previsto 100h00 · Trabalhado 89h04 · Diferença −10h56", the days of each word without the zeros ("1 feriado, 1 folga, 12 dias de férias, 1 falta justificada, 1 dia sem marcação"), and "A diferença é só a conta entre o previsto e o trabalhado. Não é hora extra nem banco de horas, e não muda nenhum pagamento." The same period names the first row of the `tfoot`, "Total até 31/10" or "Total de 05/10 até 31/10"; "Total do mês" stays, with the days outside a schedule too.
- **On a phone and up to 1023 px**, a list: the badge under the date, the pairs, and the three figures, each under its label, in place of the hours at the right.

**Removing an absence** asks first (`ConfirmDialog`): "Remover a ausência?", "Férias de 19/10 a 30/10. O período inteiro é removido. Para mudar, registre de novo." (one day: "Folga em 17/10. Para mudar, registre de novo."), "Cancelar" and "Remover". An absence is found by its dates, so one that the sheet doesn't count (after the termination) can go too.

## Components

`PageHeader` with `Breadcrumb`, `MonthNav`, `Alert`, `Table`, `Badge` (6.9, staff), `Button`, `DropdownMenu`, `Duration`, `Sheet` (`DayPunchesSheet`), `Dialog` (`time-sheet-closing-dialogs.md`), `Skeleton`, `Empty`, `RequirePermission`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page; change the month | puts `mes` in the URL (default: the current month in Brasília), reads the employee and the sheet | `GET /employees/{id}` (`staff_employee_get`); `GET /employees/{id}/time-sheets/{yyyy-mm}` (`staff_time_sheet_get`): the header, the days (pairs, disregarded punches, hours, marks), the totals, and the closing (`signed_on`, who, when) |
| Imprimir folha; Ver a folha | goes to `/funcionarios/{id}/ponto/{yyyy-MM}/folha` | none |
| Fechar mês; Reabrir mês | the dialogs of `time-sheet-closing-dialogs.md` | `POST …/close`, `POST …/reopen` |
| Ver as marcações; Incluir marcação | `punch-adjustments.md` | `GET /time-punches`, `POST /employees/{id}/time-punches` |
| Horário previsto; Registrar ausência | `expected-hours-dialogs.md`; the sheet is read again | `…/work-schedules`, `POST /employees/{id}/absences` |
| Remover ausência | the toast "Ausência removida." and the sheet is read again | `DELETE /absences/{id}` (`staff_absence_remove`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the breadcrumb, title, and navigator; skeleton of the block and 8 rows |
| Loading, again (another month) | the block and rows at `opacity-60`, `aria-busy="true"` |
| Empty month | the block as above; the table shows one row "Nenhuma marcação em outubro de 2026."; "Incluir marcação" stays in the row menu of any day until today |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para funcionários" |
| No permission | `ForbiddenState` without `time_punch:read`; read-only (no "Fechar mês", "Reabrir mês", "Incluir marcação") with only `time_punch:read` |
| Removing an absence: 422 `month_closed`, 409 `conflict` | the API's message in the dialog, and the sheet is read again; 404: the toast "Essa ausência já tinha sido removida." |
| A purged partner | the title reads "Ponto de uma pessoa removida"; the dates and hours stay |

## Responsive

360 px as above. From 768 px the table shows its columns; with expected hours, whose table has seven, from 1024 px, and the list below that. The month block is above the table on every width, so the next step is the first thing seen.

## Accessibility

- `h1` "Ponto de {nome}" (`<title>` "Ponto de {nome} · {APP_NAME}"); the block's title is an `h2`; the table has a hidden `caption` "Ponto de outubro de 2026" and the totals are the `tfoot`.
- The block is `role="status"`; its state is a word and an icon, never color alone. A polite status announces the month after it changes: "Outubro de 2026: 18 dias com marcação, 142h30. Mês fechado."; with expected hours, "Outubro de 2026: 13 dias com marcação, 89h04, previsto 100h00, diferença 10 horas e 56 minutos a menos."
- The buttons are named "Imprimir folha de outubro de 2026", "Fechar o mês de outubro de 2026", "Reabrir o mês de outubro de 2026" (the visible words start the names).

## Acceptance criteria covered

| AC | Where |
|---|---|
| time-clock AC-3, AC-4, AC-5 (pairs, an Entrada open for more than 24 hours, a night shift on the Entrada's day and month) | the rows and the total |
| AC-4a (a pair of 18h00 marked "Jornada com mais de 12 horas"; a real 14h shift counts in full with the same mark) | the mark, the alert "dias para conferir" |
| AC-17a (a diarista's days with punches are his days worked) | the label of the total |
| AC-7 (`time_punch:read` sees the sheets of everyone) | the page |
| AC-11 (the printed sheet) | "Imprimir folha" → `time-sheet-print.md` |
| expected-hours AC-1 (nothing changes without a schedule and an absence), AC-6, AC-7, and AC-10 (the figures, the words, the totals, and the sentence), AC-13 (who sees, who changes) | "Expected hours and absences" |
| AC-12 (close with the date of the signature, `month_not_ended`, `month_already_closed`, reopen with a reason) | the month block and `time-sheet-closing-dialogs.md` |

## Open points

- The block's cycle (print, sign, close) is the user's: "the monthly sheet is printed and signed, and a signed month is closed". Whether to remind the manager when a month ended and is still open (a strip on `/ponto`) is not decided; it is not designed.
- Slice 2 adds the pending checks of each day; not designed.
- The texts of the expected hours that the drawing didn't have, to approve: "Total de 05/10 até 31/10", the hidden "sem horário previsto" and "não calculada", and "Essa ausência já tinha sido removida."
