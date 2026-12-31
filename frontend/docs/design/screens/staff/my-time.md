# Meu ponto

**Route:** `/meu-ponto` (`?mes=yyyy-MM`) · **Layout:** App · **Users:** the employee, on his phone · **Permission to open:** none: the account must be linked to a current employee (`GET /employees/me` answers 200) · **Company kinds:** farm and grain merchant · **Designed phone-first** (6.22, rules 10 to 15)

Rules: `backend/crates/staff/CLAUDE.md` (The employee himself), `backend/crates/staff/docs/time-clock.md` (TimePunch, TimePunchAdjustment, TimeSheetClosing, Pairs and hours, The monthly sheet, Usecases: `list_own`, `sheet_own`, Routes). `backend/crates/staff/docs/expected-hours.md`. Features: `docs/product/features/time-clock.md` (AC-3, AC-4, AC-5, AC-6, AC-8, AC-17), `docs/product/features/expected-hours.md` (US-3, AC-1, AC-6). Patterns: `design-system.md` 6.6, 6.7, 7.4, 9, and 6.22 (phone-first screens, rules 10 to 15).

## Purpose

The employee checks his own hours without asking anyone: every day of a month with its punches, the hours worked, and what a manager changed and why. It is a reading page: he cannot ask for an adjustment or sign here (out of scope, `time-clock.md`). To punch, he goes back to "Início".

Two things this page must make plain, because they are what he will question: a day that is **incomplete** (an Entrada with no Saída), and a punch that a **manager adjusted**, with who, when, and why.

## Layout

Phone, 360 px:

```
+--------------------------------+
| [=] Cerealista Boa Safra   (JS)|
|--------------------------------|
| < Início                       |  link, 48 px
| Meu ponto                      |  h1
|                                |
| [<]  Outubro de 2026  [>]      |  month navigator, buttons 48 px
|                                |
| Total do mês           142h30  |
| Dias com marcação      18      |
| [Mês fechado] Folha assinada em|
| 03/11/2026.                    |  only for a closed month
|                                |
| +----------------------------+ |
| | 16  qui               8h04 | |  newest day first
| | 07:58 → 11:30              | |
| | 13:00 → 17:32              | |
| +----------------------------+ |
| | 15  qua      [Ajustado] 7h30| |
| | 07:50 → 11:30              | |
| | 13:00 → 16:50              | |
| +----------------------------+ |
| | 14  ter                    | |
| | Sem marcação               | |
| +----------------------------+ |
| | 13  seg   [Marcação        | |
| |            incompleta] 3h32| |
| | 07:58 → 11:30              | |
| | 13:00 → —                  | |
| ...                            |
+--------------------------------+
```

- The month navigator: two `outline` icon buttons ("Mês anterior", "Próximo mês", 48 px) around the month's name as an `h2` ("Outubro de 2026"). The next-month button is disabled in the current month; the previous-month button is disabled in the month of the admission (`GET /employees/me`, `admitted_on`).
- **The list** has one item per day, newest first, from today (or the month's last day) down to the 1st, so a forgotten day shows as "Sem marcação" and not as a gap. A future day does not appear. A day is a list item with the date and weekday at the left ("16 qui"), the hours at the right (`Duration`, `text-lg`), the pairs below as "07:58 → 11:30" (`tabular-nums`, `text-base`), and the marks as badges under the date.
- **A night shift** is written on the day of its Entrada, with the Saída's date when it falls on another day: "22:00 → 06:00 (17/10)". A month's last night shift that ends on the next month's day 1 appears only here, in the month of the Entrada.
- **An open Entrada:** "13:00 → —" and one of the two marks: **Em andamento** (less than 24 hours old) or **Marcação incompleta** (older; it counts nothing). The day's hours add only the closed pairs ("3h32").
- **A pair over 12 hours** (a long shift, or a Saída he forgot that the next morning's punch closed) is written in full, "13:00 → 07:00 (17/10)", counts in full (18h00), and carries the mark **Jornada com mais de 12 horas** (`warning`, `ClockAlert`). The mark is for the manager to check; for the employee the day's detail adds the line "A jornada passou de 12 horas. Se você esqueceu de bater a saída, avise seu gestor." No error is shown to him: it is a prompt to look.
- **A diarista** sees the same page. The summary line reads "Dias com marcação" followed by "(dias trabalhados)" in `text-muted-foreground`, and a day with no punch reads "Sem marcação" like any other, never "falta" or "incompleta": the days he does not come are not a problem (AC-17a).
- **Expected hours and absences** (`employee-time-sheet.md`, the same numbers and words): with a schedule, the totals block comes after "Dias com marcação", and each day has the three figures ("Previsto", "Trabalhado", "Diferença") in place of the hours at the right; a day with a word (Feriado, Folga, Férias, Falta justificada, Falta, Sem marcação) has its badge under the date in place of the text "Sem marcação". **He only reads:** no schedule, no absence to register or remove. Without a schedule and without an absence, the page is the one above.
- **Ausências até 30/11** (the current month of a Registrado): the list stops today, so the absences whose last day is after today have a `surface` block under the totals, with that `h2` and one line each, the one under way included: "Férias de 19/10 a 30/10", "Folga em 17/10". They are the `absences` of this month's sheet and of the next one's, so the title says the last day read, the end of next month: one that starts after it shows later. No absence, no block. When next month can't be read, the block says "Não foi possível ver as ausências do mês que vem.", with "Tentar de novo", and the page stays.
- **A disregarded punch** is not in the pairs. The day shows the mark **Desconsiderado** and the punch is in the day's detail, struck through.
- **Tapping a day with punches** opens the day's detail in a bottom `Sheet` (below). A day with no punch is not a button.
- From 768 px: the same list, `max-w-lg`, centered; the month navigator stays above it.

### The day's detail (bottom `Sheet`)

```
+--------------------------------+
| quinta-feira, 16/10/2026   [X] |  title; hidden description
| Trabalhado: 8h04               |
|                                |
| Entrada                  07:50 |
| [Ajustado]                     |
|   Você marcou 07:58; foi       |
|   ajustado para 07:50 por Ana  |
|   Souza em 17/10/2026 às 14:32.|
|   Motivo: Relógio do celular   |
|   atrasado.                    |
| Saída                    11:30 |
| Entrada                  13:00 |
| Saída                    17:30 |
| [Ajustado]                     |
|   Incluído por Ana Souza em    |
|   17/10/2026 às 14:32.         |
|   Motivo: Esqueceu de bater a  |
|   saída.                       |
|                                |
| Desconsiderada                 |
|   ~~09:12~~  Motivo: Toque sem |
|   querer.                      |
|                                |
| [          Fechar            ] |
+--------------------------------+
```

- One row per punch, in order, with the role word at the left and the time at the right. An adjusted punch shows the mark and a short paragraph in words (never a table): who, when, and the reason; a changed one also says the time he marked and the time it became; an added one says it was included by the manager.
- With expected hours, the line under "Trabalhado": "Previsto: 8h00 · Diferença: +0h04".
- A punch he made himself and nobody touched has no paragraph.
- A disregarded punch is under its own heading, "Desconsiderada", with the time struck through (the word is there too, so the strike is not the only signal) and the reason.
- The sheet has `max-h-[85dvh]`, scrolls inside, and its only button is "Fechar" (48 px).

## Components

`PageHeader` (title; the "Início" back link is the phone's breadcrumb), `Button` (icon, `outline`), `Badge` (6.9, staff), `Sheet` (side `bottom`), `Duration` and `DateTime` (7.10), `Skeleton`, `Empty`, `Alert`. Local to `features/staff`: `MonthNav` (the navigator, shared with `employee-time-sheet.md`), `DayItem`, `DayDetailSheet`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page; change the month | puts `mes` in the URL (default: the current month in Brasília), then reads the sheet | `GET /employees/me/time-sheets/{yyyy-mm}` (`staff_time_sheet_own`): the days with their pairs, disregarded punches, hours, marks, and the closing; in the current month of a Registrado, also next month's, for "Ausências até 30/11"; `GET /employees/me` for the admission date and the kind |
| Open a day | opens the sheet and reads that day's punches with their adjustments | `GET /employees/me/time-punches?from={yyyy-MM-dd}&to={yyyy-MM-dd}` (`staff_time_punch_list_own`) |
| < Início | goes to `/inicio` | none |

What the sheet's response must carry for this page (names are the proposal; confirm in `openapi.json` when the module is built): for each day, `date`, `minutes`, `incomplete`, `in_progress`, `pairs[]` (`entry` and `exit`, each with the punch's time and whether it is adjusted; `exit` is `null` for an open Entrada; `long` is true for a pair over 12 hours), and `disregarded[]`; the month's `totals` (`days_with_punches`, `minutes`); and `closing` (`signed_on`) or `null`. For the adjustments: each punch's `adjustments[]` with `kind`, `before`, `after`, `reason`, `created_at`, and the manager's name (`adjusted_by_name`).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real title and navigator; 6 skeleton items |
| Loading, again (another month) | the list at `opacity-60`, `aria-busy="true"` |
| Empty month (no punch and no word on any day) | `Empty` with icon `Clock`, title "Nenhum ponto em outubro de 2026", text "Quando você registrar o ponto, ele aparece aqui.", button "Ir para o início" |
| A day with no punch | "Sem marcação" in `text-muted-foreground` |
| Closed month | the line under the totals: badge **Mês fechado** (`secondary`, `Lock`) and "Folha assinada em 03/11/2026." |
| Detail loading | 3 skeleton rows in the sheet |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Before the admission (`not_admitted_yet`) | the same `Empty` as `employee-home.md`, with the start date |
| Not an employee (404 / 422 `not_an_employee`) | the same `Empty` as `employee-home.md` |
| 401 | the global handling (section 9) |
| No permission | not applicable |

## Responsive

Phone first, as above. Targets are 48 px (the navigator, the day items are at least 64 px tall). Nothing is a table, so nothing scrolls sideways at 320 px or 200% zoom. The month's name does not wrap under the buttons (`text-lg`, `truncate` is never used on it).

## Accessibility

- `h1` "Meu ponto" (`<title>` "Meu ponto · {APP_NAME}"); the month is an `h2`; the day detail's title is the sheet's accessible name, with the hidden description "Marcações do dia, com os ajustes do gestor."
- The month navigator's buttons are named "Mês anterior" and "Próximo mês"; a disabled one keeps its name. When the month changes, a polite status says "Outubro de 2026: 18 dias, 142h30." ("1 dia" for one), and with expected hours ", previsto 100h00, diferença 10 horas e 56 minutos a menos".
- A day item is a `button` named "16 de outubro, quinta-feira, 8h04 trabalhadas, ajustado" (date, hours, marks; with expected hours, "8h04 trabalhadas, previsto 8h00, diferença: 4 minutos a mais", and the day's word), so the list reads in one phrase each.
- The marks are words with an icon, never color alone; the struck-through time also has the word "Desconsiderada".
- Focus returns to the day's item when the sheet closes.

## Acceptance criteria covered

| AC | Where |
|---|---|
| time-clock AC-3 (Entrada 07:58, Saída 11:30, Entrada 13:00, Saída 17:32, 8h04) | the day item and its pairs |
| AC-4 (an Entrada open for more than 24 hours: "Marcação incompleta" and 3h32) | the mark and the hours of closed pairs; the open pair "13:00 → —" |
| AC-4a (13:00 to 07:00 the next morning is a pair of 18h00 on the first day, marked "Jornada com mais de 12 horas"; a real 14h shift counts 14h00 with the same mark) | the pair "13:00 → 07:00 (17/10)", its hours, and the mark |
| AC-17a (a diarista's days with punches are his days worked; the days he does not come are not missing) | the summary label and the neutral "Sem marcação" |
| AC-5 (a night shift counts on the Entrada's day, in the month of the Entrada) | "22:00 → 06:00 (17/10)" on the day of the Entrada |
| AC-6 (he sees only his own punches) | there is no employee parameter: the route is `/employees/me/...` |
| AC-8 (he sees the mark and the reason of an adjustment) | the day's detail |
| AC-17 (360 px, one-handed) | the layout above |
| expected-hours US-3, AC-1, AC-6 | "Expected hours and absences" |

## Open points

- "Ausências até 30/11" and its line without an answer: texts to approve. The API has no list of the employee's coming absences, so the page reads the sheet of next month.
- The employee cannot print the sheet or sign in the app; the manager prints it (`employee-time-sheet.md`). If employees should see a printable view of their own sheet, it is a later screen.
- The adjustment's author appears as a name: the API needs to send it (a flat `adjusted_by_name`, as the other modules do). A user removed later would show "Gestor removido".
- Slice 2 adds the check's status to each punch ("Conferido", "Sem foto"); not designed.
