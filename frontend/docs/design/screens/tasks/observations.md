# Observações

**Route:** `/tarefas/observacoes` · **Layout:** App · **Desktop-first** · **Users:** the owner or manager (looks for the findings of a period, of a sector, or of a person), the office clerk · **Permission to open:** owner or `observation:read`

Rules: `backend/crates/tasks/docs/observations.md` (Observation, Usecases: list), tasks-and-routines **AC-14**, **AC-17**. Patterns: `design-system.md` 6.1, 6.2, 6.6, 6.9 (inspection), 8.

> **Not asked for by a story.** The specs ask for the day's report (`daily-report.md`) and the page of one observation. This list exists because the API offers it (`GET /observations` with filters) and because the manager will ask "show me every grave finding this month". It is drawn small; kept by the decision of Q131 (14.1); if it turns out not to be wanted, drop it and the sidebar entry.

## Purpose

Find observations across days: a period, a sector, a situation, an author, or where they were recorded (the inspection, a task, a routine). The day-by-day reading is the report; this list is for the search.

## Layout

```
+------------------------------------------------------------------------------------------+
| Observações                                                                              |
| 38 observações                                                                           |
| [Período: Últimos 7 dias v] [Área: Todas v] [Setor: Todos v] [Situação: Todas v]         |
| [Quem registrou: Todos v] [Registrada em: Todas v]                          Limpar filtros|
| +--------------------------------------------------------------------------------------+ |
| | Data        Setor / ponto           Situação  O que foi visto          Tarefa  Fotos  | |
| | 17/10/2026  Oficina · telhado       [Média]   Goteira sobre os sacos…  nº 12   3      | |
| | 17/10/2026  Galinheiro              [OK]      Tudo em ordem            —       1      | |
| +--------------------------------------------------------------------------------------+ |
| 1–20 de 38                                          < Anterior  1 2  Próxima >           |
+------------------------------------------------------------------------------------------+
```

Phone: the search-less filters in the `Sheet` "Filtros (n)"; rows with the situation badge and the date on the first line, the sector and point, the text cut at 2 lines, "nº 12" and the photo count at the end.

## Components

`PageHeader`, `FilterBar` (`PeriodFilter`, `Select`s, `MemberCombobox`), `DataTable` with `mobileRow` and the pager, `StatusBadge`, `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Filters

Default: **Últimos 7 dias**, newest first (the API's order is `date`, `created_at`, `id`, descending), 20 per page.

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Últimos 7 dias" | the presets of 6.2; default Últimos 7 dias | `periodo`, `de`, `ate` | `from`, `to` (dates `yyyy-MM-dd`, on the observation's date) |
| Área | "Área: Todas" | the areas, removed included | `area` | `area_id` |
| Setor | "Setor: Todos" | the sectors, grouped by área, removed included | `setor` | `sector_id` |
| Situação | "Situação: Todas" | Todas; **Com problema** (Leve, Média, Grave); OK; Feito; Leve; Média; Grave | `situacao` (`problem`, `ok`, `done`, `minor`, `moderate`, `severe`) | `situation`, repeatable: `problem` sends `minor`, `moderate`, and `severe` |
| Quem registrou | "Quem registrou: Todos" | Todos; Eu; the members | `autor` (a `user_id`) | `author_id` |
| Registrada em | "Registrada em: Todas" | Todas; Vistoria; Tarefa; Rotina | `tipo` (`inspection`, `task`, `routine_run`) | `record_of` |
| (chip) Uma tarefa | "Só desta tarefa" with an `X`, from the task page | | `tarefa` | `task_id` |
| (chip) Uma execução | "Só desta execução" with an `X` | | `execucao` | `routine_run_id` |

A link with `tarefa` or `execucao` opens with no period, so the record's whole history shows (6.2).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Data | the date as the link to `/tarefas/observacoes/{id}` | left, `tabular-nums` | `date` |
| Setor | "{setor} · {ponto}"; the área below in `text-muted-foreground`; "—" for a task or run without a sector | left | `sector`, `point` |
| Situação | badge | left | `situation` |
| O que foi visto | the text cut at 2 lines | left | `text` |
| Registrada por | the author | left | `author` |
| Tarefa | "nº 12" as a link (to the task for who may read it) when the observation opened one; "—" otherwise | right | `opened_task` |
| Fotos | the count of files not removed with the `Camera` icon; "—" with none | right | `attachments` |

No actions column: the row is a link; the menu of the observation is on its page.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open, filter, page | changes the URL, then the query | `GET /observations?page=&per_page=&from=&to=&area_id=&sector_id=&situation=&author_id=&task_id=&routine_run_id=&record_of=` (`tasks_observation_list`) → `{ data: [Observation], meta }` |

## States and texts

| State | What the user sees |
|---|---|
| Loading | 8 skeleton rows (5 on a phone) |
| Empty, none yet | `Empty` with icon `MessageSquareText`, title "Nenhuma observação registrada", text "As observações da vistoria, das tarefas e das rotinas aparecem aqui, com as fotos e os vídeos.", button "Fazer a vistoria" (with `observation:create`) |
| Empty, filtered | "Nada encontrado", text "Nenhuma observação corresponde aos filtros. Confira o que você escolheu ou limpe os filtros.", "Limpar filtros" |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |

## Responsive and accessibility

Table `caption` "Lista de observações"; the situation is a word with an icon; the photo count is "3" with the hidden text "3 fotos ou vídeos". The date link names the observation: "Observação de 17/10/2026, Média, Oficina".

## Acceptance criteria covered

None directly; it reads what **AC-14** and **AC-17** record.

## Open points

- Decided (Q131, 14.1): keep this list.
