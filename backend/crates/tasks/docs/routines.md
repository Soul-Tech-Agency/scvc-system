# tasks: routines

The standard tasks that must be done every day, every few days, or on some weekdays ("tratar as galinhas", "limpar a moega"), with a checklist. Each day a routine is due is a run, apart from the numbered tasks, so daily work doesn't fill the task list or its summary. Each member sees his runs of the day in Hoje; a run not concluded on its day is "Não feita" in the day's report.

## Entities

### Routine

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| title | `String` | required ("Informe a rotina."); up to 200 characters |
| area_id | `Uuid` | an area of the company not removed when set (`invalid`, "Escolha uma área ativa.") |
| sector_id | `Option<Uuid>` | a sector of that area, not removed when set (`invalid`, "Escolha um setor ativo desta área.") |
| responsible_ids | `Vec<Uuid>` | 1 to 10 members, without repeats (`invalid`, "Escolha pelo menos um responsável."; above 10, "Escolha no máximo 10 responsáveis.") |
| recurrence | `Recurrence` | see below |
| start_date | `NaiveDate` | the first day it can be due; today when not sent |
| items | `Vec<ChecklistItem>` | 0 to 30 items (`invalid` on `items`, "A lista pode ter no máximo 30 itens."), in order; each with an `id` and a `text` (required, "Informe o item.", up to 200 characters) |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Value objects

- `Recurrence`, stored as `recurrence` (`daily`, `every_n_days`, or `weekly`), `every_days` (only `every_n_days`), and `weekdays` (only `weekly`), tied by `CHECK`s:

| Value | pt-BR | Due on |
|---|---|---|
| `Daily` | Todo dia | every day from `start_date` |
| `EveryNDays { days }` | A cada N dias | `start_date` + k × `days`; `days` from 2 to 365 (`invalid` on `every_days`, "Informe a cada quantos dias, de 2 a 365.") |
| `Weekly { weekdays }` | Semanal | the chosen weekdays (1 Monday to 7 Sunday) from `start_date`; at least one (`invalid` on `weekdays`, "Escolha pelo menos um dia da semana.") |

- `RunStatus`: `Pending` or `Done`. Stored as `pending` / `done`.

### RoutineRun

One day of one routine.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| routine_id | `Uuid` | unique together with `day` |
| day | `NaiveDate` | the day it is due |
| title, area_id, sector_id, responsible_ids | | copied from the routine when the run is made |
| items | `Vec<RunItem>` | the routine's items when the run is made: `item_id`, `text`, and `checked` (false until concluded) |
| status | `RunStatus` | `Pending`, then `Done` |
| concluded_by | `Option<Uuid>` | the user who concluded it |
| concluded_at | `Option<DateTime<Utc>>` | |
| version | `i64` | |
| created_at | `DateTime<Utc>` | |

**Shown as:** Pendente (today, `Pending`); Não feita (a past day, `Pending`); Feita; "Feita em {dd/mm/aaaa} (atrasada)" when `concluded_at`'s Brasília date is after `day`.

## How runs are made

- Every 15 minutes, `app` runs `CreateRoutineRunsUseCase`: for each routine not removed, it creates the runs due from 6 days before today up to today that don't exist yet, never before `start_date` or the Brasília date of the routine's `created_at`. The 6 days cover a server that was down.
- `register` creates today's run at once when the routine is due today, so Hoje shows it.
- `update` first creates today's run, when due and missing, from the routine as it was: a change applies from the next day, and runs already made keep what they were.
- `remove` stops new runs; the runs already made stay.

## Concluding a run

`POST /routine-runs/{id}/conclude` with `checked_item_ids`: the run becomes `Done`, with `concluded_by`, `concluded_at`, and each item's `checked`. Any item can be left unchecked: the report lists it. An id not among the run's items is `invalid` on `checked_item_ids` ("Item da lista não encontrado."). A past day's run can still be concluded. A concluded run doesn't change (`run_concluded`). An observation about it (Feito by default on the screen, with photos) is recorded through `POST /observations` with `routine_run_id` (see `docs/observations.md`).

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| routine register | owner or `routine:create` | see How runs are made |
| routine get / list | owner or `routine:read` | filters `area_id`, `sector_id`, `responsible_id`, `include_removed`; ordered by title, then `id` |
| routine update | owner or `routine:update` | every field; see How runs are made |
| routine remove | owner or `routine:delete` | |
| run get | owner, `routine:read`, or a responsible of the run | |
| run list | owner or `routine:read` | filters `routine_id`, `from` and `to` on `day`, `status` (`pending`, `not_done`, `done`), `responsible_id`; ordered by `day` descending, title, `id` |
| run list_mine | any member of the company | `GET /routine-runs/mine`: the caller's runs of today only, by title; a past run not done is reached through `run list`, with `routine:read` |
| run conclude | owner, `routine:update`, or a responsible of the run | see Concluding a run |
| run create_due | `System` only | `CreateRoutineRunsUseCase`, the job above |
| purge | — | not exposed |

## Routes

The standard routes `/routines` (register, list, get, update, remove); `GET /routine-runs`, `GET /routine-runs/mine`, `GET /routine-runs/{id}`, `POST /routine-runs/{id}/conclude`. A routine answers `{ id, title, area, sector, responsibles: [{ user_id, name, member }], recurrence: { kind, every_days, weekdays }, start_date, items: [{ id, text }], created_at, deleted_at }`; a run `{ id, routine_id, day, title, area, sector, responsibles, items: [{ item_id, text, checked }], status, not_done, late, concluded_by, concluded_at }`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `run_concluded` | 422 | Esta rotina já foi concluída. | `conclude` of a run already `Done` |

## Tables

| Table | Description |
|---|---|
| `tasks.routines` | routines; `recurrence`, `every_days`, and `weekdays` (`SMALLINT[]`) with their `CHECK`s; `sector_id`, `every_days`, `weekdays`, and `deleted_at` nullable |
| `tasks.routine_responsibles` | primary key `(routine_id, user_id)` |
| `tasks.routine_items` | `id`, `routine_id`, `position`, `text`; an item removed from the routine is deleted here, its runs keep their copy |
| `tasks.routine_runs` | runs; unique `(routine_id, day)`; index `(company_id, day)`; `concluded_by` and `concluded_at` set together with `done` (`CHECK`) |
| `tasks.routine_run_responsibles` | primary key `(run_id, user_id)`; index on `user_id` |
| `tasks.routine_run_items` | primary key `(run_id, item_id)`; `position`, `text`, `checked` |
