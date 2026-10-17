# Registrar ou editar leitura

**Routes:** `/secagem/turnos/{id}/leituras/nova` (add a reading; optional `?hora=HH:mm`, the slot an empty row of the sheet asks for) and `/secagem/turnos/{id}/leituras/{leitura_id}` (edit; also the read-only view) · **Layout:** App · **Users:** the dryer's operator on the **phone**, outdoors, every 30 minutes; the office clerk typing a paper sheet later, many readings in a row; the owner · **Permission to open:** owner or `drying_shift:create` (new; a person: an integration key cannot add a reading), `drying_shift:read` (view), `drying_shift:update` (edit and remove); the silo picker needs `dryer:read` · **Company kind:** grain merchant only

Rules: `backend/crates/drying/docs/drying-log.md` (Shifts, Reading, Usecases: reading add / update / remove, Routes, Errors), `backend/crates/drying/CLAUDE.md` (Money, weights, and figures: moisture and temperatures). Feature: `docs/product/features/drying-cost.md` (slice 2: D10, D11; AC-13 to AC-16, AC-18, AC-19). Contract: `POST /drying-shifts/{id}/readings`, `PATCH /drying-shifts/{id}/readings/{reading_id}` (`drying_reading_add`, `drying_reading_update`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.3 (the dense numeric form), 6.12 (`ReadingTimeSelect`), 7.2, 7.4, 7.14 (`DecimalInput`), 8, 9; 6.22 (phone-first). **The exceptions this form makes to the system's rules were approved by the user** (see "Approved exceptions").

## Purpose

One line of the paper sheet: at a time, the umidade de entrada and de saída, three temperatures, and the silo the dried grain goes to. The operator types it with one thumb, on a phone, in the sun, every 30 minutes. It has to be **fast, hard to get wrong, and the same every time**.

What the screen does for him:

- the **time is a choice among the shift's half-hour slots**, as on the paper sheet, and the **next empty slot** is already chosen; the **silo** is the one of the last reading, so the usual reading is five numbers;
- the temperature fields carry **the dryer's names** for them, as on the sheet;
- the **last reading** is written under the fields for comparison, so a slipped decimal is seen before saving;
- every number is validated as he leaves the field, with a message that says what to type.

A reading has at least one value besides its time (the screen does not require all of them: a broken thermometer is left blank). A reading typed wrong is changed or removed afterwards by a member with `drying_shift:update`, and the change is audited.

## Approved exceptions

The reading has 7 questions (time, the two moistures, three temperatures, the silo). By 6.20 that is a step form, by 6.3 every field is full width on a phone, and by 6.3 Enter submits. The user approved three exceptions, because this is the most repeated form of the system (24 times a shift per dryer), done standing next to a machine:

1. **It is one page, not steps.** Two steps would double the taps of every reading, for fields that are all numbers of the same instrument panel and that the paper sheet puts in one row.
2. **On a phone the short numeric fields sit side by side:** the two moistures in a row, the three temperatures in a row, each at least 100 px wide and 44 px high. The whole form is four rows and fits above the keyboard on a 640 px-high screen.
3. **Enter moves to the next field** and submits only from the last control, because an operator who presses the keyboard's "next" key must not save a half reading.

A fourth, small one: "Hora" is a `Select` with 25 options (the slots of a shift), **26 if the option "Outro horário" is approved** (it is pending, see below), where 5.1 says up to 7 options. The list is fixed, ordered, and searched by typing the hour, so it stays a `Select` (a bottom sheet on phones, 6.12).

The system files record these exceptions in 6.3 (the dense numeric form, Q151), in the table of conversions of 6.20, and in 5.1 (the `Select` of more than 7 options, with 6.12).

## Layout

New reading, phone (360 px):

```
+--------------------------------+
| Turnos / Dia de 15/03 / Nova leitura |
|                                |
| Nova leitura                   |
| Secador 1 · Dia de 15/03/2026  |
| 07:00 às 19:00                 |
|                                |
| Hora                           |
| [ 08:00                     v ]|
| Próxima hora sem leitura.      |
| Valores da leitura             |
| Preencha o que você mediu.     |
| Umidade de entrada  Umidade de saída |
| [ 18,5 ] %          [ 13,5 ] % |
| Temperatura 1  Temperatura 2  Temperatura 3 |
| [ 85,0 ] °C    [ 42,0 ] °C    [ 38,0 ] °C   |
| Silo                           |
| [ Silo 3                    v ]|
| Leitura anterior, às 07:30:    |
| entrada 18,3%, saída 13,4%,    |
| 85,0 · 42,0 · 38,0 °C.         |
|                                |
| [ Salvar e adicionar outra   ] |
|--------------------------------|
| [ Cancelar ] [ Salvar leitura ]|
+--------------------------------+
```

The list that "Hora" opens (a bottom `Sheet` on phones titled "Hora da leitura", a `Select` list on desktop), for the day shift read at 08:12 with 07:00 and 07:30 already recorded:

```
| 07:00   Já tem leitura          (disabled) |
| 07:30   Já tem leitura          (disabled) |
| 08:00                           (chosen)   |
| 08:30   Ainda não chegou        (disabled) |
| ...                                        |
| 19:00   Ainda não chegou        (disabled) |
| Outro horário…   (pending the user's answer) |
```

Desktop (`max-w-3xl`): the same order, with "Hora" and the two moistures on the first row (three columns), the three temperatures on the second, and "Silo" on the third, a column wide; `FormActions` at the end of the form with "Cancelar", "Salvar e adicionar outra", and "Salvar leitura" (6.3).

The header names the sheet being filled (the dryer, the period and the date, and the window) as text under the `h1`, so the operator knows which shift he is typing into. The "Leitura anterior" line is plain text, in `text-muted-foreground`, and exists only when the shift already has a reading before the chosen time.

Edit: the title is "Editar leitura das 07:30"; the fields are filled; "Salvar e adicionar outra" is absent; "Remover leitura" is an `outline` destructive button in the `PageHeader` actions (owner or `drying_shift:update`), with the confirmation of `shift.md`.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `FieldSet`, `ReadingTimeSelect` (a `Select` of the slots plus "Outro horário", local to `features/drying`), `Input` (the time of "Outro horário", with the mask `00:00`), `DecimalInput` (a decimal with a unit in an `InputGroup`: local to `features/drying`, see Fields), `SiloSelect` (a `Select` over the silos, local; the last option "Cadastrar silo" opens the silo's dialog on this page, `silos.md`), `FormActions`, `Button`, `Alert`, `ConfirmDialog` (`simple`), `LabeledValue`, `Skeleton`, `Spinner`.

## The slots of a shift

The paper sheet has fixed rows every 30 minutes, so the form offers those rows. A shift has **25 slots**, both ends included, in Brasília time:

| Shift | Slots | Dates |
|---|---|---|
| Dia | 07:00, 07:30, 08:00 … 18:30, 19:00 | all on the shift's date |
| Noite | 19:00, 19:30 … 23:30, then 00:00, 00:30 … 06:30, 07:00 | from 19:00 to 23:30 on the shift's date, from 00:00 to 07:00 on the next date (the option shows it: "00:30 · 16/03") |

Each option is the time, in `tabular-nums`. Its second line, in `text-muted-foreground`, and its state:

| State | When | Behavior |
|---|---|---|
| Free | no reading of the shift is at exactly that instant, and it is not in the future | can be chosen |
| "Já tem leitura" | a reading of the shift is at that time (the one being edited does not count against itself) | disabled; the text says why, so it is not only gray |
| "Ainda não chegou" | the slot is after now (a reading cannot be in the future); a past sheet has none | disabled |

A slot is therefore available **from its own time on**: at 08:02 the 08:00 slot can be chosen; at 07:58 it cannot, and the operator waits two minutes or uses "Outro horário" for 07:58.

**Outro horário (PENDING the user's answer: until it is answered, `frontend-dev` builds the list of the 25 slots and does not build this option, its time field, or the off-grid display; the rest of the form does not depend on it).** It is the last option of the list and is always available. Choosing it shows, under the select, a time field "Horário da leitura" (`Input`, mask `00:00`, `inputMode="numeric"`), and the reading is saved at the exact time typed, which must be inside the shift's window and not in the future. This is the **off-grid reading**, allowed because the module accepts any time within the shift and an operator who measured at 07:48 must not be made to record it at 08:00. What happens to it:

- it keeps its exact time, shows in the sheet in time order between the rows ("07:48"), and counts in the averages like any other reading;
- it does not take a slot: the slots around it stay free, and "next empty slot" ignores it;
- two readings at the same instant are refused by the module (`reading_exists`), so an off-grid time equal to a slot's time is the same as choosing that slot;
- editing a reading whose time is off the grid opens the form with "Outro horário" chosen and its time in the field.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Hora | `ReadingTimeSelect`: the 25 slots of the table above, then "Outro horário" (pending); placeholder "Escolha a hora"; helper "Turno Dia: das 07:00 às 19:00." (or "Turno Noite: das 19:00 às 07:00.") and, when the next empty slot is chosen, "Próxima hora sem leitura." | yes | the slot of `?hora=` when it is free and has arrived (the "Adicionar" button of an empty row of the sheet); else the next empty slot (below); the reading's own time (edit) | "Escolha a hora." · with "Outro horário": "Informe a hora." · "Hora inválida. Use hh:mm." · "O horário está fora do turno: 07:00 às 19:00." · "O horário não pode ser no futuro." · from the API: `reading_exists` | `read_at` (an instant with its Brasília offset, built from the shift's date or the next date, and the chosen time) |
| Umidade de entrada | `DecimalInput` with the suffix "%"; decimal comma, up to 1 decimal, from 0 to 100; `inputMode="decimal"`; `enterkeyhint="next"` | no | empty | "Informe a umidade entre 0 e 100, com até uma casa decimal." | `moisture_in` (a decimal string with a dot, "18.5") |
| Umidade de saída | the same | no | empty | the same | `moisture_out` |
| {Name of temperature 1} | `DecimalInput` with the suffix "°C"; up to 1 decimal, from −50 to 300 (the API's technical guard); the label is the dryer's name, "Temperatura 1" by default; a leading minus sign is accepted when typed (the phone's number pad has none; the dryer's temperatures are not expected below zero) | no | empty | "Informe a temperatura em °C, com até uma casa decimal." | `temperatures[0]` |
| {Name of temperature 2} | the same | no | empty | the same | `temperatures[1]` |
| {Name of temperature 3} | the same | no | empty | the same | `temperatures[2]` |
| Silo | `SiloSelect` (`GET /silos?per_page=100`); placeholder "Escolha o silo"; the last option "Cadastrar silo" (owner or `dryer:create`) | no | the silo of the last reading of the shift; the only silo when there is one | from the API: "Este silo foi removido." | `silo_id` |

The values (`temperatures`) go as an array of three, with `null` for one left blank, in the order of the dryer's names. Clearing a value in edit sends `null` for it.

**The group rule.** The five values are in a `fieldset` named "Valores da leitura" with the line "Preencha o que você mediu. Pelo menos um valor." Saving with none of them shows, under the group and tied to it, "Informe ao menos um valor da leitura." (the API's message), marks the first value field, and puts focus on it. The silo alone does not count.

**`DecimalInput`** (7.14). A local component for a decimal number with a unit: `InputGroup` with the unit as a right suffix (not in the label, so the label fits three across), right-aligned `tabular-nums` text, decimal comma (a pasted dot is read as decimal; thousands separators stripped), at most the given decimals (a second decimal is refused with the field's message, never silently cut), a given range, and the value held as the decimal string the API takes (`"18.5"`), built with string and integer math, never from a float. Its accessible name is the label and the unit ("Umidade de entrada, %"). It is the same family as `PercentInput` and `QuantityInput` (7.2, 7.3).

**The suggestion: the next empty slot** (put in "Hora" when the form opens, and again after "Salvar e adicionar outra"). A slot is empty when it is free (see the states above). In order:

| Rule | Suggestion |
|---|---|
| there is an empty slot after the last reading's slot | the first empty slot after it (readings at 07:00 and 07:30: **08:00**) |
| none after it, but the shift has an empty slot before it | the first empty slot of the shift (a gap left earlier) |
| the shift has no reading | the first slot of the shift (07:00 or 19:00) |
| the only slots left are in the future | **none**: "Hora" stays empty with the helper "As leituras até agora já foram registradas. A próxima é às 08:30." |

A `?hora=HH:mm` in the address (the button "Adicionar" of an empty row in `shift.md`) wins over this table when that slot is free and has arrived; a slot that is taken, not yet arrived, or not one of the shift's slots is ignored and the table applies, with no message. For a shift in progress the slot is never in the future, so a reading is never suggested before its time; for a past sheet typed later, the readings are suggested one after the other from 07:00. The suggestion is only a start: the person opens the list and picks another slot, or "Outro horário". The reading before the chosen time is the one the "Leitura anterior" line shows.

**The line "Leitura anterior"** (plain text, not a field, tied to the group by `aria-describedby`): "Leitura anterior, às 07:30: entrada 18,3%, saída 13,4%, Temperatura 1 85,0 · Temperatura 2 42,5 · Temperatura 3 38,0 °C." A value that reading did not have is left out. It comes from the shift's readings (`GET /drying-shifts/{id}`), is the reading before the time chosen in "Hora", and changes when the time does.

**Enter.** In every value field Enter moves focus to the next control (the two moistures, the three temperatures, the silo) and does not submit; in "Silo" (the last control) and on the buttons it submits. On the time select Enter opens the list, as on any select. The keyboard's key reads "next" (`enterkeyhint="next"`) in every field but the silo, whose key reads "done".

## Actions

| Action | What it does | Call |
|---|---|---|
| Salvar leitura (submit) | on 201: toast "Leitura salva.", back to `/secagem/turnos/{id}`, where the new row is in view (`shift.md`) | `POST /drying-shifts/{id}/readings` `{ read_at, moisture_in?, moisture_out?, temperatures?, silo_id? }` (`drying_reading_add`) → 201 with the shift |
| Salvar e adicionar outra | saves, shows the toast, **keeps the silo**, clears the values, puts the next empty slot in "Hora" (after the one just saved: 07:30 gives 08:00), and puts focus on "Umidade de entrada"; the polite status says "Leitura das 07:30 salva. Próxima hora sem leitura: 08:00." (or "…As leituras até agora já foram registradas." when there is none) | `POST /drying-shifts/{id}/readings` |
| Salvar (edit) | sends only the fields that changed; toast "Alterações salvas."; back to the shift | `PATCH /drying-shifts/{id}/readings/{reading_id}` (`drying_reading_update`); a value cleared goes as `null` |
| Remover leitura (edit) | the confirmation of `shift.md`; toast "Leitura removida." and back to the shift | `DELETE /drying-shifts/{id}/readings/{reading_id}` (`drying_reading_remove`) |
| Cancelar | back to the shift; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |

**Errors and where they go:**

| Answer | Where it shows |
|---|---|
| 422 `invalid` with `field` `read_at` | under "Hora" (under "Horário da leitura" with "Outro horário"): "O horário está fora do turno: 07:00 às 19:00." · "O horário não pode ser no futuro." |
| 422 `invalid` with `field` `moisture_in`, `moisture_out`, `temperatures.<i>` | under that field |
| 422 `invalid` with `field` `silo_id` | under "Silo": "Este silo foi removido." |
| 422 `invalid`, "Informe ao menos um valor da leitura." | under the group "Valores da leitura" |
| 409 `reading_exists` (`field` none; the slot was taken meanwhile, or an off-grid time equal to a reading's) | under "Hora": "Já há uma leitura neste horário." with focus on it; the list of slots is read again, so the taken slot is shown disabled |
| 404 `not_found` with no `field` (the silo or the shift was removed meanwhile) | `Alert` destructive at the top with the API's message and "Atualizar listas"; in edit of a reading that no longer exists, the not-found state |
| 409 `conflict` (the shift or the reading changed at the same time) | `Alert` destructive at the top with the API's message and "Atualizar", which reads the shift again |
| 403 `forbidden` | `Alert` destructive at the top with the API's message |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; **everything typed stays**, so the operator taps again when the signal returns |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the title at once; the fields as skeletons until the shift (its dryer's names, its readings and so its free slots, its silos) is read |
| Submitting | "Salvando…" with `Spinner` on the button; the form disabled; it never sends twice |
| Every slot taken | "Hora" opens on the list with all slots disabled; the helper says "Todos os horários deste turno já têm leitura. Use Outro horário ou edite uma leitura." |
| Silo picker without permission | "Você não tem permissão para ver os silos."; the silo is optional, so the form still saves |
| No silo registered | the silo field says "Nenhum silo cadastrado." with "Cadastrar silo" (owner or `dryer:create`) |
| Not found (the shift, or the reading in edit) | the not-found state (6.7), "Voltar para turnos" |
| Read-only (edit without `drying_shift:update`) | `LabeledValue`s, `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and only "Voltar" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Success | the toasts above |

## Responsive

360 px as in the layout: four rows (time; the two moistures; the three temperatures; the silo), each field 44 px high and at least 100 px wide; the labels wrap onto two lines when the dryer's name is long, they are never cut; the time list opens as a bottom `Sheet` (6.12) scrolled to the chosen slot, each option 44 px high; `FormActions` is a sticky bar with "Cancelar" and "Salvar leitura"; "Salvar e adicionar outra" is an `outline` button, full width and 44 px, as the last element of the content above the bar. A phone that is narrower than 340 px puts the three temperatures in a column. The numeric fields open the decimal keypad (`inputMode="decimal"`; the time of "Outro horário" uses `numeric`).

## Accessibility

- Every field has a visible label; the unit is part of the accessible name through the hidden label ("Umidade de entrada, em porcentagem"; "Temperatura 1, em graus Celsius"); the group is a `fieldset` with a legend, and its line and error are tied by `aria-describedby`.
- The time select is a real `combobox`/`listbox` with arrow keys and type-ahead ("08" jumps to 08:00); a disabled option keeps its reason in its text ("Já tem leitura", "Ainda não chegou"), read with the option; an after-midnight slot reads "00:30, 16/03".
- The error of a field is announced with it and never color alone; focus goes to the first invalid control on a failed save.
- After "Salvar e adicionar outra" focus lands on "Umidade de entrada" and the polite status above is read. The slot put in "Hora" is a value in the field and is not announced a second time.
- Targets are 44 px on phones and at least 24 px elsewhere, with 8 px between neighbors (the three-across row is 100 px wide each with 8 px gaps). The form works at 200% zoom and 320 px without scrolling sideways (the three-across row becomes a column below 340 px).
- Outdoors: the labels are `text-sm` 500 and the values `text-base`; the borders of the fields are the system's firm 3:1 borders (the direction of the product, section 1).

## Acceptance criteria covered

`docs/product/features/drying-cost.md`: **AC-13** (the slot 07:30 with umidade de entrada 18,5%, de saída 13,5%, temperaturas 85,0, 42,0, and 38,0 °C, and Silo 3: the reading is kept and the form suggests 08:00, the next empty slot), **AC-14** (the night shift's slots after midnight are on the next date; a reading outside the shift or in the future can only be typed through "Outro horário", which is pending: "O horário está fora do turno: 19:00 às 07:00."; "O horário não pode ser no futuro."; the API keeps both refusals), **AC-15** (two readings at the same time: `reading_exists`, and a taken slot is disabled), **AC-16** (a moisture outside 0 to 100 or with two decimals, a temperature out of range, a reading with no value: the messages above; the silo comes from the company's silos), **AC-18** (a member with `drying_shift:update` changes or removes a reading; an integration key cannot add one), **AC-19** (the form works on a 360 px phone), **AC-20** (`drying_shift:create`, `:update`).

## Open points

- **Pending the user's answer: "Outro horário", the off-grid reading** (Q135, 14.2). Proposed because the module takes any time within the shift and an operator who measured at 07:48 should not be made to record it at 08:00. If the answer is no, the option, its time field, the `read_at` messages "fora do turno" and "no futuro" (a slot can never be outside the shift or in the future), and the extra rows of `shift.md` are not built; the list is the 25 slots and nothing else changes. If the answer is yes, everything under "Outro horário" above is built as written.
- The sheet (`shift.md`) draws the 25 rows, the empty ones "Sem leitura" with a button "Adicionar" that opens this form with `?hora=` (decided by the user).
- A temperature below zero is accepted by the API; the phone's decimal keypad cannot type it. The field accepts a pasted or hardware-typed minus. If a negative temperature is ever real in a dryer, the field needs `inputMode="text"`, which opens a full keyboard; not done.
- Moisture and temperatures are sent as decimal strings; if the generated types make them numbers, the form keeps its string and converts at the boundary (frontend's call).
