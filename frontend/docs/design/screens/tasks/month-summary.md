# Resumo do mês

**Route:** `/tarefas/resumo` · **Layout:** App · **Desktop-first** · **Users:** the owner or manager (who does what, who is late, how much is delivered on time) · **Permission to open:** owner or `task:read`

Rules: `backend/crates/tasks/docs/tasks.md` (The month's summary, Situation and days late), tasks-and-routines **AC-6**. Patterns: `design-system.md` 6.1 (tables), 6.2, 6.6, 7.3 (percent), 7.4, 8.

## Purpose

Replace the monthly sheet: for a month, the figures of the whole company, of each responsible, and of each area. The first three figures say how things stand **now**; the last three say what happened **in the month**. It is a reading page: to act on a number, follow it to the list.

## Layout

```
+------------------------------------------------------------------------------------+
| Tarefas                                                                            |
| Lista | Resumo do mês                                                              |
|                                                                                    |
| Mês  [<] [ Outubro de 2026  v ] [>]                                                |
| Abertas, Atrasadas e Vencem hoje são de agora, qualquer que seja o mês.            |
|                                                                                    |
| Agora                                                                              |
| Abertas  12        Atrasadas  3        Vencem hoje  1                              |
|                                                                                    |
| Em outubro de 2026                                                                 |
| Criadas  10        Concluídas  8        % no prazo  83%                            |
|                                                                                    |
| Por responsável                                                                    |
| +--------------------------------------------------------------------------------+ |
| | Pessoa        Abertas Atrasadas Vencem hoje Criadas Concluídas % no prazo      | |
| | João Silva        4        1         1          5       4          75%         | |
| | Pedro Lima        3        2         0          5       4          100%        | |
| | Maria (não é mais membro)  1  0     0          0       0          —           | |
| |--------------------------------------------------------------------------------| |
| | Total            12        3         1         10       8          83%         | |
| +--------------------------------------------------------------------------------+ |
|                                                                                    |
| Por área                                                                           |
| ... the same columns, one row per area; the last row is the total                  |
|                                                                                    |
| Uma tarefa de duas pessoas conta uma vez na linha de cada uma e uma vez no total.  |
+------------------------------------------------------------------------------------+
```

`max-w-5xl`. The two tables use the same columns, so the eye reads them the same way. The "Total" row is the company's figures (a task of two people counts once there).

Phone (360 px): the month control on top; the "Agora" and "Em {mês}" figures as two small `dl` grids of three; each table row becomes a block: the name as a heading, then a 3 × 2 grid of "label value" pairs (Abertas, Atrasadas, Vencem hoje / Criadas, Concluídas, % no prazo); the total is the last block.

## Components

`PageHeader` with `SectionNav`, `Select` (the month) with two ghost icon buttons, `dl` of figures, `Table` (not `DataTable`: no paging, with a total row), `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## The month control

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Mês | "Mês" | the current month and the 23 before it, newest first, written "Outubro de 2026" | `mes` (`yyyy-MM`; the current month when absent) | `month` (`2026-10`) |

The icon buttons "Mês anterior" and "Próximo mês" (`ChevronLeft`, `ChevronRight`; 44 px on phones) move by one; "Próximo mês" is disabled in the current month. Changing the month keeps the page and the tables at `opacity-60` while the new figures load.

## The figures and the columns

| Column | Counts | Alignment | API field (the shape is confirmed with `openapi.json`) |
|---|---|---|---|
| Abertas | tasks A fazer or Em andamento now | right, `tabular-nums` | `open` |
| Atrasadas | open tasks Atrasada now | right | `overdue` |
| Vencem hoje | open tasks Vence hoje now | right | `due_today` |
| Criadas | tasks created in the month (Brasília date of `created_at`) | right | `created_in_month` |
| Concluídas | tasks Concluídas whose `concluded_on` is in the month | right | `concluded_in_month` |
| % no prazo | of the Concluídas with a deadline, the share No prazo, a whole percent rounded half up ("83%"); "—" with the hidden text "nenhuma concluída com prazo" when there are none | right | `on_time_percent` (`null`) |

The first three columns are as of now whatever the month. In the table "Por responsável" a person who left the company stays while he has figures, as "{nome} (não é mais membro)"; a purged user's row has the name "—" with the hidden text "pessoa removida". Employees have their own rows, one per person, with the marks of `employee-responsibles.md` ("(sem acesso)", "(desligado)", "Funcionário removido"; #77); a current employee's figures link with `responsavel=f.{partner_id}`. In "Por área" a removed area stays while it has figures, and the tasks without an area are the last row, "Sem área", while there is one; its figures open the list with `area=sem`. Rows come in the API's order.

**Numbers that open the list.** In a row of a current member or an area, "Abertas", "Atrasadas", and "Vencem hoje" are links that open `/tarefas` with that person or area and the situation (`responsavel={user_id}` or `area={id}`, plus `situacao=overdue` or `situacao=due_today`); "Criadas" opens it with `status=all` and the month as the period (`periodo=personalizado&de=2026-10-01&ate=2026-10-31`). A figure of 0 is plain text. "Concluídas" and "% no prazo" are plain: the list has no filter on the day of conclusion. A former member's row has no links, because the list filters former members as a group (`responsavel=ex`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open; change the month | changes the URL, then the query | `GET /tasks/summary?month=2026-10` (`tasks_task_summary`) → the company's figures, a row per responsible, a row per area |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and month control; two skeleton tables of 4 rows |
| Loading, again | tables at `opacity-60`, `aria-busy` |
| Empty (every figure is 0 and no row) | `Empty` with icon `ChartColumn`, title "Nada neste mês", text "Nenhuma tarefa foi criada nem concluída neste mês, e não há tarefa aberta.", button "Registrar tarefa" (only with `task:create`) |
| A month with no concluded task | the "% no prazo" cells are "—" |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |

## Responsive

From 1024 px both tables fit. Between 768 and 1023 px the number columns narrow and the headers wrap into two lines ("Vencem hoje", "Concluídas"). Below 768 px the blocks above. The figures at the top stay three per row down to 360 px (each is a number over a label).

## Accessibility

- The page's `h1` is "Resumo do mês" (the `<title>` too); the `SectionNav` named "Páginas de tarefas" joins it to "Lista". `h2` "Agora", "Em outubro de 2026", "Por responsável", "Por área".
- Real tables with a hidden `caption` ("Tarefas por responsável em outubro de 2026"), `th scope="col"` and `th scope="row"` for the name; the total row's header is "Total". On a phone the blocks keep each pair as a `dl`.
- The percent "83%" is text; "—" has its hidden explanation. A figure that is a link starts its accessible name with the number: "3, tarefas atrasadas de João Silva".
- The month control announces the new month politely ("Outubro de 2026").

## Acceptance criteria covered

**AC-6**: Criadas no mês 10, Concluídas no mês 8, % no prazo 83%; a task of João and Pedro counts once in each one's line and once in the total (the line under the tables says so).

## Open points

- The response's field names are written from the module's text (`Abertas`, `Atrasadas`, ...); the generated types decide them.
