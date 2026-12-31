# Tasks, routines, and daily inspections (tarefas, rotinas e vistorias)

**Status:** ready; slices 1 to 4 built, with the day's report on screen (AC-18); the phone's page "Vistoria de hoje" is designed and has no page yet; slice 5 (the report by message) not started · **Backlog:** #35 (employees 2 of 3) · **Modules:** a new module `tasks`; `party` (members and the company's name through ports, with no new query; a names-only member list for the pickers, `GET /member-names`); `data_export` (the `tarefas/` folder); `app` (wiring, port adapters, two jobs); the kernel's file storage ([file-storage](file-storage.md), #33) for slice 3; `notification` and `shared_kernel` (the report's message and its event) for slice 5 · **Company kinds:** `Farm`, `GrainMerchant`

Rules: [tasks](../../../backend/crates/tasks/CLAUDE.md) and its topic files: [areas and sectors](../../../backend/crates/tasks/docs/areas-and-sectors.md), [tasks](../../../backend/crates/tasks/docs/tasks.md), [observations](../../../backend/crates/tasks/docs/observations.md), [photos and videos](../../../backend/crates/tasks/docs/attachments.md), [routines](../../../backend/crates/tasks/docs/routines.md), [the day's report](../../../backend/crates/tasks/docs/daily-report.md), [integration](../../../backend/crates/tasks/docs/integration.md); [kernel, File storage](../../../backend/crates/shared_kernel/docs/file-storage.md); [notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates); [data_export, Contents](../../../backend/crates/data_export/docs/contents-and-format.md#contents); [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog); [app, Jobs](../../../backend/app/docs/jobs.md).

## Problem

The user wants task management in the system and, for inspections: "the focus is the standard tasks that must be done every day, and the ones done because they were needed; it must be possible to send observations, photos, videos, etc." (translated). Employees use it on their phones.

Today it lives in two spreadsheets and a photo folder:

| Sheet | What it holds | What hurts |
|---|---|---|
| Tarefas (one per company; imported from Trello) | number, date, task, area, who asked, responsibles, priority, deadline, status, concluded on, an automatic situation and days late, notes; never deleted, only canceled; a monthly summary per responsible and per area. Open today: 5 at the farm (4 A fazer, 1 Em andamento; 52 concluded) and 1 at the cerealista ("Construção do canil") | employees can't update it from the field; the responsible learns of a task by WhatsApp; the summary depends on formulas someone keeps |
| Vistoria diária | sectors in groups, each with up to 3 caretakers, what to look at, and how often; a daily round; each observation with date, sector, point, what was seen, situation (OK, FEITO, LEVE, MÉDIA, GRAVE), action, responsible, deadline, status, and a photo link; a sector score; "falta visitar"; a report per day sent to Magno Antonio or the team | photos live in a folder (day > group > sector > point) linked by hand; the score and the report are assembled by hand; an action found in the round isn't followed like a task |

## Goals

- Retire the Tarefas sheet: every task, its situation, and the month's summary in the system, for both companies.
- Retire the inspection sheet and the photo folder: the round recorded on the phone, each photo on its observation, the score, falta visitar, and the day's report computed and sent.
- Each employee sees and moves his own tasks and routines on his phone.
- A Grave finding always becomes a task with a responsible.

How we'll know, 60 days after slice 2: the sheets are no longer updated; a round is recorded on at least 5 days a week; every Grave finding has a task; the month's % no prazo is read in the system.

## Decisions

| # | Topic | Decision | Where |
|---|---|---|---|
| 1 | Areas and groups | one list per company, "Áreas", for tasks and as the sectors' groups; the screen offers the sheets' names to start; `tasks` owns the sectors and who looks after each, so #34's employee record shouldn't keep another list (its spec's Q4 recommends the same) | [areas and sectors](../../../backend/crates/tasks/docs/areas-and-sectors.md) |
| 2 | Who can be responsible, requester, caretaker | responsibles of tasks and routines, and sector caretakers: members **and current employees without login** (user, 2026-11-07, #77); "Quem pediu" is a member, by default whoever registers | [tasks-employees](tasks-employees.md) (amends AC-2, AC-8, AC-12, AC-13, AC-17, AC-25, AC-30 here); [ADR 0021](../../adr/0021-tasks-employee-responsibles.md) |
| 3 | What an employee sees | the responsible sees his own tasks and runs, moves their status, and adds observations, without permissions; the permissions cover everyone else's and the editing, canceling, and reopening | [The responsible's own tasks](../../../backend/crates/tasks/docs/tasks.md#the-responsibles-own-tasks) |
| 4 | The situation | the sheet's reading (table in [Situation and days late](../../../backend/crates/tasks/docs/tasks.md#situation-and-days-late)); the deadline is optional; the current deadline counts | tasks |
| 5 | Defaults | cancel needs a reason; Concluída or Cancelada reopens with `task:update`; "Concluída em" today by default, earlier allowed, never future; 200 / 2,000 characters | [Status changes](../../../backend/crates/tasks/docs/tasks.md#status-changes), [Text fields](../../../backend/crates/tasks/CLAUDE.md#rules-every-task-here-needs) |
| 6 | Score and falta visitar | per sector and day from that day's observations; falta visitar by each sector's frequency; any observation in the sector is a visit | [observations](../../../backend/crates/tasks/docs/observations.md) |
| 7 | A finding and its task | a Grave must open a task, Leve and Média may; priority from the situation; the sector's caretakers by default | [A finding opens a task](../../../backend/crates/tasks/docs/observations.md#a-finding-opens-a-task) |
| 8 | Order | tasks → inspections → photos and videos → routines → the report by message | Slices |
| 9 | Routines | runs apart from the numbered tasks; yes/no checklist items; a run not done stays "Não feita" | [routines](../../../backend/crates/tasks/docs/routines.md) |
| 10 | The report by message | an owner picks the recipients; daily at 18:00 Brasília; sent also on a day with nothing recorded; by e-mail and WhatsApp, text only | [the day's report](../../../backend/crates/tasks/docs/daily-report.md), [notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates) |
| 11 | Signal | there is signal in the sectors: online only; a photo taken offline is attached later from the gallery, with the observation's date | Out of scope |
| 12 | The current sheets | start fresh: the 6 open tasks are typed again; numbers start at 1 | [Number](../../../backend/crates/tasks/docs/tasks.md#number) |
| 13 | Messages to a responsible | not now; revisit after a month of use | [tasks, Pending 2](../../../backend/crates/tasks/CLAUDE.md#pending-do-not-implement-until-defined) |
| 14 | Screens | employees' screens are phone-first (Minhas tarefas, a task, a new observation, the day's round, Hoje); the rest (lists, summary, setup, the report) stays desktop-first | frontend |
| T1 | People pickers | `party` offers a names-only list of members (`user_id`, `name`) to any member, so picking a responsible or caretaker doesn't need `member:read` (which shows e-mails and phones) | [party, Usecases (Member)](../../../backend/crates/party/docs/companies-and-members.md#usecases), [tasks, Rules every task here needs](../../../backend/crates/tasks/CLAUDE.md#rules-every-task-here-needs) |
| T2 | The inspector | a member granted `observation:create` and `observation:read`; no role of its own | [observations, Usecases](../../../backend/crates/tasks/docs/observations.md#usecases) |
| T3 | "Tudo certo" in one tap | not now | Out of scope |
| T4 | The score's colors | none: the score is a number, without color bands | [The sector's score](../../../backend/crates/tasks/docs/observations.md#the-sectors-score) |
| T5 | Editing an observation | needs `observation:update`, also for its author | [observations, Usecases](../../../backend/crates/tasks/docs/observations.md#usecases) |
| T9 | Hoje | `GET /routine-runs/mine` answers today's runs only; past runs not done are reached with `routine:read` | [routines, Usecases](../../../backend/crates/tasks/docs/routines.md#usecases) |

Refinements made while writing the module's docs (no new business rule): reading areas and sectors needs no permission (every screen picks them), so there is no `sector:read`; recording an observation is enough to open its task (no `task:create`); a report recipient must be an owner or hold `observation:read`, since the message carries the observations.

## Slices

| Slice | Delivers | Needs |
|---|---|---|
| 1 | Areas; tasks (register, edit, status, cancel, reopen), the situation and days late, lists with filters, Minhas tarefas on the phone, the month's summary; the export and the purge | #0 only |
| 2 | Sectors; observations; the score; falta visitar; the day's report on screen; a finding opens a task | slice 1 |
| 3 | Photos and videos on observations; in the report; in the export by day > area > sector > point | slice 2, #33's shared changes |
| 4 | Routines with a checklist; Hoje; runs done or not in the report | slice 1 (2 for sectors) |
| 5 | The day's report by WhatsApp and e-mail | slice 2 (4 for the routines' line), #3 |

## User stories

**Owner or manager (Magno Antonio)**
- As a manager, I want to give a task to one or more people with a priority and a deadline, so that everyone knows who does what by when.
- As a manager, I want to see what is overdue and due today, and the month's summary per person and per area, so that I follow up without a spreadsheet.
- As a manager, I want the day's inspection report, by sector, with its score and what wasn't visited, on screen and by message, so that I know the state of the farm without walking it.
- As an owner, I want to set up areas, sectors, and their caretakers, so that the round and the tasks follow how the company is organized.

**Employee on the phone**
- As an employee, I want to see my tasks in order of urgency and mark them started or done, so that I don't depend on a WhatsApp message.
- As an employee, I want to see the routines I must do today and check them off, so that the daily standard work isn't forgotten.
- As an employee, I want to record what I saw or did with photos and videos, so that my work has evidence.

**Who does the round**
- As the inspector, I want to go sector by sector recording observations with a point, a situation, and photos, so that the round takes the time of the walk and nothing more.
- As the inspector, I want to see which sectors are still to visit today, so that none is skipped.
- As the inspector, I want a finding to become a task with a responsible and a deadline, so that it gets fixed.

**Office clerk**
- As a clerk, I want to register requests that arrive by phone or WhatsApp as tasks, and cancel them instead of deleting, so that the history stays whole.

## Acceptance criteria

Today is 17/10/2026 in the examples.

**Slice 1: tasks**

- **AC-1** Given the cerealista with the area "Silos e Armazenagem", when Ana (`task:create`) registers "Trocar lâmpada da moega" with responsibles João and Pedro, priority Alta, deadline 20/10/2026, then it gets number 1 (the company's first), status A fazer, requester Ana, and shows in João's and Pedro's Minhas tarefas ([Task](../../../backend/crates/tasks/docs/tasks.md#task), [Number](../../../backend/crates/tasks/docs/tasks.md#number)).
- **AC-2** Given a task without a title, then 422 `invalid` on `title` ("Informe a tarefa."); without responsibles, on `responsible_ids` ("Escolha pelo menos um responsável."); a responsible who isn't a member, "Escolha um membro da companhia."; a removed area, on `area_id` ("Escolha uma área ativa.") ([Task](../../../backend/crates/tasks/docs/tasks.md#task)).
- **AC-3** Given open tasks with deadlines 18/10, 17/10, and 15/10, then their situations are "Em dia", "Vence hoje", and "Atrasada" with 2 dias de atraso; given tasks concluded on 15/10 and 16/10 with deadline 15/10, "No prazo" and "Com atraso" with 1 dia; a canceled task and one without a deadline have none. At 22:30 on 17/10 in Brasília, a deadline of 17/10 is still "Vence hoje" ([Situation and days late](../../../backend/crates/tasks/docs/tasks.md#situation-and-days-late)).
- **AC-4** Given an open task, when João concludes it without a date, then "Concluída em" is 17/10/2026; with 16/10, it is 16/10; with 18/10, 422 on `concluded_on` ("A data de conclusão não pode ser no futuro.") ([Status changes](../../../backend/crates/tasks/docs/tasks.md#status-changes)).
- **AC-5** Given any task, then no route deletes it. A member with `task:update` cancels an open one only with a reason ("Informe o motivo do cancelamento."); it leaves the open counts and the % no prazo; he can reopen it, and reopening a Concluída clears "Concluída em"; canceling a Concluída gets 422 `task_concluded` ([Status changes](../../../backend/crates/tasks/docs/tasks.md#status-changes)).
- **AC-6** Given October 2026 with 10 tasks created and 8 concluded in October, 6 of them with a deadline (5 No prazo, 1 Com atraso), then the summary shows Criadas no mês 10, Concluídas no mês 8, % no prazo 83%; a task of João and Pedro counts once in each one's line and once in the total ([The month's summary](../../../backend/crates/tasks/docs/tasks.md#the-months-summary)).
- **AC-7** Given João, a `Restricted` member without any `task:*` permission, responsible of task 7 and not of task 8, then he opens task 7, moves it to Em andamento and Concluída, and adds an observation to it; task 8 answers 403 (as does an id that doesn't exist), and changing task 7's deadline or responsibles, canceling, or reopening it answers 403 ([The responsible's own tasks](../../../backend/crates/tasks/docs/tasks.md#the-responsibles-own-tasks)).
- **AC-8** Given Pedro was removed from the company, then his tasks answer him with `member: false` ("Pedro (não é mais membro)"), the filter `former_responsible=true` lists them, and a new task can't name him ([tasks, Rules every task here needs](../../../backend/crates/tasks/CLAUDE.md#rules-every-task-here-needs)).
- **AC-9** Given João on a 360 px phone, then Minhas tarefas lists his open tasks Atrasada first (most days late first), then Vence hoje, Em dia, and without deadline, and starts or concludes one with one tap plus a confirmation ([Minhas tarefas](../../../backend/crates/tasks/docs/tasks.md#minhas-tarefas)).
- **AC-10** Every change records an `ActionPerformed` (`tasks.task.register`, `.update`, `.change_status`), with the title, description, notes, and cancel reason as personal fields ([integration, Audit](../../../backend/crates/tasks/docs/integration.md#audit)).
- **AC-11** Given a farm and a cerealista, then both see "Tarefas" in the menu and each sees only its own areas and tasks ([tasks, permissions](../../../backend/crates/tasks/CLAUDE.md#this-modules-permissions)).
- **AC-12** The company's data export adds `tarefas/areas.csv`, `tarefas/tarefas.csv`, and `tarefas/responsaveis.csv`, with people as user ids joined with `companhia/membros.csv`; after `CompanyPurged`, the company's `tasks` data is gone ([integration, Public queries](../../../backend/crates/tasks/docs/integration.md#public-queries), [Events](../../../backend/crates/tasks/docs/integration.md#events)).
- **AC-30** Given Ana with `task:create` but without `member:read`, when she picks the responsibles, then the picker lists the members' names from `GET /member-names` (only `user_id` and `name`, searchable by name), and no e-mail or phone reaches her screen; an integration key gets 403 there ([party, Usecases (Member)](../../../backend/crates/party/docs/companies-and-members.md#usecases)).

**Slice 2: sectors and the daily inspection**

- **AC-13** Given a sector with a name already used in the company, then 409 `sector_name_in_use` ("Já existe um setor com este nome."); with 4 caretakers, 422 on `caretaker_ids` ("Escolha no máximo 3 responsáveis pelo setor."); with a frequency of 0, 422 on `frequency_days` ("Informe de quantos em quantos dias o setor é vistoriado."); an area with sectors can't be removed (`area_in_use`) ([areas and sectors](../../../backend/crates/tasks/docs/areas-and-sectors.md)).
- **AC-14** Given Ana records in Barracão, point "telhado", situation Média, "Goteira sobre os sacos de adubo", then it is saved with date 17/10/2026 and Ana as author; without the text, 422 ("Descreva o que foi visto."); with date 18/10, 422 ("A data não pode ser no futuro.") ([Observation](../../../backend/crates/tasks/docs/observations.md#observation)).
- **AC-15** Given Barracão on 17/10 with one Leve and one Média, then its score is 3,5; with three Grave, 1; with only OK and Feito, 5; with no observation, none ([The sector's score](../../../backend/crates/tasks/docs/observations.md#the-sectors-score)).
- **AC-16** Given Galinheiro (every 1 day) without an observation on 17/10, then it is falta visitar on 17/10; given Oficina (every 7 days) last observed on 14/10, then it isn't on 17/10 and is on 21/10 if still not observed; a removed sector never is ([Falta visitar](../../../backend/crates/tasks/docs/observations.md#falta-visitar)).
- **AC-17** Given a Grave observation "Escada do silo 2 solta" with the action "Fixar a escada", responsible João, deadline 18/10, recorded by a member with only `observation:create`, then the next task opens with priority Alta, the observation's area and sector, requester the author, and the observation as origin; the observation shows "Tarefa nº N · A fazer" as it changes. A Grave without an action gets 422 on `action` ("Uma observação grave precisa de uma ação."); an OK or Feito with one, "Só uma observação leve, média ou grave abre uma tarefa." ([A finding opens a task](../../../backend/crates/tasks/docs/observations.md#a-finding-opens-a-task)).
- **AC-18** Given the report of 17/10, then it shows each area's visited sectors with their score and their observations by point, the task each finding opened, falta visitar with each sector's last visit, and who recorded that day; a member without `observation:read` gets 403 ([the day's report, On screen](../../../backend/crates/tasks/docs/daily-report.md#on-screen)).
- **AC-19** The export adds `tarefas/setores.csv` and `tarefas/observacoes.csv`, and the caretakers in `responsaveis.csv` ([integration, Public queries](../../../backend/crates/tasks/docs/integration.md#public-queries)).

**Slice 3: photos and videos** (the common rules are in [file-storage](file-storage.md))

- **AC-20** Given an observation saved on the phone, when Ana takes two photos and a video, then each uploads in its own request with its progress; a failed one shows "Tentar de novo", and the observation and the other files stay ([Sending](../../../backend/crates/tasks/docs/attachments.md#sending)).
- **AC-21** Given an observation with 10 photos, then an 11th gets 422 `attachment_limit` ("Esta observação já tem 10 fotos."); with 3 videos, a 4th "Esta observação já tem 3 vídeos." ([Attachment](../../../backend/crates/tasks/docs/attachments.md#attachment)).
- **AC-22** The report shows each observation's photos as previews; opening one shows it whole; a video plays in the page or, when the browser can't play it, offers "Baixar vídeo" ([Viewing](../../../backend/crates/tasks/docs/attachments.md#viewing)).
- **AC-23** Given Ana sent a photo, then she, the owner, or a member with `observation:update` removes it for good; the observation shows "Foto removida por Ana em 17/10/2026." ([Removal](../../../backend/crates/tasks/docs/attachments.md#removal)).
- **AC-24** The export adds `fotos_e_videos.csv` and the files by day, area, sector, and point: a photo of the sector Oficina (area Barracão), point "telhado", recorded at 08:32 on 17/10, is `tarefas/fotos-e-videos/2026-10-17/Barracao/Oficina/telhado/0832-1.jpg` ([integration, Public queries](../../../backend/crates/tasks/docs/integration.md#public-queries)).

**Slice 4: routines**

- **AC-25** Given the routine "Tratar as galinhas" every day for João with the items "Ração", "Água", "Ovos", then João's Hoje on 17/10 shows it; when he checks two items and concludes it, the run is Feita at that time, and the report lists "Ovos" as not checked ([Concluding a run](../../../backend/crates/tasks/docs/routines.md#concluding-a-run)).
- **AC-26** Given a routine weekly on Monday and Thursday from Saturday 17/10, then it is due on 19/10 and 22/10, and not on 17/10; given one every 3 days from 17/10, then on 17/10, 20/10, 23/10 ([Routine](../../../backend/crates/tasks/docs/routines.md#routine)).
- **AC-27** Given a run of 17/10 not concluded, then the report of 17/10 shows it "Não feita"; concluding it on 18/10 shows "Feita em 18/10/2026 (atrasada)"; concluding it again gets 422 `run_concluded` ([RoutineRun](../../../backend/crates/tasks/docs/routines.md#routinerun)).
- **AC-28** Given a routine changed on 17/10, then 17/10's run keeps the old title and items, and the runs from 18/10 follow the change ([How runs are made](../../../backend/crates/tasks/docs/routines.md#how-runs-are-made)).
- **AC-28a** Given a company with 200 active routines, then registering one more gets 422 `routine_limit` ("Esta companhia já tem 200 rotinas ativas. Remova uma que não usa mais para cadastrar outra."); after removing one, it is registered ([Errors](../../../backend/crates/tasks/docs/routines.md#errors)).

**Slice 5: the report by message**

- **AC-29** Given the owner chose Magno Antonio and Ana (both owners or with `observation:read`), then at 18:00 each gets "Vistoria de 17/10/2026 — {companhia}" by WhatsApp and e-mail, in plain text: who inspected, each area's visited sectors with their score, the Grave and Média findings with the task they opened, falta visitar, the routines not done, the overdue tasks, and "Veja o relatório completo no {app_name}."; never photos. On a day with nothing recorded, it says "Nenhuma vistoria registrada hoje."; a recipient who left the company gets nothing; choosing a member without `observation:read` gets 422 `invalid_recipient` ([the day's report](../../../backend/crates/tasks/docs/daily-report.md), [notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates)).

## Out of scope

- Working offline (decided: online only).
- Importing the Tarefas sheet or Trello (decided: start fresh).
- Numeric readings in routines (silo temperature, moisture): #38's drying log may need them.
- Messages to a responsible when a task is given to him or becomes overdue ([tasks, Pending 2](../../../backend/crates/tasks/CLAUDE.md#pending-do-not-implement-until-defined)).
- An employee without login as "Quem pediu" or as author of an observation ([tasks-employees](tasks-employees.md), Out of scope). Employees without login as responsibles and caretakers are no longer out of scope: decided 2026-11-07, #77.
- A board (kanban) view, hours spent, costs per task, comment threads.
- Marking a whole sector "Tudo certo" in one tap (decision T3): an OK observation is recorded like any other.
- Color bands on the score (decision T4).

## Notes for the team

- **Shared changes, in order:** (0) before `tasks`' frontend, `party`'s names-only member list (`GET /member-names`, `list_names`, any member; a `party` task, then `schema.ts`); (1) slice 1's integration: `app` mounts `tasks` (migrations, router behind `COMPANY_KINDS`, `CompanyPurged` subscriber, `PartyMemberDirectory` and `PartyCompanyDirectory` adapters, the `TasksCompanyData` source before `auditoria`), `Cargo.toml`, `openapi.json`; `backend/docs/authorization.md`'s `COMPANY_KINDS` table gains `tasks`; the frontend's menu entry "Tarefas" (both kinds), the permission labels, and `schema.ts`. (2) Before slice 3: #33's shared changes ([file-storage, Shared changes](file-storage.md#shared-changes)). (3) Slice 4: the "Routine runs" job in `app`. (4) Slice 5: the `DailyReportReady` event in `shared_kernel`, `notification`'s template and subscriber, and the "Daily report" job and the subscriber's wiring in `app`.
- `frontend/CLAUDE.md` says "designed for desktop first": the employees' screens listed in decision 14 are phone-first, an exception to write there.
- Additive only: a new schema and tables, a new event, a new `Template` value.
