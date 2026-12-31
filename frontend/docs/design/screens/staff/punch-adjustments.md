# Marcações de um dia e ajustes

**Route:** none of its own: a `Sheet` (`DayPunchesSheet`) and three `Dialog`s, opened from `/ponto` (`time-clock-day.md`) and from `/funcionarios/{id}/ponto` (`employee-time-sheet.md`) · **Layout:** App · **Users:** the manager (gestor) and the owner · **Permission:** to see the punches, owner or `time_punch:read`; to include, change, or disregard, owner or `time_punch:update`. An employee never adjusts a punch, not even his own · **Company kinds:** farm and grain merchant · Desktop first

Rules: `backend/crates/staff/docs/time-clock.md` (TimePunch, TimePunchAdjustment, Pairs and hours, TimeSheetClosing, Usecases: `add`, `change`, `disregard`, `list`, Routes, Errors, Audit). Features: `docs/product/features/time-clock.md` (AC-4a, AC-8, AC-9, AC-10, AC-12). Patterns: `design-system.md` 6.4, 6.5, 7.4, 7.5, 9.

## Purpose

Fix what the clock got wrong, and leave a trace. The employee forgot to punch, punched at the wrong time, or tapped by mistake: the manager **includes**, **changes**, or **disregards** a punch, always with a reason. The original is never lost: a changed punch keeps its first time in the history, and a disregarded one stays visible with the word "Desconsiderado". The employee sees the mark, who did it, when, and why (`my-time.md`).

The sheet shows the day's punches and what happened to each; the dialogs are the three ways to change them.

## The day's punches (`DayPunchesSheet`)

A `Sheet` from the right on a desktop (`sm:max-w-md`) and from the bottom below 768 px (`max-h-[85dvh]`).

```
+--------------------------------------------+
| Marcações de José da Silva            [X]  |
| quinta-feira, 16/10/2026                   |
| Trabalhado: 3h32                           |
|                                            |
| [ + Incluir marcação ]                     |
|                                            |
| Entrada                             07:50  |
| [Ajustado]                                 |
|   Marcada às 07:58 pelo funcionário.       |
|   07:58 → 07:50 · Ana Souza · 17/10/2026   |
|   14:32. Motivo: Relógio do celular        |
|   atrasado.                                |
|   [ Alterar ] [ Desconsiderar ]            |
| ------------------------------------------ |
| Saída                               11:30  |
|   Marcada às 11:30 pelo funcionário.       |
|   [ Alterar ] [ Desconsiderar ]            |
| ------------------------------------------ |
| Entrada                             13:00  |
| [Em andamento]                             |
|   Marcada às 13:00 pelo funcionário.       |
|   [ Alterar ] [ Desconsiderar ]            |
|                                            |
| Desconsideradas                            |
|   09:12  Desconsiderada por Ana Souza em   |
|   16/10/2026 às 15:01. Motivo: Toque sem   |
|   querer.                                  |
+--------------------------------------------+
```

- **One block per punch**, in time order. The first line is the role word at the left (`Entrada` or `Saída`, from the sheet's pairs, matched by the punch's id) and the time at the right (`text-lg`, `tabular-nums`). Under it, marks, then in words: how it was made ("Marcada às 07:58 pelo funcionário." for origin `employee`, "Incluída por {gestor} em {data} às {hora}." for origin `manager`), then each adjustment, newest first, as a line "{antes} → {depois} · {quem} · {data} {hora}. Motivo: {texto}." (a changed punch), "Incluída por … Motivo: …" (an added one), or "Desconsiderada por … Motivo: …".
- **The day's header** shows the hours worked (`Duration`) and the marks of the day.
- **A pair over 12 hours** (the pairing window is 24 hours; AC-4a): both of its punches carry the mark **Jornada com mais de 12 horas**, and above the blocks an `Alert` (`warning`, `role="status"`) says "A jornada de 13:00 de 16/10 até 07:00 de 17/10 passou de 12 horas (18h00). Se faltou uma Saída, inclua a marcação que falta." with the button "Incluir marcação" (the same as the header's). The pair counts in full until it is fixed; once the manager adds the forgotten Saída (with a reason), the sheet is read again and the day shows the right pairs, with the next morning's punch an Entrada of its own day. A real long shift (06:00 to 20:00) keeps the mark and counts 14h00: the mark asks to look, it does not say the pair is wrong. The pair may span two days, so the alert is drawn on the sheet of either day.
- **An Entrada open for more than 24 hours** has the mark **Marcação incompleta** and counts nothing; the same `Alert` text reads "A Entrada de 13:00 não tem Saída. Se faltou uma Saída, inclua a marcação que falta."
- **A disregarded punch** is under its own heading, "Desconsideradas", with its time struck through and the word. It has no buttons: a disregarded punch cannot change or be disregarded again (`punch_disregarded`).
- **A role the employee picked** (mark "Conferir") says "O funcionário escolheu Entrada, diferente da sugestão do sistema. Falta conferir." and has, with `time_punch:update`, "Aceitar escolha" (saves at once) and "Usar a ordem do sistema" (a dialog with the required "Motivo"). In a closed month only "Aceitar escolha" works. Checked, the line says so, with when and the reason.
- **Buttons** per punch ("Alterar", "Desconsiderar", `outline` `sm`, 44 px on a phone) appear only with `time_punch:update`. In a closed month they are present and disabled, with the reason written once at the top of the sheet (state, not permission: section 8).
- **A closed month:** an `Alert` (`info`) at the top: "O mês de outubro de 2026 está fechado. Para ajustar, o dono precisa reabrir o mês." with the link "Ver o mês" (`/funcionarios/{id}/ponto?mes=2026-10`). "Incluir marcação" is disabled too.
- **Empty day:** "Sem marcação neste dia." and the button "Incluir marcação", which a day after today doesn't have.

**Reading the pairs.** The punches are paired by the order of the time (Entrada, Saída, Entrada, Saída), so an included or disregarded punch can change the role of the ones after it. Every dialog below says so in one line.

## The three dialogs

All are `Dialog`s (`sm:max-w-lg`, at most 4 fields), with the same reason field. After a success the dialog closes, the toast says what was done, the sheet and the page read their data again, and focus returns to the punch's block.

### Incluir marcação

```
+--------------------------------------------------+
| Incluir marcação para José da Silva         [x]  |
| Use quando ele esqueceu de bater o ponto. A      |
| marcação entra nas horas e ele vê o motivo.      |
|                                                  |
| Data                    Hora                     |
| [ 16/10/2026 ] [cal]    [ 17:30 ]                |
|                                                  |
| Motivo                                           |
| [ Esqueceu de bater a saída               ]      |
| 27/200                                           |
|                                                  |
| (i) As marcações são pareadas pela ordem do      |
|     horário (Entrada, Saída, Entrada…). Se faltou|
|     a Saída, informe o dia e a hora em que ele   |
|     saiu. Confira os pares depois de salvar.     |
|                [ Cancelar ] [ Incluir marcação ] |
+--------------------------------------------------+
```

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Data | `DateInput` (7.5) | `dd/mm/aaaa` | yes | the sheet's day (or today from a row's "Incluir marcação" on today) | "Informe a data." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." | part of `punched_at` |
| Hora | text, `inputMode="numeric"`, mask `00:00`, `autocomplete="off"`, `max-w-32` | `HH:mm` | yes | empty; autofocus | "Informe a hora." · "Hora inválida. Use hh:mm." · from the API: `invalid` on `punched_at` ("O horário não pode ser no futuro nem fora do período de trabalho do funcionário.") | `punched_at` (the date and time in Brasília, to the minute, sent with the offset; built with `@date-fns/tz`) |
| Motivo | `Textarea`, 2 rows, no counter; under it, "Não escreva sobre doença ou saúde." | none | yes | empty | "Informe o motivo do ajuste." (empty, or under 3 characters, as the API says) · "Use no máximo 10.000 caracteres." | `reason` |

Call: `POST /employees/{id}/time-punches` `{ punched_at, reason }` (`staff_time_punch_add`) → 201, or 200 when it was already saved. Toast: "Marcação incluída."

It sends the `Idempotency-Key` as [title-form](../finance/title-form.md) says, with one key per company, member and employee, and the `X-Company-Id` of the company on the screen: after a lost answer the same key goes again, also when the fields were edited, the dialog was opened again or the page was reloaded.

### Alterar marcação

Title "Alterar a marcação das 07:58"; description "Informe o novo horário e o motivo. O horário de antes fica no histórico, e ele vê o motivo."; at the top a `LabeledValue` "Marcação atual" ("16/10/2026 às 07:58, marcada pelo funcionário"). The fields are the three above, with the date and the time **prefilled with the punch's own**. The button is "Alterar marcação"; pending "Alterando…". A time equal to the current one shows under "Hora": "Informe um horário diferente do atual."

Call: `PATCH /time-punches/{id}` `{ punched_at, reason, version }` (`staff_time_punch_change`) → 200. Toast: "Marcação alterada."

### Desconsiderar marcação

Title "Desconsiderar a marcação das 07:58?"; text "Ela continua visível, marcada como Desconsiderado, mas sai do cálculo das horas. O funcionário vê o motivo."; the field "Motivo" (as above); the info line about the pairs; buttons "Voltar" and "Desconsiderar" (`destructive`). It has a field, so it is a `Dialog` and not an `AlertDialog` (6.5). Pending "Desconsiderando…".

Call: `POST /time-punches/{id}/disregard` `{ reason }` (`staff_time_punch_disregard`) → 200. Toast: "Marcação desconsiderada."

## States and texts (the three dialogs)

| State | What the user sees |
|---|---|
| Submitting | the button with `Spinner` and its pending label; the fields disabled |
| 422 `invalid` on `reason` | `FieldError` under "Motivo": the API's message, "Informe o motivo do ajuste."; focus on it |
| 422 `invalid` on `punched_at` | `FieldError` under "Hora" with the API's message; focus on it |
| 422 `month_closed` | `Alert` destructive in the dialog: the API's message, "Este mês já foi fechado. Para ajustar, o dono precisa reabrir o mês."; when the punch's own month is open, the line "Esta marcação faz parte de uma jornada que começou no mês anterior, que está fechado." is added; the dialog stays open and its button is disabled |
| 422 `punch_disregarded` | `Alert` destructive with the API's message ("Esta marcação foi desconsiderada."); the sheet is read again |
| 409 `conflict` (someone changed the punch) | `Alert` destructive with the API's message and "Atualizar", which reads the punch again |
| 403 `forbidden` | `Alert` destructive with the API's message |
| 404 `not_found` | `Alert` destructive; the sheet is read again |
| "Incluir marcação" with no answer (network, timeout, 5xx) | `Alert` destructive, with the focus: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays, and the sheet is read again. Sent again and already saved: the dialog closes with the toast "Este registro já tinha sido salvo. Nada foi duplicado." |
| "Incluir marcação" already saved by an earlier try (in a dialog opened again, or with other data), or disregarded since | `Alert` destructive, with the focus: the message, and the button "Registrar outro", which sends it as a new one |
| "Incluir marcação" answered after the dialog was left | a toast with the result |
| Network failure in the other two dialogs | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |

States of the sheet: loading (3 skeleton blocks), error (`Alert` destructive with "Tentar de novo"), no permission (the sheet is not opened without `time_punch:read`).

## Responsive

The sheet is a bottom sheet on a phone; its buttons are 44 px and full width when alone on a line. The dialogs are full width at the bottom, with rounded top corners and a stacked footer (confirm on top). The time field opens the numeric keypad.

## Accessibility

- The sheet is a `dialog` named "Marcações de José da Silva em 16/10/2026" with the hidden description "Marcações do dia e o histórico dos ajustes."; each block is a `section` named by "{Entrada|Saída} às {hora}"; the buttons are named "Alterar a marcação das 07:58" and "Desconsiderar a marcação das 07:58".
- Struck-through times also carry the word "Desconsiderada". The marks are words with icons.
- The counter of the reason updates politely, at most once per second. Errors tie to their field; focus goes to the first invalid control.
- Focus returns to the punch's block after a dialog closes, and to the "Incluir marcação" button after an inclusion.

## Acceptance criteria covered

| AC | Where |
|---|---|
| time-clock AC-8 (an added punch counts, shows "Ajustado" with who, when, and why; the employee sees it) | "Incluir marcação"; the sheet's lines; `my-time.md` |
| AC-4a (a pair of 18h00 is marked "Jornada com mais de 12 horas"; adding the forgotten Saída at 17:30 with a reason makes the day 8h02 and 07:00 an Entrada of 17/10) | the `Alert` of the long pair and "Incluir marcação" |
| AC-9 (a changed punch shows the new time "Ajustado" and keeps the original in the history; a disregarded one stays visible as "Desconsiderado" and leaves the hours; no reason, or under 3 characters, is `invalid` on `reason`; a time in the future or outside the employee's dates is `invalid` on `punched_at`) | "Alterar marcação", "Desconsiderar marcação", and the errors table |
| AC-10 (without `time_punch:update`, no adjustment) | the buttons are not drawn |
| AC-12 (a closed month refuses: `month_closed`) | the disabled buttons with the reason, and the API's message |

## Open points

- The adjustment's author needs a name in the API (`adjusted_by_name`); a removed user would read "Gestor removido".
- The role of each punch (Entrada or Saída) comes from the month's sheet. If the list of punches carried `role`, the sheet would need one call less.
- Slice 2 adds to each punch the face check ("Conferido", "Conferência pendente", the review buttons); not designed.
