# tasks: observations and the daily inspection

What someone saw or did, where, and how serious it is: the inspection sheet's rows. An observation is made in a sector's inspection, or recorded on a task or on a routine's run. A finding that needs an action opens a task; each sector gets a score per day; the sectors due and not visited are falta visitar.

## Entities

### Observation

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| date | `NaiveDate` | today when not sent; never after today (`invalid`, "A data não pode ser no futuro."), so a photo taken without signal is recorded later with its own date |
| record_of | `RecordOf` | `Inspection`, `Task(task_id)`, or `RoutineRun(run_id)`; doesn't change after `register` |
| sector_id | `Option<Uuid>` | when not sent, the task's or the run's sector; required for an `Inspection` and on a run (`invalid`, "Escolha o setor."; what waits for the user is in Concluding a run, `docs/routines.md`), optional on a task; a sector of the company not removed when set (`invalid`, "Escolha um setor ativo.") |
| point | `Option<String>` | where in the sector ("telhado", "a Mulk"); up to 200 characters |
| text | `String` | what was seen or done, required ("Descreva o que foi visto."); free text |
| situation | `ObservationSituation` | required (`invalid`, "Escolha a situação.") |
| author_id | `Uuid` | the user who recorded it; an integration key can't record one (403 `forbidden`) |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |

### Value objects

- `ObservationSituation`, stored as `ok` / `done` / `minor` / `moderate` / `severe`:

| Value | pt-BR | Means |
|---|---|---|
| `Ok` | OK | what is good, usually with a photo |
| `Done` | Feito | a task done, not a problem |
| `Minor` | Leve | tidying, weeding |
| `Moderate` | Média | accumulated dirt, breakage, a leak |
| `Severe` | Grave | accident risk, grain loss, a machine stopped |

- `RecordOf`: stored as `record_of` (`inspection` or `task`) and `record_of_id` (`NULL` for `inspection`). One on a run is stored as an `inspection`, with its run in `tasks.routine_run_observations`, and read as `routine_run` everywhere.

## A finding opens a task

`register` and `update` take an optional `action: { title, responsibles | responsible_ids, deadline, priority }` (`responsibles` is `[{ kind, id }]` as in `docs/tasks.md`; sending both is `invalid` on `action.responsibles`), which opens a task in the same transaction:

- Only a Leve, Média, or Grave observation takes one (`invalid` on `action`, "Só uma observação leve, média ou grave abre uma tarefa."). A Grave one must have one, unless it already opened a task (`invalid` on `action`, "Uma observação grave precisa de uma ação.").
- The task: its title is `action.title` (required, `invalid` on `action.title`, "Informe a ação."); its area is the sector's (on a task without a sector, that task's area, or none when it has none); its sector is the observation's; its requester is the author; its responsibles are `action.responsibles` (or the legacy `action.responsible_ids`) or, when neither is sent, the sector's caretakers read-normalized, in order, whose `status` is `active`: members still in the company and employees with a current record, with or without login (a legacy member caretaker now linked to a current employee is stored as that employee); none left is `invalid` on `action.responsibles`, "Escolha pelo menos um responsável." (ADR 0021 Erratum 2); its priority is `action.priority` or Grave → Alta, Média → Média, Leve → Baixa; its deadline is `action.deadline` (optional); its origin is this observation; it gets the company's next number (see `docs/tasks.md`).
- One task per observation: an action on one that already opened a task is `invalid` on `action` ("Esta observação já abriu a tarefa nº {number}.").
- The right to record the observation is enough to open its task; `task:create` isn't needed.
- The link lives on the task's origin only. The observation answers `opened_task` with the task's id, number, title, status, situation, responsibles, and deadline as they are now, embedded even for a reader without `task:read`. Changing the observation's situation later doesn't change the task.

## The sector's score

Per sector and day, from that day's observations in the sector (inspections, tasks, and runs alike): 5 − 0,5 per Leve − 1 per Média − 2 per Grave, never below 1. OK and Feito don't change it. A sector with no observation that day has no score. Answered as a number with one decimal (3.5), shown as "3,5", with no color bands (no green, yellow, or red by range).

## Falta visitar

On a day D, a sector not removed, registered on or before D, is falta visitar when none of its observations is dated from D − `frequency_days` + 1 to D. Every 1 day: any day without an observation. Every 7 days, last observed on 14/10: not on 17/10, yes on 21/10 if still not observed. Any observation in the sector counts as a visit.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | an inspection: owner or `observation:create`; on a task: also a responsible of the task; on a run: also a responsible of the run | see Observation and A finding opens a task; the author is the calling user |
| get | owner, `observation:read`, its author, whoever can get the task it is recorded on, or a responsible of its run | with its attachments (see `docs/attachments.md`); without `observation:read`, a missing id answers 403 `forbidden`, not 404 |
| list | owner or `observation:read`; with `task_id`, whoever can get that task; with `routine_run_id`, also a responsible of that run | filters: `from` and `to` on `date`, `area_id`, `sector_id`, `situation` (repeatable), `author_id`, `task_id`, `routine_run_id`, `record_of`; ordered by `date`, `created_at`, and `id`, descending |
| update | owner or `observation:update` | `date`, `sector_id`, `point`, `text`, `situation`, and `action` (when it hasn't opened a task yet); the author doesn't edit his own without `observation:update` |
| remove / purge | — | not exposed |

Who does the round is a member granted `observation:create` and `observation:read`: he records in every sector and sees the day's report and falta visitar. There is no "inspector" role of its own.

## Routes

`POST /observations` (201; 200 for a retry, see Retries of a register in `docs/tasks.md`), `GET /observations`, `GET /observations/{id}`, `PATCH /observations/{id}`; the photos and videos are nested under them (see `docs/attachments.md`). `POST` takes `date`, `task_id` or `routine_run_id` (both are `invalid` on `routine_run_id`, "Envie a tarefa ou a rotina, não as duas."; neither is an inspection), `sector_id`, `point`, `text`, `situation`, and `action`. An observation answers `{ id, date, record_of: { kind, id }, sector: { id, name, area: { id, name } } | null, point, text, situation, author: { user_id, name, member }, opened_task | null, attachments, created_at }`. A task, run, or sector that doesn't exist in the company answers 404 `not_found`.

## Tables

| Table | Description |
|---|---|
| `tasks.observations` | observations; `record_of` and `record_of_id` with a `CHECK`; indexes `(company_id, date)`, `(sector_id, date)`, and on `record_of_id`; `sector_id` and `point` nullable. The run of one on a run is in `tasks.routine_run_observations` (`docs/routines.md`) |
