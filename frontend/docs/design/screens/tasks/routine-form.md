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
| 2 | Quem e quando | Responsáveis · Repete (with its companion) · Começa em | always | `responsible_ids`, `recurrence`, `every_days`, `weekdays`, `start_date` |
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

"Em dias da semana" opens a row of seven day buttons (checkbox chips) under the radio; "A cada alguns dias" opens a number field. Step 3, phone:

```
| Etapa 3 de 3                   |
| Lista de itens (opcional)      |
| Estes dados são opcionais.     |
| Continue se não tiver agora.   |
| 3 de 30 itens                  |
| 1 [ Ração                  ]   |
|   [↑][↓][x]                    |
| 2 [ Água                   ]   |
|   [↑][↓][x]                    |
| 3 [ Ovos                   ]   |
|   [↑][↓][x]                    |
| [ + Adicionar item ]           |
| A rotina aparece em Hoje de    |
| cada responsável nos dias      |
| previstos.                     |
|--------------------------------|
| [  Voltar  ] [Cadastrar rotina]|
```

## Components

`PageHeader` with `Breadcrumb`, `StepForm`, `Field`, `Input`, `AreaSelect`, `SectorSelect`, `MemberCombobox` (multiple, 10), `RadioGroup` (the recurrence), `WeekdaysField` (local: seven checkbox chips), `Input` (number), `DateInput`, `ChecklistItemsField` (local), `Button`, `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Rotina | `Input`, up to 200 characters | yes | empty | "Informe a rotina." · "Use até 200 caracteres." | `title` |
| Área | `AreaSelect` | yes | empty (a single área is preselected) | "Escolha uma área ativa." | `area_id` |
| Setor (opcional) | `SectorSelect` of the área's sectors; disabled until an área is chosen | no | empty | "Escolha um setor ativo desta área." | `sector_id` |
| Responsáveis | `MemberCombobox` `multiple`, 1 to 10 | yes | empty | "Escolha pelo menos um responsável." · "Escolha no máximo 10 responsáveis." | `responsible_ids` |
| Repete | `RadioGroup`: **Todo dia**, **A cada alguns dias**, **Em dias da semana** | yes | Todo dia | "Escolha como a rotina se repete." | `recurrence.kind` (`daily`, `every_n_days`, `weekly`) |
| A cada quantos dias | `Input` with `inputMode="numeric"`, a whole number from 2 to 365, prefix "A cada" and suffix "dias"; shown only for "A cada alguns dias" | when shown | 2 | "Informe a cada quantos dias, de 2 a 365." | `every_days` |
| Dias da semana | seven chips: Dom, Seg, Ter, Qua, Qui, Sex, Sáb (each a `Checkbox` styled as a 44 px button, named by the whole day: "Segunda-feira"); shown only for "Em dias da semana" | when shown | none | "Escolha pelo menos um dia da semana." | `weekdays` (1 Monday to 7 Sunday) |
| Começa em | `DateInput` | yes | today | "Data inválida. Use dd/mm/aaaa." | `start_date` |
| Itens | `ChecklistItemsField`, 0 to 30 rows | no | none | "Informe o item." (an empty row) · "Use até 200 caracteres." · "A lista pode ter no máximo 30 itens." | `items` (each with its text; an existing item keeps its `id` when edited) |

- **Dias previstos** (a line under "Começa em", `text-muted-foreground`, a polite status that updates when the recurrence or the date change): the first three days the routine is due, by the module's rule. Todo dia from the start date: "17/10/2026, 18/10/2026, 19/10/2026"; every 3 days from 17/10: "17/10/2026, 20/10/2026, 23/10/2026"; weekly on Monday and Thursday from 17/10 (a Saturday): "19/10/2026, 22/10/2026, 26/10/2026" (AC-26; the feature spec's first example said 20/10 and 23/10 for Monday and Thursday, which are a Tuesday and a Friday in 2026: the days follow the calendar, and the product-owner fixed the example, Q133). It is the screen's arithmetic of the module's rule, shown so the person checks his choice; the API's runs are the truth.
- **The routine's days come from the start date on**: a start date in the past is allowed; the system never makes a run before the start date or before the routine was registered (the line "Dias previstos" starts at the later of the start date and today).
- **`ChecklistItemsField`** (the list): each row is a numbered `Input` (up to 200 characters, `autocomplete="off"`) with three icon buttons `ArrowUp`, `ArrowDown`, `X`, named "Subir o item 2", "Descer o item 2", "Remover o item 2" (44 px on phones, `Tooltip` on desktop); a polite status after a move ("Item 2 movido para a posição 1 de 3."); the button **"Adicionar item"** (`outline`, `Plus`) adds a row at the end and focuses it; a counter "3 de 30 itens"; at 30 the add button is disabled with "A lista pode ter no máximo 30 itens." Pasting several lines into a row makes one item per line (up to the limit; the rest is dropped with a notice "Só cabem 30 itens. Os que passaram foram ignorados."). `Enter` in a row does what the form's primary button does (continue or save), not "add a row", as 6.20 says.
- **The responsibles' picker** reads `GET /member-names`, which any member can read (Q124, 14.1), so the person who registers routines needs no `member:read`.

## Actions (new)

| Action | What it does | Call |
|---|---|---|
| Continuar, Voltar, Cancelar | as 6.20 | none |
| Cadastrar rotina | on 201: toast "Rotina cadastrada.", back to `/tarefas/rotinas` | `POST /routines` (`tasks_routine_register`) with `title`, `area_id`, `sector_id`, `responsible_ids`, `recurrence`, `every_days`, `weekdays`, `start_date`, `items` (the shape of `recurrence` and `items` is confirmed with `openapi.json`) |

**Errors and where they go:** 422 `invalid` on `title`, `area_id`, `sector_id`, `responsible_ids` goes to step 1 or 2 under the field; on `every_days` and `weekdays` under their fields in step 2; on `start_date` under the date; on `items` under the list in step 3 (and `items.{n}.text` under that row); a 404 `not_found` with no field is an `Alert` (destructive) at the top of step 3 with "Atualizar listas"; 403 an `Alert`; 409 `conflict` a toast; a network failure the toast of section 9, with everything typed kept.

## Edit (one page)

`/tarefas/rotinas/{id}`, template Form, sections "A rotina", "Quem e quando", "Lista de itens (opcional)" with the same fields, and `FormActions` "Cancelar" and "Salvar". Above the first section an `Alert` (info) says: "As mudanças valem a partir de amanhã. A execução de hoje, se houver, continua como estava." (AC-28: the run of today keeps the old title and items; the runs after it follow the change.) The PATCH sends only what changed (`tasks_routine_update`); toast "Alterações salvas.". "Remover rotina" is in the `PageHeader` menu (`routine:delete`) with the confirmation of `routines.md`. A routine that was removed opens with an `Alert` (info) "Esta rotina foi removida." and is read-only. 409 `conflict`: the `Alert` with "Atualizar". Without `routine:update` the page is the read-only mode of 6.3 ("Você pode ver estes dados, mas não pode alterá-los.").

## States and texts

| State | What the user sees |
|---|---|
| Loading the lists | the fields show a `Skeleton` for their options |
| Submitting | "Cadastrando…" / "Salvando…" with `Spinner`; the form disabled |
| Not found | `Not found` (6.7), "Voltar para Rotinas" |
| No áreas | the `Alert` and "Cadastrar áreas" of `task-form.md` |
| Success | toasts "Rotina cadastrada." · "Alterações salvas." |

## Accessibility

6.20 in full. The recurrence is a real radio group; the companion field and the day chips appear under their option and are announced ("Campos de dias da semana mostrados"). The chips are checkboxes in a `fieldset` named "Dias da semana"; "Dias previstos" is tied to the date field with `aria-describedby` and updates politely at most once per second. The item rows are a list; their buttons have the row's number in the name.

## Acceptance criteria covered

**AC-25** (a daily routine with the items "Ração", "Água", "Ovos"), **AC-26** (weekly on chosen weekdays; every 3 days; the messages for 2–365 and for no weekday; see the calendar note above), **AC-28** (the notice that a change applies from tomorrow).

## Open points

- The body's shape for `recurrence` and `items` (an object, or flat fields as the table in the module's docs) is confirmed with `openapi.json`.
