# Execuções das rotinas

**Route:** `/tarefas/execucoes` · **Layout:** App · **Desktop-first** · **Users:** the owner or manager (what was done and what was not, day by day), the office clerk · **Permission to open:** owner or `routine:read`

Rules: `backend/crates/tasks/docs/routines.md` (RoutineRun: shown as, How runs are made, Usecases: run list), tasks-and-routines **AC-25**, **AC-27**. Patterns: `design-system.md` 6.1, 6.2, 6.6, 6.9 (routines), 7.4, 8.

## Purpose

See the days of each routine: which runs are pending today, which were **not done**, and which were done (and when, and with what left unchecked). It is the manager's follow-up of the standard work; the employee's side is Hoje and the run page.

## Layout

```
+------------------------------------------------------------------------------------------+
| Rotinas                                                                                  |
| 24 execuções                                                                             |
| Rotinas | Execuções                                                                      |
|                                                                                          |
| [Período: Últimos 7 dias v] [Rotina: Todas v] [Situação: Todas v] [Responsável: Todos v] |
| +--------------------------------------------------------------------------------------+ |
| | Dia         Rotina             Responsáveis  Situação                 Sem marcar  Feita por | |
| | 17/10/2026  Tratar as galinhas João          [Pendente]                    —            | |
| | 17/10/2026  Limpar a moega     João, Pedro   [Feita]                       2 (Vassoura…) João | |
| | 16/10/2026  Tratar as galinhas João          [Não feita]                   —            | |
| | 16/10/2026  Limpar o pátio     Ana           [Feita em 17/10/2026 (atrasada)] 0   Ana    | |
| +--------------------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------------------+
```

The `h1` is "Execuções"; the `SectionNav` ("Páginas de rotinas") shows "Rotinas" and "Execuções". Phone: rows with the day and the routine as a link, the badge, and the responsibles below.

## Components

`PageHeader` with `SectionNav`, `FilterBar` (`PeriodFilter`, a `Select`/combobox for the routine, `Select`, `MemberCombobox`), `DataTable` with `mobileRow` and the pager, `StatusBadge`, `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Filters

Default: **Últimos 7 dias** (today included), the API's order (`day` descending, then title).

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Últimos 7 dias" with `label="Dia"` ("Dia: Últimos 7 dias") | the presets of 6.2 | `periodo`, `de`, `ate` | `from`, `to` (dates, on the run's day) |
| Rotina | "Rotina: Todas" | Todas; the routines, removed ones included (they own runs) | `rotina` | `routine_id` (from `GET /routines?include_removed=true`) |
| Situação | "Situação: Todas" | Todas; Pendente (today's, not yet done); Não feita (a past day, not done); Feita | `situacao` (`pending`, `not_done`, `done`) | `status` |
| Responsável | "Responsável: Todos" | Todos; Eu; the members | `responsavel` | `responsible_id` |

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Dia | the day as the link to `/tarefas/execucoes/{id}` | left, `tabular-nums` | `day` |
| Rotina | the title the run kept | left | `title` |
| Responsáveis | the names, as in the list of routines | left | `responsibles` |
| Situação | **Pendente** (`outline`, `CircleDashed`: today and not done), **Não feita** (`destructive`, `XCircle`: a past day and not done), **Feita** (`success`, `CheckCircle2`), **Feita em {dd/mm/aaaa} (atrasada)** (`warning`, `Clock`: concluded after its day) | left | `status`, `not_done`, `late`, `concluded_at` |
| Sem marcar | for a done run, the number of items left unchecked and, in `title`, their texts; "—" otherwise | right | `items` (`checked`) |
| Feita por | the name of who concluded it; "—" otherwise | left | `concluded_by` |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open, filter, page | changes the URL, then the query | `GET /routine-runs?page=&per_page=&routine_id=&from=&to=&status=&responsible_id=` (`tasks_routine_run_list`) → `{ data: [RoutineRun], meta }` |
| Open a run | goes to `/tarefas/execucoes/{id}` | none |

There is no action on a row here; concluding a run is on its own page (`routine-run.md`).

## States and texts

| State | What the user sees |
|---|---|
| Loading | 8 skeleton rows (5 on a phone) |
| Empty, none yet | `Empty` with icon `Repeat`, title "Nenhuma execução ainda", text "As execuções aparecem a partir do dia em que uma rotina deve ser feita.", button "Ver as rotinas" |
| Empty, filtered | "Nada encontrado", text "Nenhuma execução corresponde aos filtros. Confira o que você escolheu ou limpe os filtros.", "Limpar filtros" |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |

## Responsive and accessibility

Table `caption` "Lista de execuções das rotinas"; the situation is a word with an icon, and for "Feita em … (atrasada)" the date is text; "Sem marcar" has the hidden header text "Itens sem marcar". The count is "1 execução" / "24 execuções". A link keeps the day and the routine in its name: "Execução de 16/10/2026: Tratar as galinhas".

## Acceptance criteria covered

**AC-25**, **AC-27** (a past run not concluded shows "Não feita"; concluded the next day it shows "Feita em 18/10/2026 (atrasada)").

## Open points

- None. The employee's view of a past not-done run is decided for now (Q132, 14.1): the manager sees it here.
