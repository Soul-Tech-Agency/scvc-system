# Cadastrar ou editar rotina

**Route:** `/tarefas/rotinas/nova` (new, in steps) and `/tarefas/rotinas/{id}` (edit, one page) · **Layout:** App · **Desktop-first** · **Users:** the owner or manager, the office clerk · **Permission to open:** new, owner or `routine:create`; edit, owner or `routine:update`; a member with only `routine:read` sees the routine in read-only mode on the same page

Rules: `backend/crates/tasks/docs/routines.md` (Routine, Recurrence, How runs are made, Usecases, Errors), tasks-and-routines **AC-25**, **AC-26**, **AC-28**. Patterns: `design-system.md` 6.3, 6.20, 7.5, 8, 9.

## Purpose

Say which standard work repeats, where, who does it, how often, and what to check off. From the day it starts, each day the routine is due the system makes a run for the people responsible (Hoje); a routine registered today and due today shows today.

## Steps (new)

The largest regular branch has 10 questions (the list of items counts 4), so it is a step form (6.20) of 3 steps, no review (what step 2 works out, the next due days, is shown inside step 2).

| # | Step | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | A rotina | Rotina · Área · Setor (opcional) | always | `title`, `area_id`, `sector_id` |
| 2 | Quem e quando | Responsáveis · Repete (with its companion) · Começa em | always | `responsibles`, `recurrence`, `start_date` |
| 3 | Lista de itens (opcional) | the list of items, 0 to 30 (a big block: 4) | always | `items` |

- **`formId`** `rotina`, `draftVersion` 1; **sensitive:** none. No link presets.
- **Opens** on step 1. **"Cadastrar e adicionar outra"** (`another`): keeps Área and Responsáveis (a manager who registers the routines of one area for one person), clears the rest, reopens on step 1; announcement "Rotina cadastrada. Formulário limpo. Etapa 1 de 3."
- The saving button is on step 3: **"Cadastrar rotina"**, pending "Cadastrando…". Step 3 is optional, so a routine can be saved without items.
- **The consequence line**, at the end of step 3: "A rotina aparece em Hoje de cada responsável nos dias previstos."

## Layout

Step 2, desktop:

```
+------------------------------------------------------------------+
| Rotinas / Nova rotina                                            |
| Nova rotina                                                      |
|  (1) A rotina --- ( 2 ) Quem e quando --- ( 3 ) Lista de itens   |
| Etapa 2 de 3                                      [ X Cancelar ] |
| Quem e quando                                                    |
|                                                                  |
| Responsáveis                                                     |
| [ João Silva                                           v ]       |
| Repete                                                           |
| (•) Todo dia   ( ) A cada alguns dias   ( ) Em dias da semana    |
| Começa em                                                        |
| [ 17/10/2026 ] [cal]                                             |
| Dias previstos: 17/10/2026, 18/10/2026, 19/10/2026               |
|                                                                  |
|                                    [ Voltar ] [ Continuar ]      |
+------------------------------------------------------------------+
```

"Em dias da semana" opens a row of seven days (a checkbox and the short name in one bordered label) under the radio; "A cada alguns dias" opens a number field. Step 3, phone:

```
| Etapa 3 de 3                   |
| Lista de itens (opcional)      |
| Estes dados são opcionais.     |
| Continue se não tiver agora.   |
| 3 de 30 itens                  |
| 1 [ Ração                  ]   |
|   [↑][↓][lixeira]              |
| 2 [ Água                   ]   |
|   [↑][↓][lixeira]              |
| 3 [ Ovos                   ]   |
|   [↑][↓][lixeira]              |
| [ + Adicionar item ]           |
| A rotina aparece em Hoje de    |
| cada responsável nos dias      |
| previstos.                     |
|--------------------------------|
| [  Voltar  ] [Cadastrar rotina]|
```

## Components

`PageHeader` with `PageBreadcrumb`, `StepForm`, `FormField`, `Input`, `AreaAndSectorFields` (the área and its setor, shared with `task-form.md`), `ResponsibleCombobox` (10; `employee-responsibles.md`), `RadioField` (the recurrence), `NumberTextInput`, `WeekdaysField` (local), `DateInput`, `ChecklistItemsField` (local), `EarlierRecordActions`, `Alert`, `Skeleton`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Rotina | `Input`, up to 200 characters | yes | empty | "Informe a rotina." · "Use até 200 caracteres." | `title` |
| Área | `AreaSelect` | yes | empty (a single área is preselected) | "Escolha uma área ativa." | `area_id` |
| Setor (opcional) | `SectorSelect` of the área's sectors; disabled until an área is chosen | no | empty | "Escolha um setor ativo desta área." | `sector_id` |
| Responsáveis | `ResponsibleCombobox`, 1 to 10 members or current employees; helper "Quem tem acesso vê as execuções em Hoje. Quem está sem acesso não vê: quem pode alterar rotinas conclui por ele." | yes | empty | "Escolha pelo menos um responsável." · "Escolha no máximo 10 responsáveis." | `responsibles` (`[{ kind, id }]`) |
| Repete | `RadioGroup`: **Todo dia**, **A cada alguns dias**, **Em dias da semana** | yes | Todo dia | "Escolha como a rotina se repete." | `recurrence.kind` (`daily`, `every_n_days`, `weekly`) |
| A cada quantos dias | `NumberTextInput` with `inputMode="numeric"`, a whole number from 2 to 365, followed by "dias"; shown only for "A cada alguns dias" | when shown | 2 | "Informe a cada quantos dias, de 2 a 365." | `recurrence.every_days`; the error comes as `every_days` |
| Dias da semana | seven days: Dom, Seg, Ter, Qua, Qui, Sex, Sáb (each a visible `Checkbox` in a bordered 44 px label, named by the whole day: "Segunda-feira"; 4 in a row on a phone); shown only for "Em dias da semana" | when shown | none | "Escolha pelo menos um dia da semana." | `recurrence.weekdays` (1 Monday to 7 Sunday); the error comes as `weekdays` |
| Começa em | `DateInput` | yes | today | "Data inválida. Use dd/mm/aaaa." | `start_date` |
| Itens | `ChecklistItemsField`, 0 to 30 rows | no | none | "Informe o item." (an empty row; a new one at the end is left out on saving when another has text) · "Use até 200 caracteres." · "A lista pode ter no máximo 30 itens." | `items` (each with its text; an existing item keeps its `id` when edited) |

- **Dias previstos** (a line under "Começa em", `text-muted-foreground`, a polite status that updates when the recurrence or the date change): the first three days the routine is due, by the module's rule. Todo dia from the start date: "17/10/2026, 18/10/2026, 19/10/2026"; every 3 days from 17/10: "17/10/2026, 20/10/2026, 23/10/2026"; weekly on Monday and Thursday from 17/10 (a Saturday): "19/10/2026, 22/10/2026, 26/10/2026" (AC-26; the feature spec's first example said 20/10 and 23/10 for Monday and Thursday, which are a Tuesday and a Friday in 2026: the days follow the calendar, and the product-owner fixed the example, Q133). It is the screen's arithmetic of the module's rule, shown so the person checks his choice; the API's runs are the truth.
- **The routine's days come from the start date on**: a start date in the past is allowed; the system never makes a run before the start date or before the routine was registered (the line "Dias previstos" starts at the later of the start date and today; when editing, tomorrow in the place of today, since a change applies from tomorrow).
- **`ChecklistItemsField`** (the list): each row is a numbered `Input` (up to 200 characters, `autocomplete="off"`) with three icon buttons `ChevronUp`, `ChevronDown`, `Trash2` (as in the other ordered lists of the system), named "Subir o item 2", "Descer o item 2", "Remover o item 2" (44 px on phones, under the text); after a move the focus stays on the same button of the moved item, or on the other one at the ends, and after a removal it goes to the item that took the place, or to "Adicionar item"; a polite status after a move ("Item 2 movido para a posição 1 de 3."); the button **"Adicionar item"** (`outline`, `Plus`) adds a row at the end and focuses it; a counter "3 de 30 itens"; at 30 the add button is disabled with "A lista pode ter no máximo 30 itens." Pasting several lines into a row makes one item per line (up to the limit; the rest is dropped with a notice "Só cabem 30 itens. Os que passaram foram ignorados."); pasted over the row's whole text, they replace it. **`Enter` in a row goes to the next item, and in the last one adds an item**, because who types a list presses it after each line; in an empty last item it does nothing, and at 30 it stays there and the limit is said again. The new empty row that the last `Enter` leaves behind is left out on saving; an item already saved leaves only by its own button. It never sends the form, against 6.20: the routine is registered by the button, or by `Enter` in the other fields. The phone's key says it (`enterkeyhint="next"`, also on the last step).
- **The responsibles' picker** reads `GET /tasks/people`, which any member can read, so the person who registers routines needs no `member:read`. An unfinished form brought back, or "adicionar outra", reads the names of the chosen people there too: "…" while they load and "nome não encontrado" when the reading fails, never "Funcionário removido", so nobody takes out a person who should stay.

## Actions (new)

| Action | What it does | Call |
|---|---|---|
| Continuar, Voltar, Cancelar | as 6.20 | none |
| Cadastrar rotina | on 201: toast "Rotina cadastrada.", back to `/tarefas/rotinas` (Hoje for who has no `routine:read`) | `POST /routines` (`tasks_routine_register`), with an `Idempotency-Key`, and `title`, `area_id`, `sector_id`, `responsibles`, `recurrence` (`{ kind }`, with `every_days` or `weekdays` only for the kind that uses it), `start_date`, `items` (`[{ text }]`) |

**Errors and where they go:** 422 `invalid` on `title`, `area_id`, `sector_id`, `responsibles`, `recurrence` goes to step 1 or 2 under the field; on `every_days` and `weekdays` under their fields in step 2; on `start_date` under the date; on `items` under the list in step 3 (and `items.{n}.text`, `n` from 0, under that row); 403 an `Alert`; 422 `routine_limit` (200 active routines) an `Alert` with, under it, the link "Ver rotinas" in another tab, so that one can be removed without losing the form; 409 `conflict` (the área or the setor was removed at that moment) a toast; an answer that got lost, or a form sent twice, as every other register (`EarlierRecordActions`: "Ver rotinas", or "Ver Hoje" for who has no `routine:read`, and "Registrar outro"); a network failure the toast of section 9, with everything typed kept.

## Edit (one page)

`/tarefas/rotinas/{id}`, template Form, sections "A rotina", "Quem e quando", "Lista de itens (opcional)" with the same fields, and `FormActions` "Cancelar" and "Salvar". Above the first section an `Alert` (info) says: "As mudanças valem a partir de amanhã. A execução de hoje, se houver, continua como estava." (AC-28: the run of today keeps the old title and items; the runs after it follow the change.) The PATCH sends only what changed (`tasks_routine_update`); toast "Alterações salvas.". "Remover rotina" is in the `PageHeader` menu (`routine:delete`) with the confirmation of `routines.md`. What changed is told from the data the form opened with, so a change somebody else saved meanwhile is not sent back. A routine that was removed is a 404 of the API: `Not found`. 409 `conflict`: the `Alert` with "Atualizar", which opens the saved data. Without `routine:update` the page is the read-only mode of 6.3 ("Você pode ver estes dados, mas não pode alterá-los.").

## States and texts

| State | What the user sees |
|---|---|
| Loading the lists | the fields show a `Skeleton` for their options |
| Submitting | "Cadastrando…" / "Salvando…" with `Spinner`; the form disabled |
| Not found | `Not found` (6.7), "Voltar para Rotinas" |
| No áreas | the `Alert` and "Cadastrar áreas" of `task-form.md` |
| Success | toasts "Rotina cadastrada." · "Alterações salvas." |

## Accessibility

6.20 in full. The recurrence is a real radio group; the companion field and the day chips appear under their option and are announced ("Campos de dias da semana mostrados"). The days are checkboxes in a `fieldset` named "Dias da semana"; "Dias previstos" is a polite status tied to the date field with `aria-describedby`. The item rows are a list; their buttons have the row's number in the name.

## Acceptance criteria covered

**AC-25** (a daily routine with the items "Ração", "Água", "Ovos"), **AC-26** (weekly on chosen weekdays; every 3 days; the messages for 2–365 and for no weekday; see the calendar note above), **AC-28** (the notice that a change applies from tomorrow).

## Open points

- None.
