# tasks: integration

**What `app` wires.** `router(pool, file_storage, member_directory, employee_directory, staged_uploads)`, `task_file_precheck(pool, member_directory, employee_directory)` (the uploads in parts of a task's file), `observation_attachment_precheck(pool)` (those of an observation's photos and videos), `sweep_write_idempotency(pool)` (daily, the registers' retry keys older than 7 days), `subscribers(pool, file_storage)` (`CompanyPurged`), the jobs `create_routine_runs(pool, company_directory, request_id)` (every 15 minutes; see `docs/routines.md`) and `send_daily_reports(pool, request_id, member_directory, company_directory)` (daily at 18:00 Brasília; see `docs/daily-report.md`), and `export_company_page` as the `tarefas` source of the data export. The `file_storage` is the one `Arc<dyn FileStorage>` `app` shares with `data_export`.

## Ports

| Port | Methods | `app` implements it with |
|---|---|---|
| `MemberDirectory` | `members(company_id, user_ids)`: which of them are members of the company now; `allowed(company_id, user_ids, permission)`: which of them are its owners or hold the permission; `people(company_id, user_ids)`: each one's `name` (`None` for a purged user, a removed account, and someone who was never a member of the company) and whether he is a member now, members who left included | `party::find_membership`, `party::find_member_contacts`, and, for `people`, `party::find_member_people` |
| `CompanyDirectory` | `name(company_id)`: the company's name, `None` when it is removed, which gets no new runs of routines | `party::find_companies` |

## Gateways

| Gateway | Service | Configuration |
|---|---|---|
| `FileStorage` (the kernel's, feature `storage`) | the platform's private bucket (see `crates/shared_kernel/docs/file-storage.md`) | built by `app` from `S3_*` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `export_company_page(company_id, page)` | the company's files for its data export, in `tarefas/`, in the format of `crates/data_export/docs/contents-and-format.md`; one page, from one reading (`REPEATABLE READ`): every CSV below, then the photos and videos of the observations and the files of the tasks not removed, as one list of stored entries (`ExportEntry::stored`, see `crates/shared_kernel/docs/data-export.md`), in the order of the files' paths. A removal during the build leaves no other file out; the file removed then fails the build as `missing_file`, and the next try reads again; nothing for a company without areas, tasks, or routines; it reads a removed company | `data_export`, through its `CompanyDataSource` port |
| `count_export_rows(company_id)` | how many rows the module counts for before the company's export is built: one for each task, step, comment, observation, and routine run (a run with the text of its items and its responsibles), and one more for each KB it holds | `data_export`, through its `CompanyDataSource` port |
| `find_task_summaries(company_id, ids)` | `Vec<TaskSummary>`: `id`, `number`, and `title` of the company's tasks that exist, whatever their status; the query checks no permission, so its reader decides who sees the title | `procurement`, through its `TaskDirectory` port |
| `find_task_responsibles(company_id, ids)` | `Vec<TaskResponsible>`: each responsible stored on those tasks, a `Member` (`user_id`) or an `Employee` (`partner_id`), as stored: whoever reads it matches an employee to an account by his current record (see The responsible's own tasks in `docs/tasks.md`) | `procurement`, through its `TaskDirectory` port |

**The CSVs.** People are their user ids, joined with `companhia/membros.csv`; each file keeps its ids and the ids it points to. Removed records are included with the date they were removed.

| File | Columns |
|---|---|
| `areas.csv` | id, name, created at, removed at |
| `setores.csv` | id, area id, area, name, what to look at, every how many days, created at, removed at |
| `responsaveis.csv` | record (Setor, Tarefa, Rotina, or Execução da rotina), record id, user id, kind (membro or funcionário), employee (partner) id: the caretakers and responsibles |
| `tarefas.csv` | id, number, title, description, notes, area id, area (both empty without one), sector id, sector, requester id, priority, deadline, status, concluded on, cancel reason, situation and days late (on the export's day), origin (Manual or Observação), origin observation id, created at |
| `passos.csv` | id, task id, task number, position, step, done by, done at, created by, created at |
| `comentarios.csv` | id, task id, task number, comment, author, written at, corrected at |
| `mudancas_de_situacao.csv` | id, task id, task number, status before (empty on the creation), new status, changed by (empty for an integration key), changed at, approximate time (Sim or Não); only since the history exists. A conclusion older than it, kept when the task was reopened, has no status before, nobody in changed by, and Sim: only its day is known, so its time is 23:59:59 of that day (Brasília), or just before the reopening when that came first |
| `observacoes.csv` | id, date, record of (Vistoria, Tarefa, or Rotina), record id (of the run, for Rotina), sector id, area, sector, point, situation, text, author id, created at |
| `fotos_e_videos.csv` | id, observation id, kind (Foto or Vídeo), format, size in bytes, sent by, sent at, removed by, removed at, the file's path in the .zip (empty when removed) |
| `arquivos.csv` | id, task id, task number, kind (Foto, PDF, Word or Excel), name (empty when removed), format, size in bytes, sent by, sent at, removed by, removed at, the file's path in the .zip (empty when removed): `tarefas/arquivos/tarefa-<number>/<n>.<ext>` |
| `rotinas.csv` | id, title, area id, area, sector id, sector, recurrence ("Todo dia", "A cada 3 dias", "Semanal: seg, qui"), start date, items (separated by ` \| `), created at, removed at |
| `execucoes_das_rotinas.csv` | id, routine id, day, title, area id, area, sector id, sector (the run's own, as they were that day), status (Pendente, Não feita, or Feita), concluded by, concluded at, items checked, items not checked |
| `destinatarios_do_relatorio.csv` | user id |

**The photos and videos** go in `tarefas/fotos-e-videos/<aaaa-mm-dd>/<área>/<setor>/<ponto>/<HHmm>-<n>.<ext>`, the inspection sheet's folders: the observation's date; the sector's area (or, without a sector, the task's or routine's area; `sem-area` when the task has none); the sector (`sem-setor` without one); the point (`sem-ponto` without one); the observation's time in Brasília; `n` counting 1, 2, 3... inside the folder, in the order of the observations (`created_at`, `id`) and of their files (`uploaded_at`, `id`); `ext` `jpg`, `png`, `webp`, `mp4`, `mov`, or `webm`. Each name becomes a path segment with its accents removed and every run of other characters turned into one hyphen (`Silos e Armazenagem` → `Silos-e-Armazenagem`; an empty one is `sem-nome`); two names that give the same segment in the same folder, compared without case, are told apart with `-2`, `-3`... in the order of their ids.

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `DailyReportReady` | `SendDailyReportsUseCase`, once per company and day (see `docs/daily-report.md`) | `company_id`, `company_name`, `date: NaiveDate`, `recipient_ids: Vec<Uuid>`, `inspected_by: Vec<String>` (names), `areas: Vec<DailyReportArea>` (`name`, `sectors: Vec<DailyReportSector>`: `name`, `score_tenths: i64` (35 is 3,5), `findings: Vec<DailyReportFinding>`: `point: Option<String>`, `situation: String` (`severe` or `moderate`), `text`, `task: Option<DailyReportTask>` (`number: i64`, `title`, `responsible_names: Vec<String>`, `deadline: Option<NaiveDate>`, `status: String`, as stored)), `not_visited: Vec<String>` (sector names), `routines_not_done: i64`, `overdue_tasks: i64` | `notification` (sends the report) |

The payload holds free texts and names: it lives in the outbox only until delivered.

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `CompanyPurged` | `party` | `PurgeCompanyUseCase`: deletes every object under `tasks/<company_id>/` (`FileStorage::delete_prefix`), then, in one transaction, every row of the company, with one `ActionPerformed` (`tasks.company_purged`) holding only counts; a storage failure returns the error and the outbox tries again (both steps are safe to repeat) |

`UserPurged` and `PartnerPurged` aren't consumed: a purged user's id stays on the records, and his name is answered `null`.

## Audit

Every write records an `ActionPerformed` (`tasks.<entity>.<usecase>`: `area`, `sector`, `task`, `task_step`, `task_comment`, `observation`, `attachment`, `routine`, `routine_run`, `report_settings`, `daily_report`). Personal data (see Audit in `backend/docs/gateways-and-audit.md`):

- `personal_fields`: a task's `/title`, `/description`, `/notes`, and `/cancel_reason`; a step's and a comment's `/text`; an observation's `/text` and `/point`; a sector's `/what_to_look_at`. A free text added later is marked too.
- Not marked: the names of areas and sectors, routines' titles and items (labels, like a scale's name); an attachment's record holds its kind, type, size, SHA-256, observation, and who sent or removed it, never the content, the key, or a file name.
- `subject_ids`: none. Users (requesters, responsibles, authors) aren't subjects, as in `weighing`; a person named in a free text leaves only with the company's purge.

## Tables

| Table | Description |
|---|---|
| `tasks.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
