# Execuções das rotinas

**Route:** `/tarefas/execucoes` · **Layout:** App · **Desktop-first** · **Users:** the owner or manager (what was done and what was not, day by day), the office clerk · **Permission to open:** owner or `routine:read`

Rules: `backend/crates/tasks/docs/routines.md` (RoutineRun: shown as, How runs are made, Usecases: run list), tasks-and-routines **AC-25**, **AC-27**. Patterns: `design-system.md` 6.1, 6.2, 6.6, 6.9 (routines), 7.4, 8.

## Purpose

See the days of each routine: which runs are pending today, which were **not done**, and which were done (and when, and with what left unchecked). It is the manager's follow-up of the standard work; the employee's side is Hoje and the run page. It is also the only way to somebody else's run: who can change routines concludes here for a person without access.

## Layout

```
+------------------------------------------------------------------------------------------+
| Execuções                                                                                |
| 24 execuções nos últimos 7 dias                                                          |
| Rotinas | Execuções                                                                      |
|                                                                                          |
| [Dia: Últimos 7 dias v] [Rotina: Todas v] [Situação: Todas v] [Responsável: Todos v]     |
| +--------------------------------------------------------------------------------------+ |
| | Dia         Rotina             Responsáveis  Situação     Itens sem marcar  Feita por | |
| | 17/10/2026  Tratar as galinhas João          [Pendente]   —                 —         | |
| | 17/10/2026  Limpar a moega     João, José    [Feita]      2 (Água, Ovos)    João      | |
| | 16/10/2026  Tratar as galinhas João          [Não feita]  —                 —         | |
| | 16/10/2026  Limpar o pátio     Ana           [Feita em 17/10/2026 (atrasada)] Nenhum Ana | |
| +--------------------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------------------+
```

The `h1` is "Execuções" (the `<title>` too); the `SectionNav` ("Páginas de rotinas") shows "Rotinas" and "Execuções". Phone: rows with "17/10/2026 · Limpar a moega" as the link (44 px), the badge, the responsibles, and for a done run "Feita por João" and "Itens sem marcar: 2 (Água, Ovos)".

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`PeriodFilter`, `RecordSelect`, `FilterSelect`, `ResponsibleFilter`), `DataTable` with `mobileRow` and the pager, `RunStatusBadge`, `EmptyState`, `ErrorAlert`, `ForbiddenState`.

## Filters

Default: **Últimos 7 dias** (today included), the API's order (`day` descending, then title). The filters are remembered as on the other lists (`lib/remembered-screens.ts`).

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Dia: Últimos 7 dias" | the presets of 6.2, "Todo o período" too | `periodo`, `de`, `ate` | `from`, `to` (dates, on the run's day) |
| Rotina | "Rotina: Todas" | Todas as rotinas; the first 100 routines by title, removed ones included with "(removida)" (they own runs). One that is not among them (it came by a link) is named by its run, or "não encontrado" | `rotina` | `routine_id` (from `GET /routines?include_removed=true`) |
| Situação | "Situação: Todas" | Todas; Pendente (today's, not yet done); Não feita (a past day, not done); Feita | `situacao` (`pending`, `not_done`, `done`) | `status` |
| Responsável | "Responsável: Todos" | as in the list of routines (`routines.md`) | `responsavel` | `responsible_id`; for an employee also `responsible_kind=employee` |

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Dia | the day as the link to `/tarefas/execucoes/{id}` | left, `tabular-nums` | `day` |
| Rotina | the title the run kept | left | `title` |
| Responsáveis | the names, as in the list of routines | left | `responsibles` |
| Situação | **Pendente** (`outline`, `CircleDashed`: today and not done), **Não feita** (`destructive`, `XCircle`: a past day and not done), **Feita** (`success`, `CheckCircle2`), **Feita em {dd/mm/aaaa} (atrasada)** (`warning`, `Clock`: concluded after its day) | left | `status`, `not_done`, `late`, `concluded_at` |
| Itens sem marcar | for a done run, how many items were left unchecked and their texts, "2 (Água, Ovos)", in at most two lines, or "Nenhum"; "—" otherwise | left | `items` (`checked`) |
| Feita por | the name of who concluded it; "—" otherwise | left | `concluded_by` |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open, filter, page | changes the URL, then the query | `GET /routine-runs?page=&per_page=&routine_id=&from=&to=&status=&responsible_kind=&responsible_id=` (`tasks_routine_run_list`) → `{ data: [RoutineRun], meta }` |
| Open a run | goes to `/tarefas/execucoes/{id}` | none |

There is no action on a row here; concluding a run is on its own page (`routine-run.md`), and the list is read again after it. "Ver execuções", in the menu of each routine, opens this list with the routine chosen.

## States and texts

| State | What the user sees |
|---|---|
| Loading | 8 skeleton rows (5 on a phone) |
| Empty, no filter | `Empty` with icon `Repeat`, title "Nenhuma execução neste período", text "As execuções aparecem a partir do dia em que uma rotina deve ser feita. Para ver as antigas, troque o período.", button "Ver as rotinas" |
| Empty, filtered | "Nada encontrado", text "Nenhuma execução corresponde aos filtros. Só aparecem os dias escolhidos em Dia. Confira o que você escolheu ou limpe os filtros.", "Limpar filtros" (the period goes back to 7 days) |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |

## Responsive and accessibility

Table `caption` "Lista de execuções das rotinas"; the situation is a word with an icon, and for "Feita em … (atrasada)" the date is text. The count is "1 execução" / "24 execuções", followed by "nos últimos 7 dias" while the days are the default ones, which on a phone have no chip. The link of the day has the routine in its name: "Execução de 16/10/2026: Tratar as galinhas".

## Acceptance criteria covered

**AC-25**, **AC-27** (a past run not concluded shows "Não feita"; concluded the next day it shows "Feita em 18/10/2026 (atrasada)").

## Open points

- None. The employee's view of a past not-done run is decided for now (Q132, 14.1): the manager sees it here.
