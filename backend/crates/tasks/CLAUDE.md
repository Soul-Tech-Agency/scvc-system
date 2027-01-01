# Module: tasks

The company's day-to-day work: tasks given to people (a fazer, em andamento, concluída, cancelada), the standard tasks that repeat (routines, with a checklist), and the daily inspection of the company's sectors (observations with a situation, photos, and videos, each sector's score, what is still to visit, and the day's report, also sent by message). Serves farms and grain merchants. Spec: `docs/product/features/tasks-and-routines.md` (at the repository root).

**Not this module's responsibility:**
- Who the people are and their permissions: `party` (members, through `MemberDirectory`)
- The employee's record (function, admission, termination): `staff` module (#34)
- Sending the day's report: `notification`
- Storing the files' bytes: the kernel's `FileStorage` (see `crates/shared_kernel/docs/file-storage.md`), built by `app`

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/areas-and-sectors.md` | `Area` and `Sector` (caretakers, what to look at, how often), usecases, routes, errors, tables | areas or sectors, or who looks after a sector |
| `docs/tasks.md` | `Task`, its number, status changes, situation and days late, the month's summary, Minhas tarefas, the notice of new and due tasks, the responsible's own tasks, a task's steps, files, comments and timeline, usecases, routes, errors, tables | anything about tasks |
| `docs/observations.md` | `Observation` and its situation, a finding that opens a task, the sector's score, falta visitar, usecases, routes, errors, tables | recording or reading observations, the score, or what is still to visit |
| `docs/attachments.md` | Photos and videos on an observation: `Attachment`, sending, viewing, previews, removal, routes, errors, tables | photos and videos |
| `docs/routines.md` | `Routine`, its recurrence and checklist, `RoutineRun`, how runs are made, Hoje, usecases, routes, errors, tables | routines and their runs |
| `docs/daily-report.md` | The day's report on screen, its recipients, the daily job, and the message's event | the report, its recipients, or its message |
| `docs/integration.md` | What `app` wires, ports, the gateway, the export (`tarefas/`), the company purge, events, the audit's personal data, the inbox | other modules' data or events, the export, the purge, or any usecase that writes an audit record |

## Glossary

| Business term (pt-BR) | Code name |
|---|---|
| Tarefa / número da tarefa | `Task` / `number` |
| Quem pediu / responsáveis | `requester_id` / `responsibles` (`PersonRef`: member or employee; `responsible_ids` still accepted) |
| Prioridade (Alta, Média, Baixa) | `Priority::High` / `Medium` / `Low` |
| Passo | `TaskStep` (`steps`) |
| Comentário / histórico | `TaskComment` / `timeline` (`TaskEvent`) |
| Prazo / concluída em | `deadline` / `concluded_on` |
| Status (A fazer, Em andamento, Concluída, Cancelada) | `TaskStatus::ToDo` / `InProgress` / `Done` / `Canceled` |
| Situação (Em dia, Vence hoje, Atrasada, No prazo, Com atraso) | `TaskSituation::OnSchedule` / `DueToday` / `Overdue` / `OnTime` / `Late` |
| Dias de atraso | `days_late` |
| Minhas tarefas | `list_mine` (`GET /tasks/mine`) |
| Área / setor | `Area` / `Sector` |
| Responsáveis pelo setor | `caretakers` (`caretaker_ids` legacy) |
| O que olhar / de quantos em quantos dias | `what_to_look_at` / `frequency_days` |
| Vistoria, observação | `Observation` |
| Ponto (telhado, a Mulk) | `point` |
| Situação da observação (OK, Feito, Leve, Média, Grave) | `ObservationSituation::Ok` / `Done` / `Minor` / `Moderate` / `Severe` |
| Ação necessária | `action` (opens a `Task`) |
| Nota do setor | the sector's `score` |
| Falta visitar | `not_visited` |
| Relatório do dia | the daily report |
| Rotina / execução da rotina / itens | `Routine` / `RoutineRun` / `ChecklistItem` |
| Hoje | `GET /routine-runs/mine` with `GET /tasks/mine` |
| Foto, vídeo | `Attachment` (`AttachmentKind::Photo` / `Video`) |

## Rules every task here needs

- **Dates:** a deadline, a conclusion, an observation's date, and a run's day are `NaiveDate`s in Brasília time; "today" is the Brasília date of now.
- **Never deleted:** tasks, observations, comments, a task's events, and runs have no `remove` or `purge`; a task is canceled. Areas, sectors, and routines are removed with `remove` (`deleted_at`), and the records that name them keep showing their names. Only the company purge erases the module's data (see `docs/integration.md`). Photos, videos, a task's files and its steps are the exception: removed for good (see `docs/attachments.md` and `docs/tasks.md`).
- **People:** a requester, responsible, caretaker, or report recipient is a member of the company, checked through `MemberDirectory` when set (`invalid`, "Escolha um membro da companhia."). On an update only the newly added people are checked; the requester isn't checked when he is the caller. A finding's default responsibles are the sector's active caretakers (members still in, current employees with or without login), read-normalized (see `docs/observations.md`). One who leaves stays on the records, answered with `member: false`, and the screens show "{nome} (não é mais membro)"; a purged user's name is `null`. The screens pick people from `party`'s names-only list (`GET /member-names`, any member; see `crates/party/docs/companies-and-members.md`), never from `GET /members`, which needs `member:read`.
- **The responsible's own work:** the responsible of a task, or of a routine's run, sees it and moves it without the module's permissions (see `docs/tasks.md` and `docs/routines.md`). The requester of a task he can open renames, reorders, and removes its steps (see Steps in `docs/tasks.md`). These are the module's only rights that come from being someone, not from a permission; `procurement` gives the task's responsible another, on the purchase requests of the task (see `docs/tasks.md`).
- **Text fields:** titles, names, points, and checklist items are trimmed, required where the topic file says so, without control characters, and at most 200 characters; free texts (description, notes, comments, what was seen, what to look at, the cancel reason) are trimmed, at most 10,000 characters (2,000 for a comment), and refuse control characters other than line breaks. Both limits are technical guards the user accepted. Errors are `invalid` on the field.
- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`; an update that changes nothing writes nothing.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
sector:create  sector:update  sector:delete
task:create    task:read      task:update
observation:create  observation:read  observation:update
routine:create routine:read   routine:update  routine:delete
```

- `sector:*` covers areas too. Reading areas and sectors needs no permission, but only a logged member reads them (every screen of the module picks them); an integration key answers 403 `forbidden`.
- `task:update` also cancels and reopens; there is no `task:delete`.
- **Owner only:** the daily report's recipients.
- `COMPANY_KINDS`: `Farm`, `GrainMerchant`.

## Pending (do not implement until defined)

1. **Employees without access as responsibles:** ~~not now~~ **decided 2026-11-07 (#77, user "todas a" Q-1..Q-5):** current employees without login may be responsibles of tasks and routines and sector caretakers. Rules: spec `docs/product/features/tasks-employees.md` (AC-1 to AC-15); design: ADR 0021 (accepted, build/arch-tasks-employees 3ce5fec3, with Deltas 1 to 3: DBA conditions C1–C4 and the QA Security E2 conditions are binding). Implement per ADR 0021 slices (slice 1, tasks, is built; slice 2, per Erratum 2: sector caretakers, the finding default and routines are built). "Quem pediu" and observation authors stay members.
2. **Messages to a responsible** (outside the system; inside it, see The notice in `docs/tasks.md`) when a task is given to him or becomes overdue: decided "not now"; revisit after a month of use.
