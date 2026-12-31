# Abrir turno

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/`, the home of each person. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/secagem/turnos/novo` (optional `?secador={id}`) · **Layout:** App · **Users:** the dryer's operator on the **phone** at the start of the shift; the office clerk typing a paper sheet later · **Permission to open:** owner or `drying_shift:create` (a person: an integration key cannot open a shift, the operator is a member); the dryer and silo pickers need `dryer:read`, the grain `product:read`; choosing another operator needs no permission (`GET /member-names`, any member) · **Company kind:** grain merchant only

Rules: `backend/crates/drying/docs/drying-log.md` (Shifts, Shift, Usecases: shift open, Routes, Errors). Feature: `docs/product/features/drying-cost.md` (D10, D11; AC-12, AC-14, AC-15, AC-19). Contract: `POST /drying-shifts` (`drying_shift_register`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.3, 6.12, 7.5, 8, 9.

## Purpose

Open the sheet of a shift: which dryer, which day, Dia or Noite, and who runs it. The form is made to take **one tap and one choice** at the start of a shift: everything but the dryer is already filled, by the clock and by who the person is.

The next thing the operator does is add the first reading, so after opening the person lands on the shift's page, where "Adicionar leitura" is the one button (`shift.md`).

A shift is dated the day it starts: the night shift of 15/03 runs from 19:00 of 15/03 to 07:00 of 16/03. One shift per dryer, date, and period.

## Layout

New shift, phone (360 px) and desktop alike (`max-w-2xl`):

```
+--------------------------------+
| Turnos / Abrir turno           |
|                                |
| Abrir turno                    |
|                                |
| Secador                        |
| [ Secador 1               v ]  |
| Turno                          |
| (•) Dia                        |
|     07:00 às 19:00             |
| ( ) Noite                      |
|     19:00 às 07:00 do dia      |
|     seguinte                   |
| Sugerido pelo horário de agora |
| (09:12).                       |
| Data do turno                  |
| [ 15/03/2026 ] [cal]           |
| O turno é da data em que ele   |
| começa.                        |
|                                |
| > Mais detalhes (opcional)     |
|   Operador: Cassio (você)      |
|                                |
|------------------------------- |
| [ Cancelar ]   [ Abrir turno ] |
+--------------------------------+
```

The form has 4 questions (dryer, shift, date, and the closed details), so it is one page (6.20): the details are a `Collapsible` that counts as one. With a single dryer the select is already chosen, and "Abrir turno" is one tap. The line under the closed details names the operator so nothing is hidden: "Operador: Cassio (você)".

"Mais detalhes (opcional)" open:

```
| v Mais detalhes (opcional)                                       |
|   Operador                                                       |
|   [ Cassio                                                 v ]   |
|   Ajudante (opcional)                                            |
|   [ José_______________________ ]                                |
|   Grão (opcional)                                                |
|   [ Soja                                                   v ]   |
|   Observações (opcional)                                         |
|   [____________________________________________]                |
```

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `DryerSelect` (a `Select` over the dryers; local to `features/drying`), `RadioGroup` (the shift, two bordered options with the icons `Sun` and `Moon`), `DateInput`, `Collapsible`, `OperatorSelect` (a `Select` over the members; local), `Input`, `ProductCombobox` limited to the Grãos, `Textarea`, `FormActions`, `Dialog` (the dryer's, `dryers.md`), `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Secador | `DryerSelect` (`GET /dryers?per_page=100`): the dryers by name; the last option "Cadastrar secador" (owner or `dryer:create`) opens the dryer's dialog on this page and selects the new one | yes | the URL's `secador`; the only dryer when there is one; else empty | "Escolha o secador." · from the API: "Este secador foi removido." | `dryer_id` |
| Turno | `RadioGroup` of two bordered options: "Dia" with the line "07:00 às 19:00" (`Sun`) and "Noite" with "19:00 às 07:00 do dia seguinte" (`Moon`); under the group the line "Sugerido pelo horário de agora ({HH:mm})." while the person has not chosen | yes | by the clock (below) | "Escolha o turno." | `period` (`day`, `night`) |
| Data do turno | `DateInput`; helper "O turno é da data em que ele começa." | yes | by the clock (below) | "Informe a data do turno." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." | `date` (`yyyy-MM-dd`) |
| Mais detalhes (opcional) | `Collapsible`, closed. It opens by itself when one of its fields has an error | no | closed | — | — |
| Operador | `OperatorSelect` (a `Select` over `GET /member-names?per_page=100`, which any member can read; the value is the member's `user_id`) | yes | the user who opens the shift | "Escolha o operador." · from the API: `invalid` on `operator_user_id` | `operator_user_id` |
| Ajudante (opcional) | `Input`, text, max 200 characters, `autocomplete="off"`; helper "O nome de quem ajuda no turno." (a typed name until employees are registered) | no | empty | "Use no máximo 200 caracteres." | `helper_name` |
| Grão (opcional) | `ProductCombobox` over the Grãos only (`category=grain`); helper "O grão que está secando." | no | empty | from the API: "Escolha um grão." | `product_id` |
| Observações (opcional) | `Textarea`, 2 rows, no limit shown (10.000 at most) (line breaks become one space before sending, as in `movement-form.md`) | no | empty | "Use no máximo 10.000 caracteres." | `notes` |

**The default shift, by the clock (Brasília time).** The form suggests the shift that is in progress now, and says how it chose:

| Now | Turno | Data |
|---|---|---|
| from 07:00 to 18:59 | Dia | today |
| from 19:00 to 23:59 | Noite | today |
| from 00:00 to 06:59 | Noite | **yesterday** (the night shift that started the evening before is still running) |

The date is a field the person may change, because a clerk opening the shifts of a paper sheet types another date and another turno. A date in the future is refused.

The operator can always be chosen: the list of names (`GET /member-names`) is readable by any member, so no member is limited to himself. Without `dryer:read` the dryer cannot be listed: the field says "Você não tem permissão para ver os secadores." and the button stays disabled with an `Alert` (info).

## Actions

| Action | What it does | Call |
|---|---|---|
| Abrir turno (submit; Enter, not in the notes) | on 201: toast "Turno aberto.", goes to `/secagem/turnos/{id}` | `POST /drying-shifts` `{ dryer_id, date, period, operator_user_id?, helper_name?, product_id?, notes? }` (`drying_shift_register`) → 201 with the shift |
| Cancelar | back to `/secagem/turnos`; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |

The request carries `operator_user_id` only when the person changed it (the API defaults it to the user who opens the shift) and `readings` never: the readings are added one at a time from the shift's page (the API accepts the first ones with the shift; this form does not use it, so a paper sheet is typed with the reading form's "Salvar e adicionar outra").

## States and texts

| State | What the user sees |
|---|---|
| Loading the lists | a `Skeleton` in the dryer's field; the form is usable once the dryers are known |
| Submitting | "Abrindo…" with `Spinner` on the button; the form disabled |
| 409 `shift_exists` | `FieldError` under "Turno": the API's message, "Este turno já foi aberto.", and the link "Ver os turnos desta data" (to `/secagem/turnos?secador={id}&periodo=personalizado&de={data}&ate={data}`), with the focus on the group |
| 422 `invalid` | the API's message under the field in `field` (`date`, `period`, `dryer_id`, `operator_user_id`, `product_id`, `helper_name`, `notes`); a field not in the form goes to an `Alert` at the top |
| 404 `not_found` with no `field` (the dryer, the grain, or the operator was removed meanwhile) | `Alert` destructive at the top with the API's message and "Atualizar listas" (section 9) |
| 403 `forbidden` | `Alert` destructive at the top with the API's message |
| 409 `conflict` | toast with the API's message; the form keeps what was typed |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| No dryer registered | the dryer field says "Nenhum secador cadastrado." with the button "Cadastrar secador" (owner or `dryer:create`); a member without it sees "Peça a um dono da companhia para cadastrar o secador." and the button stays disabled |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Success | the toast above and the shift's page |

## Responsive

360 px as above: one column, every control at 44 px, the two shift options as full-width rows, `FormActions` a sticky bar with "Cancelar" and "Abrir turno" side by side. The dryer select opens its list under the field (a few options, no search, Q101).

## Accessibility

- Every field has a visible label; the shift is a `fieldset` with the legend "Turno" and real radios whose line ("07:00 às 19:00") is tied by `aria-describedby`; the date's helper and the suggestion line are tied to their controls.
- The suggestion line is text, read with the group; when the clock moves the suggestion (the form stays open for hours), nothing changes by itself: the line is computed when the form opens.
- After a refused `shift_exists`, focus goes to the "Turno" group and the link "Ver os turnos desta data" is the next tab stop.
- The closed details show the operator as text, so the information is not hidden behind the control.

## Acceptance criteria covered

`docs/product/features/drying-cost.md`: **AC-12** (Secador 1, the day shift of 15/03/2026: 07:00 to 19:00, operator Cassio by default the member who opens it, the helper's name if typed), **AC-14** (the night shift of 15/03 runs from 19:00 of 15/03 to 07:00 of 16/03; the default date between 00:00 and 06:59 is the day before), **AC-15** (a second opening of the same dryer, date, and turno: "Este turno já foi aberto."), **AC-18** (an integration key cannot open a shift: the screen is for people), **AC-19** (360 px), **AC-20** (`drying_shift:create`).

## Open points

- The clock rule for the default shift (a night shift dated the day it starts) follows from the module's rule that a shift is dated the day it starts; the table above is the screen's reading of it, not a new rule.
- A shift for a paper sheet from another day opens in the same form, with the date and the turno changed, and its readings are typed with the reading form (`reading-form.md`, "Salvar e adicionar outra").
