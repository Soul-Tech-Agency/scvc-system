# Tarefas

**Route:** `/tarefas` · **Layout:** App · **Desktop-first** · **Users:** the owner or manager (follows what is late and who does what), the office clerk (registers requests that arrive by phone or WhatsApp) · **Permission to open:** owner or `task:read`; "Nova tarefa" needs `task:create`; the row actions need `task:update` (the responsible may start and conclude his own)

Rules: `backend/crates/tasks/docs/tasks.md` (Task, Situation and days late, Usecases: list), tasks-and-routines **AC-3**, **AC-8**. Patterns: `design-system.md` 6.1, 6.2, 6.6, 6.9 (tasks), 6.16, 8.

## Purpose

The company's list of tasks, the replacement of the Tarefas sheet. It opens on what is **open** (A fazer and Em andamento), newest number first, with the attention strip on top for the late and due-today ones. A task is never deleted, so Concluídas and Canceladas are one filter away and the history stays whole.

The month's figures per person and per area are in the sibling page "Resumo do mês" (`month-summary.md`); a `SectionNav` under the title joins the two.

## Layout

```
+------------------------------------------------------------------------------------------+
| Tarefas                                                          [ + Nova tarefa ]       |
| 42 tarefas                                                                               |
| Lista | Resumo do mês                                                                    |
|                                                                                          |
| (!) Tarefas que precisam de você                                                         |
|     3 tarefas atrasadas                                         [ Ver atrasadas ]        |
|     1 tarefa vence hoje                                         [ Ver as de hoje ]       |
|                                                                                          |
| [ (lupa) Buscar por número ou tarefa  ] [Status: Abertas v] [Situação: Todas v]          |
| [Área: Todas v] [Responsável: Todos v] [Prioridade: Todas v]  [Mais filtros v] Limpar    |
| +--------------------------------------------------------------------------------------+ |
| | Nº  Tarefa                  Área           Responsáveis   Prio.  Prazo   Situação  Status [..]| |
| |--------------------------------------------------------------------------------------| |
| | 12  Trocar lâmpada da moega Silos e Arm.   João, Pedro    Alta   15/10   Atrasada·2d  A fazer | |
| | 11  Limpar o pátio          Pátio e Limp.  João           Média  17/10   Vence hoje  Em andamento| |
| | ...                                                                                  | |
| +--------------------------------------------------------------------------------------+ |
| 1–20 de 42        Linhas por página [20 v]        < Anterior  1 2 3  Próxima >           |
+------------------------------------------------------------------------------------------+
```

"Mais filtros" opens a second row inside the bar (a `Collapsible`, closed; it opens by itself when one of its filters is active): Setor, Quem pediu, Criada em (period), and the checkbox "Só de quem saiu da companhia".

Phone (360 px): the search always visible; with more than two filters they go in the `Sheet` "Filtros (n)" (6.2). Rows: the title as a link, "nº 12 · Silos e Armazenagem" below, the responsibles' names, then the badges (situation with days, Alta, status) and the deadline; the actions button at the top right. The attention strip stays above the search.

## Components

`PageHeader` with `SectionNav` ("Lista", "Resumo do mês"), the attention strip (6.16: `Alert` `warning`), `FilterBar` (`SearchInput`, `Select`s, `MemberCombobox` for people, `PeriodFilter`, `Collapsible`), `DataTable` with `mobileRow` and the pager, `StatusBadge`, `DropdownMenu`, the dialogs of `task-status-dialogs.md`, `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Filters

The default is **Status: Abertas**, no period. A change goes back to page 1.

| Control | Label (closed) | Options | URL | API parameter |
|---|---|---|---|---|
| Busca | placeholder "Buscar por número ou tarefa" | text; a whole number finds that task, a word finds titles. Debounced (6.2) | `busca` | `search` |
| Status | "Status: Abertas" | Abertas (A fazer + Em andamento; the default), A fazer, Em andamento, Concluídas, Canceladas, Todas | `status` (`open` default and omitted from the URL, `to_do`, `in_progress`, `done`, `canceled`, `all`) | `status`, repeatable: `open` sends `to_do` and `in_progress`; `all` sends none |
| Situação | "Situação: Todas" | Todas; Em dia, Vence hoje, Atrasada, No prazo, Com atraso | `situacao` (the API's values `on_schedule`, `due_today`, `overdue`, `on_time`, `late`) | `situation` |
| Área | "Área: Todas" | Todas as áreas; the company's areas, removed ones included (they own old tasks) | `area` (id) | `area_id` (from `GET /areas?include_removed=true`) |
| Responsável | "Responsável: Todos" | Todos; Eu; the people of `GET /tasks/people` (members and current employees, "sem acesso" marked; #77); "Quem saiu da companhia" | `responsavel` (a `user_id`, `f.{partner_id}` for an employee, or `ex`) | `responsible_id`; `f.` sends `responsible_kind=employee&responsible_id=`; `ex` sends `former_responsible=true` (AC-8; also terminated employees) |
| Prioridade | "Prioridade: Todas" | Todas; Alta, Média, Baixa | `prioridade` (`high`, `medium`, `low`) | `priority` |
| Setor (more filters) | "Setor: Todos" | the sectors of the chosen Área (all sectors, grouped by area, without it) | `setor` (id) | `sector_id` |
| Quem pediu (more filters) | "Quem pediu: Todos" | Todos; Eu; the members | `pediu` (a `user_id`) | `requester_id` |
| Criada em (more filters) | `PeriodFilter`, "Período" with `label="Criada em"`, presets of 6.2, with "Todo o período" as the default | | `periodo`, `de`, `ate` | `from`, `to`: dates `yyyy-MM-dd` on the created date (to confirm against `openapi.json`: the module's text says "on the created date") |
| Só de quem saiu da companhia | a `Checkbox` | | `responsavel=ex` (the same as the option above) | `former_responsible=true` |

Chosen "Quem saiu da companhia" the "Responsável" select reads "Responsável: Quem saiu da companhia", and the checkbox is that same state; it is shown only in "Mais filtros" because it is rare.

`MemberCombobox` is the picker of 6.12: it reads `GET /member-names`, which any member can read (Q124, 14.1), so "Quem pediu" always lists the people, after "Todos" and "Eu". "Responsável" is the filter form of `ResponsibleCombobox` (#77, `employee-responsibles.md`); a reader whom `GET /tasks/people` refuses (403) gets the members of `GET /member-names` instead, with the helper "Só aparecem membros com acesso ao sistema." (a safety kept only until QA Security approves ADR 0021 Delta 2, which opens the list to any member).

### The attention strip

6.16, with the title "Tarefas que precisam de você": one line per case with its count in words and a button that sets the filters:

| Line | Button | Sets |
|---|---|---|
| "{n} tarefas atrasadas" (1: "1 tarefa atrasada") | "Ver atrasadas" | `status=open`, `situacao=overdue` |
| "{n} tarefas vencem hoje" (1: "1 tarefa vence hoje") | "Ver as de hoje" | `status=open`, `situacao=due_today` |

The counts are the company's `overdue` and `due_today` figures of `GET /tasks/summary` (the three "as of now" figures, whatever the month), one call that the summary page also uses. A line shows only when its count is above 0 and the list is not already filtered to that situation. A failed call draws no strip.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nº | the number, as the link to `/tarefas/{id}` | right, `tabular-nums` | `number` |
| Tarefa | the title (2 lines, then ellipsis); below, in `text-muted-foreground`, the sector when there is one | left | `title`, `sector.name` |
| Área | the name | left | `area.name` |
| Responsáveis | the first two names and "+{n}" (the full list in `title`); a former member as "{nome} (não é mais membro)"; employees with "(sem acesso)", "(desligado)", or "Funcionário removido" (#77) | left | `responsibles` |
| Prioridade | badge | left | `priority` |
| Prazo | date, or "—" with the hidden text "sem prazo" | right, `tabular-nums` | `deadline` |
| Situação | badge with the days ("Atrasada · 2 dias", "Vence hoje", "Em dia", "No prazo", "Com atraso · 1 dia"); empty for a Cancelada task or one without a deadline | left | `situation`, `days_late` |
| Status | badge | left | `status` |
| (Ações) | `MoreHorizontal` menu | right | — |

The order is the API's (`number` descending). No sorting is offered.

## Row actions

The menu is named "Ações da tarefa nº {número}".

| Item | Visible when | What it does |
|---|---|---|
| Ver | always | goes to `/tarefas/{id}` |
| Editar | owner or `task:update` | goes to `/tarefas/{id}/editar` |
| Iniciar | A fazer, and the viewer is an owner, has `task:update`, or is a responsible | the confirm of `task-status-dialogs.md` |
| Concluir | open, same viewers | the dialog with the date |
| Registrar observação | always for who may open the task | goes to `/tarefas/observacoes/nova?tarefa={id}` |
| Reabrir | Concluída or Cancelada, owner or `task:update` | the confirm |
| Cancelar tarefa | open, owner or `task:update`; after a `Separator`, `text-destructive` | the dialog with the reason |
| Ver histórico | owner or `change_record:read` | `/auditoria/alteracoes?entidade=task&registro={id}` |

There is no "Remover": a task is never deleted.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open, filter, page | changes the URL, then the query | `GET /tasks?page=&per_page=&status=&situation=&area_id=&sector_id=&responsible_id=&requester_id=&priority=&former_responsible=&from=&to=&search=` (`tasks_task_list`) → `{ data: [Task], meta }` |
| Nova tarefa (`task:create`) | goes to `/tarefas/nova` (`task-form.md`) | none |
| The attention strip's buttons | set the filters | none (the counts come from `GET /tasks/summary`) |
| Status actions | the dialogs | `POST /tasks/{id}/status` |
| Limpar filtros | back to Status: Abertas and nothing else; page 1 | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and filters; 8 skeleton rows (5 on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no task at all | `Empty` with icon `ListTodo`, title "Nenhuma tarefa cadastrada", text "Registre o que precisa ser feito, quem faz e até quando. Cada pessoa vê as suas tarefas no celular.", button "Registrar tarefa" (only with `task:create`) |
| Empty, open filter with none open | `Empty` with icon `CircleCheck`, title "Nenhuma tarefa aberta", text "Tudo o que foi pedido está concluído ou cancelado.", button "Ver todas" (sets `status=all`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma tarefa corresponde à busca ou aos filtros. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` (no `task:read`); a responsible with no permission has Minhas tarefas |
| Success | toasts of the dialogs: "Tarefa iniciada.", "Tarefa concluída.", "Tarefa cancelada.", "Tarefa reaberta." |

The count under the title is "1 tarefa" / "42 tarefas" (the filtered total).

## Responsive

From 1024 px the table fits without scrolling (9 columns). Between 768 and 1023 px "Área" and "Status" are the ones to drop into the second line of "Tarefa" (the area and the status badge below the title) so no horizontal scroll is needed. Below 768 px the list rows and the `Sheet` of filters as above.

## Accessibility

- Table `caption` "Lista de tarefas"; the first column is the link; the last header is the hidden text "Ações".
- The situation, status, and priority are words in badges with icons; "—" in "Prazo" has the hidden text "sem prazo".
- The strip is a polite status; its buttons say what they filter. The count of results is announced politely after a filter changes. After a status change from the menu, focus returns to the row's menu button, or to the page heading if the row left the filtered list.

## Acceptance criteria covered

**AC-3** (the situations and days late in the list), **AC-8** (the filter "Quem saiu da companhia" lists the tasks of a former member, shown as "(não é mais membro)"), **AC-11** (both company kinds see the list; each its own).

## Open points

- The type of `from` and `to` (dates or instants) is confirmed when the module is in `openapi.json`.
