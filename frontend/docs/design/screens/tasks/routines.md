# Rotinas

**Route:** `/tarefas/rotinas` · **Layout:** App · **Desktop-first** · **Users:** the owner or manager (sets the standard work of every day), the office clerk · **Permission to open:** owner or `routine:read`; "Nova rotina" needs `routine:create`, editing `routine:update`, removing `routine:delete`

Rules: `backend/crates/tasks/docs/routines.md` (Routine, Recurrence, How runs are made, Usecases), tasks-and-routines **AC-25**, **AC-26**, **AC-28**. Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 8.

## Purpose

The list of the standard tasks that must be done every day, every few days, or on some weekdays ("Tratar as galinhas", "Limpar a moega"), each with its list of items. A routine is not a numbered task: each day it is due, the system makes a **run** for each responsible's phone (Hoje), so the daily work does not fill the task list or its summary.

A `SectionNav` under the title joins this list to "Execuções" (`routine-runs.md`), the days that were done and not done.

## Layout

```
+------------------------------------------------------------------------------------+
| Rotinas                                                      [ + Nova rotina ]     |
| 6 rotinas                                                                          |
| Rotinas | Execuções                                                                |
|                                                                                    |
| [Área: Todas v] [Setor: Todos v] [Responsável: Todos v]            Limpar filtros  |
| +--------------------------------------------------------------------------------+ |
| | Rotina               Área · Setor         Responsáveis   Quando         Itens [..]| |
| |--------------------------------------------------------------------------------| |
| | Tratar as galinhas   Barracão · Galinheiro João           Todo dia          3 [..]| |
| | Limpar a moega       Silo                 João, Pedro     Semanal: seg, qui 5 [..]| |
| | Conferir extintores  Sede                 Ana             A cada 30 dias    4 [..]| |
| +--------------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------------+
```

Phone: rows with the title as a link, "Barracão · Galinheiro" and "João · Todo dia · 3 itens" below in `text-muted-foreground`, the actions button at the top right.

## Components

`PageHeader` with `SectionNav` (named "Páginas de rotinas"), `FilterBar` (`AreaSelect`, `SectorSelect`, `ResponsibleFilter`), `DataTable` with `mobileRow` and the pager, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Filters

No default filter; the API orders by title, then id. A change goes to page 1.

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Área | "Área: Todas" | the company's areas | `area` | `area_id` |
| Setor | "Setor: Todos" | the sectors (of the chosen área when there is one) | `setor` | `sector_id` |
| Responsável | "Responsável: Todos" | Todos; Eu; the people of `GET /tasks/people`, "sem acesso" marked. "Quem saiu da companhia", of the tasks' filter, is not here: `GET /routines` has no such parameter | `responsavel`: a `user_id`, or `f.{partner_id}` for an employee (`employee-responsibles.md`) | `responsible_id`; for an employee also `responsible_kind=employee` |

The three filters are remembered as on the other lists (`lib/remembered-screens.ts`).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Rotina | the title as the link to `/tarefas/rotinas/{id}` | left | `title` |
| Área · Setor | "Barracão · Galinheiro"; just the área without a sector | left | `area`, `sector` |
| Responsáveis | the first two names and "+{n}" (the full list in `title`); "(não é mais membro)" after a former member | left | `responsibles` |
| Quando | the recurrence in words: "Todo dia", "A cada 3 dias", "Semanal: seg, qui" (the same words as the export) | left | `recurrence` |
| Itens | the number of items | right, `tabular-nums` | `items` |
| (Ações) | `MoreHorizontal` menu named "Ações da rotina {título}" | right | — |

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Editar (or "Ver" without `routine:update`) | always | goes to `/tarefas/rotinas/{id}` |
| Ver execuções | always | `/tarefas/execucoes?rotina={id}` |
| Ver histórico | owner or `change_record:read` | `/auditoria/alteracoes?entidade=routine&registro={id}` |
| Remover | owner or `routine:delete`; after a `Separator`, `text-destructive` | the confirmation below |

**Remover (`simple`):** title "Remover a rotina {título}?"; text "Ela deixa de gerar execuções a partir de agora. As execuções que já existem continuam no histórico e no relatório. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover" (pending "Removendo…"). Success: toast "Rotina removida." and the list reloads. Call `DELETE /routines/{id}` (`tasks_routine_remove`). 404 (somebody removed it first) closes the dialog and reloads, without a toast; the other errors show in the dialog.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open, filter, page | changes the URL, then the query | `GET /routines?page=&per_page=&area_id=&sector_id=&responsible_kind=&responsible_id=` (`tasks_routine_list`) → `{ data: [Routine], meta }` |
| Nova rotina (`routine:create`) | goes to `/tarefas/rotinas/nova` | none |
| Remover | the dialog above | `DELETE /routines/{id}` |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 8 skeleton rows (5 on a phone) |
| Empty, none | `Empty` with icon `Repeat`, title "Nenhuma rotina cadastrada", text "Rotinas são o trabalho que se repete todo dia ou toda semana, com uma lista de itens para marcar. Cada pessoa vê as suas em Hoje.", button "Cadastrar rotina" (only with `routine:create`) |
| Empty, filtered | "Nada encontrado", text "Nenhuma rotina corresponde aos filtros. Confira o que você escolheu ou limpe os filtros.", "Limpar filtros" |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` (no `routine:read`); the responsible reaches his runs from Hoje |
| Success | toast "Rotina removida." |

## Responsive and accessibility

Table `caption` "Lista de rotinas"; the first column is the link; the last header is the hidden text "Ações". "Quando" is words. The count under the title is "1 rotina" / "6 rotinas". After a removal, focus goes to the page heading.

## Acceptance criteria covered

**AC-26** (the recurrence is shown as the module defines it), with `routine-form.md`.

## Open points

- None beyond the form's.
