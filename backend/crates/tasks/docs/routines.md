# tasks: routines

The standard tasks that must be done every day, every few days, or on some weekdays ("tratar as galinhas", "limpar a moega"), with a checklist. Each day a routine is due is a run, apart from the numbered tasks, so daily work doesn't fill the task list or its summary. Each member sees his runs of the day in Hoje; a run not concluded on its day is "Não feita" in the day's report.

## Entities

### Routine

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| title | `String` | required ("Informe a rotina."); up to 200 characters |
| area_id | `Uuid` | an area of the company not removed when set (`invalid`, "Escolha uma área ativa."); a routine keeps an area or a sector removed later, and goes on making runs |
| sector_id | `Option<Uuid>` | a sector of that area, not removed when set (`invalid`, "Escolha um setor ativo desta área.") |
| responsibles | `Vec<PersonRef>` | 1 to 10 people, without repeats, sent as `{ kind, id }`: members, or current employees with or without login (ADR 0021, Erratum 2). `invalid` on `responsibles`: "Escolha pelo menos um responsável."; above 10, "Escolha no máximo 10 responsáveis."; an added one who isn't current, "Escolha um membro ou um funcionário atual da companhia." One who leaves stays |
| recurrence | `Recurrence` | see below |
| start_date | `NaiveDate` | the first day it can be due; today when not sent |
| applies_from | `NaiveDate` | the first day whose run comes from the routine as it is now: the day it was registered, then the day after each change; not answered |
| items | `Vec<ChecklistItem>` | 0 to 30 items (`invalid` on `items`, "A lista pode ter no máximo 30 itens."), in order; each with an `id` and a `text` (required, "Informe o item.", up to 200 characters) |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Value objects

- `Recurrence`, stored as `recurrence` (`daily`, `every_n_days`, or `weekly`), `every_days` (only `every_n_days`), and `weekdays` (only `weekly`), tied by `CHECK`s; what is sent and doesn't belong to the kind is left out:

| Value | pt-BR | Due on |
|---|---|---|
| `Daily` | Todo dia | every day from `start_date` |
| `EveryNDays { days }` | A cada N dias | `start_date` + k × `days`; `days` from 2 to 365 (`invalid` on `every_days`, "Informe a cada quantos dias, de 2 a 365.") |
| `Weekly { weekdays }` | Semanal | the chosen weekdays (1 Monday to 7 Sunday) from `start_date`; at least one (`invalid` on `weekdays`, "Escolha pelo menos um dia da semana.") |

- `RunSituation`: `Pending` (its day is today), `NotDone` (a past day), or `Done`; the `status` filter of the runs. Only `pending` and `done` are stored.

### RoutineRun

One day of one routine.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated when it is made |
| company_id | `Uuid` | |
| routine_id | `Uuid` | unique together with `day` |
| day | `NaiveDate` | the day it is due |
| title, area_id, sector_id, responsibles | | copied from the routine when the run is made |
| items | `Vec<RunItem>` | the routine's items when the run is made: `item_id`, `text`, and `checked` (false until concluded) |
| conclusion | `Option<Conclusion>` | the user who concluded it (`by`) and when (`at`); stored as `status`, `concluded_by`, and `concluded_at` |
| version | `i64` | |
| created_at | `DateTime<Utc>` | |

**Shown as:** Pendente (`Pending`); Não feita (`NotDone`); Feita; "Feita em {dd/mm/aaaa} (atrasada)" when `concluded_at`'s Brasília date is after `day`.

## How runs are made

- Every 15 minutes, `app` runs `CreateRoutineRunsUseCase`: for each routine not removed, it creates the runs due from 6 days before today up to today that don't exist yet, never before `start_date` or `applies_from`. The 6 days cover a server that was down. One transaction per company, with one `ActionPerformed` (`tasks.routine_run.create_due`, entity `company`, with how many); a company that fails, or takes more than 10 seconds, doesn't hold the others. The companies whose newest run is the oldest come first, so a run of the job that was cut goes on from where it stopped.
- A removed company gets no new runs; brought back, it gets the ones of the last 6 days and of today, by the same rule.
- `register` creates today's run at once when the routine is due today, so Hoje shows it.
- `update` first creates the runs due and missing up to today, from the routine as it was: a change applies from the next day, also when the new recurrence is due today, and runs already made keep what they were.
- A day is made once: `(routine_id, day)` is unique, and a day already made is left as it is. The routine is locked before its run is written, so a change and the job wait for each other.
- `remove` first creates the runs due and missing up to today, as `update` does, and only then stops new ones; the runs already made stay.
- The runs `register`, `update`, and `remove` create have no audit record of their own: only theirs is written.

## Concluding a run

`POST /routine-runs/{id}/conclude` with `checked_item_ids`: the run becomes `Done`, with `concluded_by`, `concluded_at`, and each item's `checked`. Any item can be left unchecked: the report lists it. An id not among the run's items is `invalid` on `checked_item_ids` ("Item da lista não encontrado."). A past day's run can still be concluded. A concluded run doesn't change (`run_concluded`). An observation about it (Feito by default on the screen, with photos) is recorded through `POST /observations` with `routine_run_id` (see `docs/observations.md`). It takes the run's sector; on a run without one, or whose sector was removed, a sector must be chosen (`invalid` on `sector_id`, "Escolha o setor."). **Waits for the user:** whether that sector may be left out, as the rule was first written ("optional on a task or a run").

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| routine register | owner or `routine:create` | up to 200 active routines per company, counted with the company's registrations in line; at most 120 observations and routines per person or key in 10 minutes (`backend/app/docs/middleware.md`); see How runs are made; retries in `docs/tasks.md` (Retries of a register) |
| routine get / list | owner or `routine:read` | filters `area_id`, `sector_id`, `responsible_id` (with `responsible_kind=employee`, an employee's), `include_removed`; ordered by title, then `id`; `get` doesn't find a removed one |
| routine update | owner or `routine:update` | every field; see How runs are made |
| routine remove | owner or `routine:delete` | |
| run get | owner, `routine:read`, or a responsible of the run | |
| run list | owner or `routine:read` | filters `routine_id`, `from` and `to` on `day`, `status` (`pending`, `not_done`, `done`), `responsible_id` as above; ordered by `day` descending, title, `id` |
| run list_mine | any member of the company | `GET /routine-runs/mine`: the caller's runs of today only, by title; a past run not done is reached through `run list`, with `routine:read` |
| run conclude | owner, `routine:update`, or a responsible of the run | see Concluding a run |
| run create_due | `System` only | `CreateRoutineRunsUseCase`, the job above |
| purge | — | not exposed |

## Routes

The standard routes `/routines` (register, list, get, update, remove); `GET /routine-runs`, `GET /routine-runs/mine`, `GET /routine-runs/{id}`, `POST /routine-runs/{id}/conclude`. A routine answers `{ id, title, area, sector, responsibles: [{ kind, id, user_id, name, member, access, status }], recurrence: { kind, every_days, weekdays }, start_date, items: [{ id, text }], created_at, deleted_at }`; a run `{ id, routine_id, day, title, area, sector, responsibles, items: [{ item_id, text, checked }], status, not_done, late, concluded_by, concluded_at, caller_is_responsible }`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `run_concluded` | 422 | Esta rotina já foi concluída. | `conclude` of a run already `Done` |
| `routine_limit` | 422 | Esta companhia já tem 200 rotinas ativas. Remova uma que não usa mais para cadastrar outra. | `register` in a company with 200 routines not removed |

## Tables

| Table | Description |
|---|---|
| `tasks.routines` | routines; `recurrence`, `every_days`, and `weekdays` (`SMALLINT[]`) with their `CHECK`s; `sector_id`, `every_days`, `weekdays`, and `deleted_at` nullable |
| `tasks.routine_responsibles` | `user_id` or `partner_id`, exactly one (`CHECK`), and `position`; each person once per routine; indexes on both |
| `tasks.routine_items` | `id`, `routine_id`, `position`, `text`; an item removed from the routine is deleted here, its runs keep their copy |
| `tasks.routine_runs` | runs; unique `(routine_id, day)`; index `(company_id, day)`; `concluded_by` and `concluded_at` set together with `done` (`CHECK`) |
| `tasks.routine_run_responsibles` | as `routine_responsibles`, per run |
| `tasks.routine_run_items` | primary key `(run_id, item_id)`; `position`, `text`, `checked` |
| `tasks.routine_run_observations` | the run an observation is about; primary key `observation_id`; index on `run_id` |

Every reference to another of these tables, or to an area, a sector, or an observation, is `ON DELETE CASCADE`: only the company's purge deletes them.
