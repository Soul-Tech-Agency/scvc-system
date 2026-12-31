# tasks: tasks

What someone must do, for whom, by when: the company's Tarefas sheet. A task is never deleted, only canceled; its situation (Em dia, Atrasada...) and days late are computed from its deadline, and the month's summary counts them per responsible and per area.

## Entities

### Task

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| number | `i64` | the company's next number on `register`, from 1; never reused, never changed (see Number) |
| title | `String` | required ("Informe a tarefa."); a free text of up to 200 characters |
| description | `Option<String>` | free text |
| notes | `Option<String>` | free text (the sheet's "Observações") |
| area_id | `Option<Uuid>` | none is "Sem área"; an area of the company not removed when set (`invalid`, "Escolha uma área ativa."); `register` still requires it, and `update` never clears it (`null` is `invalid`): ADR 0054 D7; changing it needs a sector of the new area, or `sector_id: null`, in the same update |
| sector_id | `Option<Uuid>` | a sector of that area (so none without an area), not removed when set (`invalid`, "Escolha um setor ativo desta área.") |
| requester_id | `Uuid` | who asked: a member; by default the calling user; a caller that isn't a user must send it |
| responsibles | `Vec<{ kind: member\|employee, id }>` | 1 to 10 current members or current employees (an employee is checked through `EmployeeDirectory.current`, never trusted from the request; `invalid` on `responsibles`, "Escolha um membro ou um funcionário atual da companhia."); a member linked to the current record of an employee is stored as that employee. `responsible_ids` (user ids) is still accepted as member references; sending both is `invalid` on `responsibles`. |
| responsible_ids | `Vec<Uuid>` | legacy form of the above: 1 to 10 members; repeated ids collapse silently, keeping the order sent; a list over 100 entries is refused before any comparison (`invalid`, "Escolha pelo menos um responsável."; above 10, "Escolha no máximo 10 responsáveis.") |
| priority | `Priority` | `Medium` when not sent |
| deadline | `Option<NaiveDate>` | optional; any date (a past one makes the task Atrasada at once) |
| status | `TaskStatus` | `ToDo` on `register`; changes only through `change_status` |
| concluded_on | `Option<NaiveDate>` | only while `Done` |
| cancel_reason | `Option<String>` | only while `Canceled`; free text |
| origin | `TaskOrigin` | `Manual`, or `Observation(observation_id)` when a finding opened it (see `docs/observations.md`) |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new`; its Brasília date counts for Criadas no mês |

**Invariants:** `concluded_on` is set if and only if the status is `Done`, and never after today; `cancel_reason` is set if and only if the status is `Canceled`.

### Value objects

- `TaskStatus`: `ToDo` (A fazer), `InProgress` (Em andamento), `Done` (Concluída), `Canceled` (Cancelada). Stored as `to_do` / `in_progress` / `done` / `canceled`.
- `Priority`: `High` (Alta), `Medium` (Média), `Low` (Baixa). Stored as `high` / `medium` / `low`.
- `TaskOrigin`: stored as `origin` (`manual` or `observation`) and `origin_id` (the observation; `NULL` for `manual`).
- `TaskSituation`: computed on every read, never stored: `OnSchedule` (Em dia), `DueToday` (Vence hoje), `Overdue` (Atrasada), `OnTime` (No prazo), `Late` (Com atraso); answered as `on_schedule` / `due_today` / `overdue` / `on_time` / `late`, or `null`.

## Number

Each company has its own sequence (`tasks.task_sequences`), taken in `register`'s transaction: the row is locked and incremented, the task inserted, and its audit enqueued in that one transaction, so simultaneous registers all succeed with consecutive numbers (no retry); the unique `(company_id, number)` stays as the safety net. A task a finding opens takes its number the same way, in the observation's transaction. The first task is 1, and a canceled task keeps its number. A company starts at 1: the sheets' tasks are typed again, not imported.

## Status changes

`change_status` (`POST /tasks/{id}/status`, `{ status, concluded_on, reason }`):

| From | To | Who | Effect |
|---|---|---|---|
| A fazer | Em andamento, and back | owner, `task:update`, or a responsible | |
| A fazer, Em andamento | Concluída | owner, `task:update`, or a responsible | `concluded_on` is the one sent or today; a future date is `invalid` on `concluded_on` ("A data de conclusão não pode ser no futuro.") |
| A fazer, Em andamento | Cancelada | owner or `task:update` | `reason` required (`invalid`, "Informe o motivo do cancelamento.") |
| Concluída, Cancelada | A fazer, Em andamento (reopen) | owner or `task:update` | clears `concluded_on` and `cancel_reason` |
| Concluída | Cancelada | — | `task_concluded`: reopen it first |
| Cancelada | Concluída | — | `invalid` on `status`: reopen it first (the screen never offers Concluir on a Cancelada task) |

- The same status changes nothing and records nothing. A `concluded_on` or `reason` sent for another status is `invalid` on that field.
- To fix a conclusion's date, reopen the task and conclude it again.

## Situation and days late

Computed with today in Brasília time:

| Status | When | Situation | Days late |
|---|---|---|---|
| A fazer, Em andamento | deadline after today | Em dia | — |
| A fazer, Em andamento | deadline today | Vence hoje | 0 |
| A fazer, Em andamento | deadline before today | Atrasada | today − deadline |
| Concluída | `concluded_on` ≤ deadline | No prazo | — |
| Concluída | `concluded_on` > deadline | Com atraso | `concluded_on` − deadline |
| Cancelada, or no deadline | — | none | — |

The current deadline counts: changing it is `task:update`'s, and the audit keeps every change.

## The month's summary

`GET /tasks/summary?month=2026-10` (the current month by default; `month` is exactly four digits, a hyphen, and two digits, with no sign or spaces, else `invalid` on `month`), for the whole company, per responsible, and per area (removed areas and members who left included, while they have tasks in the figures; the tasks without an area on a last line, with `id` and `name` `null`):

| Figure | Counts |
|---|---|
| Abertas | tasks A fazer or Em andamento now |
| Atrasadas | open tasks Atrasada now |
| Vencem hoje | open tasks Vence hoje now |
| Criadas no mês | tasks whose `created_at` falls in the month (Brasília) |
| Concluídas no mês | tasks Concluída whose `concluded_on` falls in the month |
| % no prazo | of the Concluídas no mês with a deadline, the share No prazo, as a whole percent rounded half up; `null` when there are none |

The first three are always as of now, whatever the month. A task with several responsibles counts once in each one's line and once in the company's total.

## Minhas tarefas

`GET /tasks/mine`: the caller's open tasks (he is among the responsibles: as a member, or as the employee whose current record is linked to his account), by `deadline` ascending with no deadline last (so Atrasada, then Vence hoje, then Em dia), then Alta before Média before Baixa, then `number`.

## The notice

What is new or due for the caller, computed on every read and never sent (ADR 0054 D8).

- A task is **new** ("Nova") to a responsible when someone else, or an integration key, gave it to him, it is open, and he hasn't opened it. One he gave himself, and every one from before migration `20261228120200`, never is.
- `GET /tasks/mine/notice` → `{ new, due_today, overdue, total }` over his open tasks; `total` counts each task once. A task leaves `due_today` and `overdue` when it is concluded, canceled, or gets another deadline.
- `POST /tasks/{id}/seen` marks his own row, only the first time: repeating it writes and audits nothing (`tasks.task.seen`), and the task's `version` doesn't change. Reading a task never marks it. Who can open the task without being responsible gets 204 and nothing changes. Through the assistant it needs `task:update` in the connection's scope.
- Both are only for a logged-in person: an integration key gets 403. For an employee without login nobody is told, and his row gets no `assigned_at`: a login he gets later doesn't show the older tasks as new (proposed default, 2026-12-27).
- **Saving a task** never rewrites the responsibles who stay: who left is deleted, who came is inserted as assigned now, and a member who is now an employee keeps his row, changed in place. Who is removed and added again is told again (proposed default, 2026-12-27).
- `seen_at` is never answered to others nor exported: a task answers only `is_new`, for the caller.

## The responsible's own tasks

- A responsible sees his tasks (`get`, and `list_mine`) and changes their status as in Status changes, without `task:read` or `task:update`; he also adds observations to them (see `docs/observations.md`).
- He also adds and ticks the steps of his tasks (see Steps).
- Everything else needs the permissions: `task:read` sees every task; `task:update` changes the title, description, notes, area, sector, requester, responsibles, priority, and deadline, cancels, and reopens.
- On his task's purchase requests a responsible also sees the prices, adds and corrects quotes, and marks one, without the purchase permissions: `procurement` grants it (see The task's responsible in `crates/procurement/docs/requests-and-quotes.md`). So naming someone a responsible opens the prices of that task to him.
- A member without `task:read` who asks for a task he isn't responsible for gets 403 `forbidden`, also for an id that doesn't exist, so the answer reveals nothing.

## Retries of a register

`POST /tasks`, `POST /observations` and `POST /routines` take an optional `Idempotency-Key` (`crates/shared_kernel/docs/register-retries.md`), kept in `tasks.write_idempotency` for 7 days. The same key and body again answer 200 with the record as it is now, and save nothing: no second number, event, audit record, or task opened by a finding. The permission is checked before the key.

- **A step** (`POST /tasks/{id}/steps`) sent again answers 200 with the task's steps as they are now; removed since, 422 `idempotency_record_removed`. A step refused at the limit keeps no key.
- **A task** changed since is answered only to who can open it; to anyone else the key answers 422 `idempotency_key_reused`.
- **An observation** is always answered to its author, who is who sent the key.
- **A routine** changed since is answered only to who has `routine:read`; removed since, 422 `idempotency_record_removed`.

## Steps

A task has an ordered list of steps (`TaskStep`, ADR 0054 D6): what is left to do, each one done or not. They have their own routes, take part in nothing else of the task, and don't change its `version`.

- A step has a `text` (required, "Informe o passo.", up to 200 characters, one line), its place, and, when done, who did it and when. A task has at most 50 (`task_step_limit`), counted under a lock on the task's row.
- **Read:** whoever can open the task, or `task:update`: as in a status change, with it the task only has to exist in the company. Only a logged-in person: an integration key gets 403.
- **Add and tick** (`done`): a responsible, or `task:update`. Ticking a step already done keeps who did it first; unticking forgets him.
- **Rename, reorder, and remove** (`text`, `position`, `DELETE`): `task:update`, or the requester while he can open the task. A `PATCH` is checked by each field it sends. A step is removed for good; the audit keeps its text.
- A new step goes last. `position` counts from 1 (`invalid` below it); past the end is the last place.
- **What the screen saw** (optional): `seen_text` with `text`, and `seen_position` and `seen_neighbour_id` (the step it changes places with) with `position`. When they are no longer so, the change answers 409 `conflict` and writes nothing; a `text` that is already the step's is no conflict. The order is checked, and the places the audit keeps are read, under the lock on the task's row.
- Steps don't depend on the task's status, and never keep it from being concluded: the screen warns how many are left.
- Through the assistant, a right that comes from being the responsible or the requester also needs `task:update` in the connection's scope.

## Files

A task has up to 20 files (`TaskFile`; ADR 0054 D5): photos (JPG, PNG, WEBP, 10 MB), PDF, Word (DOCX) and Excel (XLSX), 20 MB each, told by their content; a file with macros, DOC and XLS are refused.

- **Sending:** a responsible or `task:update`, on a task with any status, only as a logged-in person: an integration key and the assistant get 403. The file goes in parts (purpose `tasks_task_file`, target `{ task_id }`), then `POST /tasks/{id}/files` with `{ upload_id, file_name? }` attaches it: 201, or 200 with the file already there when the task has the same bytes. The 21st answers 422 `task_file_limit`.
- **Seeing:** whoever opens the task, as in the steps; an integration key gets 403. A photo opens in place and has a preview; the others are only downloaded, named `tarefa-<number>.<ext>`. No answer is kept by the browser (`no-store`), so a link stops with the right to open the task.
- **Removing:** who sent it, while he can open the task, or `task:update`. The row stays without the name, the timeline says who removed it, and no route serves the file any more. The stored file and a photo's preview are deleted right after that is saved.
- **The file's name** is personal data in the audit, and never in a key, a header or a log. There is no other retention: a file stays until it is removed or the company is purged.
- **Known limit, objects left behind:** the stored file is written before its row and deleted after the removal is saved, so a crash in between, or a storage that fails the delete, leaves an object no route serves. Only the company's purge deletes it; there is no sweep.
  - **What can be left**, under `tasks/<company_id>/`: from a sending, `<id>.preview` alone (a photo's preview is stored first) or `<id>` with or without it, with no row; from a removal, the same keys, with a row whose `removed_at` is set. A failed delete is logged at `warn` ("could not delete the object of a task's file", with the file's id); a crash logs nothing. Photos and videos of observations share the folder and the same limit (`docs/attachments.md`).
  - **How to find them:** list the keys of `tasks/<company_id>/`, take the id before `.preview`, and keep those that are neither in `tasks.task_files` nor in `tasks.attachments` with `removed_at` null. Both tables must be read, or the evidence of an observation would look like a leftover. An object younger than a day is left out, because its row may still be on its way. `FileStorage` can't list keys nor tell an object's age today, so a sweep needs that first.

## Comments and timeline

A task has comments (`TaskComment`) and one timeline, which joins them with its observations, its files (sent, removed) and its changes of status (ADR 0054 D6).

- **A comment** has only a `text` (required, up to 2,000 characters, line breaks kept), its author and its time; no situation is asked. A responsible or `task:update` writes it, on a task with any status. Only a logged-in person: an integration key gets 403.
- **Only its author corrects it**, while he can still open the task, with no permission needed; it then has `edited_at`. The same text isn't a correction and writes nothing. Nobody removes a comment, not even the owner. `seen_text` (optional) is the text the screen showed: another one now answers 409 `conflict`, unless it is already the text sent (the correction sent again after a lost answer). The audit keeps both texts.
- **A comment sent again** with the same `Idempotency-Key` answers 200 with the one the first request saved (see `crates/shared_kernel/docs/register-retries.md`; `tasks.write_idempotency`).
- **An event** (`TaskEvent`) is written in the transaction that inserts a task, also the one a finding opens, or changes its status; it is never changed or removed. An integration key's has no `changed_by`, answered as `integration: true`.
- **Reading a comment alone:** a person who can open the task or has `task:update`, as in the steps, or an integration key with `task:read`.
- **Reading the timeline:** whoever gets the task, an integration key with `task:read` too. Newest first, by time, then kind, then id. Not the pages of the rest of the API, because entries arrive on top while someone reads: `limit` (30, at most 100) and `after`, with the `next_cursor` of the page before; another value is 400 `bad_request`.
- An observation enters at its `created_at`, with its situation, its photos and videos not removed, and only the number of the task it opened: the title and the people of another task aren't in it. The people are answered as responsibles are, so an employee stays hidden from the assistant.
- A file enters with its kind and its name; the assistant gets `file.name` always `null`, because the files are closed to it.
- **Before the events existed:** the creation shows from `created_at` with no author, because only the requester was kept. A conclusion with no event shows its date only, with no author, placed at the end of that day in Brasília. When such a task leaves Concluída, the same transaction writes that conclusion as an event from `done` to `done`, with nobody, because its date is cleared there. The other old changes aren't shown.
- Purchases and quotes aren't in it: the task's Cotações has their state.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `task:create` | see Task |
| get | owner, `task:read`, or a responsible | |
| list | owner or `task:read` | filters: `status` (repeatable), `situation`, `area_id`, `without_area=true`, `sector_id`, `responsible_id`, `requester_id`, `priority`, `former_responsible=true` (a responsible no longer a member), `from` and `to` on the created date, `search` (the number or the title); ordered by `number` descending |
| list_mine | any member of the company | see Minhas tarefas |
| notice, seen | any member of the company; `seen` on a task he can open | see The notice |
| update | owner or `task:update` | every field but `number`, `status`, `concluded_on`, `cancel_reason`, and `origin` |
| change_status | see Status changes | |
| summary | owner or `task:read` | see The month's summary |
| comment: register, get, update; timeline | see Comments and timeline | a comment alone is `{ id, at, author, text, edited_at, editable }` |
| step: list, register, update, remove | see Steps | each one answers every step of the task, in order |
| remove / purge | — | not exposed: a task is canceled, never deleted |

## Routes

`POST /tasks` (201; 200 for a retry, see Retries of a register), `GET /tasks`, `GET /tasks/mine`, `GET /tasks/mine/notice`, `GET /tasks/summary`, `GET /tasks/{id}`, `PATCH /tasks/{id}`, `POST /tasks/{id}/status`, `POST /tasks/{id}/seen` (204), `GET` and `POST /tasks/{id}/steps` (201; 200 for a retry), `PATCH` and `DELETE /tasks/{id}/steps/{step_id}`, `GET /tasks/{id}/timeline`, `POST /tasks/{id}/comments` (201), `GET` and `PATCH /tasks/{id}/comments/{comment_id}`, `GET` and `POST /tasks/{id}/files` (201), `GET` and `DELETE /tasks/{id}/files/{file_id}` (204), `GET /tasks/{id}/files/{file_id}/preview`. An entry of the timeline is `{ kind: comment|observation|status|created|concluded|file_added|file_removed, id, at, author (as a responsible) | null, integration, comment: { text, edited_at, editable } | null, observation: { date, sector, point, text, situation, attachments: [{ id, kind }], opened_task: { id, number } | null } | null, status: { from, to } | null, concluded_on }`. Every step route answers the task's whole list, `[{ id, text, position, done, done_by (as a responsible) | null, done_at, created_at }]`. A task answers `{ id, number, title, description, notes, area: { id, name } | null, sector: { id, name } | null, requester: { user_id, name, member }, responsibles: [{ kind, id, user_id (null for an employee), name, member, access, status: active|terminated|removed }], caller_is_responsible, is_new, priority, deadline, status, concluded_on, cancel_reason, situation, days_late, origin: { kind, observation_id }, created_at }`. The observations recorded on it come from `GET /observations?task_id=`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `task_concluded` | 422 | Uma tarefa concluída não pode ser cancelada. Reabra a tarefa antes. | `change_status` from Concluída to Cancelada |
| `task_step_limit` | 422 | A tarefa pode ter no máximo 50 passos. | the 51st step |

A task, a step or a comment changed at the same time (its `version`) answers the kernel's 409 `conflict`.

## Tables

| Table | Description |
|---|---|
| `tasks.tasks` | tasks; unique `(company_id, number)`; index `(company_id, status)` and on `deadline`; `origin` and `origin_id` with a `CHECK`, and a unique `origin_id` among `observation` ones; `CHECK`s tying `concluded_on` and `cancel_reason` to the status; `area_id` `NULL` without an area (migration `20261228120200`; its down refuses while a task has none: fix forward) |
| `tasks.task_responsibles` | `user_id` or `partner_id` (exactly one, `CHECK num_nonnulls = 1`), `position`; unique `(task_id, user_id)` (not partial: it serves every lookup by `task_id`), partial unique `(task_id, partner_id)`, index on `user_id`, partial index on `partner_id` (migration `20261108200000`; its down refuses while an employee row exists: fix forward); `assigned_at`, `assigned_by` (`NULL` for an integration key) and `seen_at`, see The notice |
| `tasks.task_files` | the files of a task, the removed ones without their name; indexes `(task_id, uploaded_at, id)`, `(task_id, removed_at, id)` of the removed, and on `company_id` |
| `tasks.write_idempotency` | the `Idempotency-Key` of each task, observation, comment and step that sent one, kept 7 days |
| `tasks.task_comments` | the comments of a task; indexes `(task_id, created_at, id)` and on `company_id` |
| `tasks.task_events` | the creation (`from_status` `NULL`) and the changes of status of a task, only inserted; indexes `(task_id, changed_at, id)` and on `company_id` |
| `tasks.task_steps` | the steps of a task; index `(task_id, position)` and on `company_id`; `done_by` and `done_at` set together (`CHECK`) |
| `tasks.task_sequences` | `company_id` (primary key) and its last number |

## Employees as responsibles (ADR 0021, slice 1)

- `GET /tasks/people` → `{ data: [{ kind, id, name, access }] }` ordered by name, `search` optional: the members (minus those linked to a current employee) and every current employee. Any member of the company reads it; an integration key gets 403. The key set is exactly `kind`, `id`, `name`, `access`.
- `GET /tasks?responsible_kind=employee&responsible_id=<partner>`; `responsible_id` alone is a user id and also matches the employee linked to that user. An id of another company answers an empty list.
- The caller is a responsible when the task holds him as a member, or holds the employee whose **current** record is linked to his account (status changes, get, observations, Minhas tarefas). Terminated or unlinked employees give no rights.
- The summary has one line per person (`kind`, `id`, `user_id`, `name`, `member`, `access`, `status`, `figures`); a legacy member row for a user later linked to an employee counts once, under the employee.
- Export `tarefas/responsaveis.csv` adds `Tipo` (`membro`/`funcionário`) and `Id do funcionário`.
- MCP (non-`full` scope): every `kind = employee` object in a `tasks_*` body becomes `{ kind: "employee", hidden: true }`; summary lines keep their counts and go last; `GET /tasks/people` drops employees.
