# Uma tarefa

**Route:** `/tarefas/{id}` · **Layout:** App · **Phone-first** (6.22) for the responsible; the same page serves the manager on a desktop · **Users:** the responsible (reads, starts, concludes, records what he did), the owner or manager, the office clerk · **Permission to open:** owner, `task:read`, or a responsible of the task. Anything else answers 403, also for an id that does not exist

Rules: `backend/crates/tasks/docs/tasks.md` (Task, Status changes, Situation and days late, The responsible's own tasks, Routes), `backend/crates/tasks/docs/observations.md` (A finding opens a task), tasks-and-routines **AC-1**, **AC-3**, **AC-5**, **AC-7**, **AC-8**. Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (tasks), 6.22, 7.4, 8, 9.

## Purpose

Read one task and do the next thing with it: start it, conclude it, record what was seen or done (with photos and videos), or, for who manages, edit, cancel, or reopen it. The responsible reaches it from Minhas tarefas or Hoje; the manager from the tasks list.

The page changes nothing by itself: every change is a button with its dialog (`task-status-dialogs.md`) or the edit page (`task-form.md`).

## Layout

The order of the blocks is the one of [task-with-quotes.md](task-with-quotes.md) ("Order on the page"): the title with its badges; Prazo, Responsáveis and Descrição; Cotações; Passos; Arquivos; Histórico; Detalhes (Área, Setor, Quem pediu, Criada em, Origem, Anotações). `max-w-5xl`; from 1280 px Histórico is on the left and Passos over Detalhes on the right, and below that everything is in one column. "Concluída em" and "Motivo do cancelamento" go after Prazo. Arquivos and the camera come with the files.

The menu `⋯` (named "Mais ações"):

| Item | Visible when | Does |
|---|---|---|
| Concluir | A fazer (the primary slot already holds "Iniciar"), and the person may move the task | opens the dialog of `task-status-dialogs.md` |
| Voltar para A fazer | Em andamento, and the person may move the task | same |
| Editar | owner or `task:update` | goes to `/tarefas/{id}/editar` |
| Cancelar tarefa | open, owner or `task:update`; after a `Separator`, `text-destructive` | the cancel dialog |
| Reabrir | Concluída or Cancelada, owner or `task:update` | the reopen confirm |
| Registrar observação | a responsible, or `observation:create` | goes to `/tarefas/observacoes/nova?tarefa={id}` |
| Ver histórico | owner or `change_record:read` | `/auditoria/alteracoes?entidade=task&registro={id}` |

The primary button of the page (and the right button of the phone's sticky bar, whose left one is "Comentar", for who may comment, and goes to the field) is the next step by status:

| Status | Primary |
|---|---|
| A fazer | Iniciar |
| Em andamento | Concluir |
| Concluída, Cancelada | none |

The person who is only a responsible sees only what the menu lets him: Concluir, Voltar para A fazer. He never sees Editar, Cancelar tarefa, Reabrir, or Ver histórico (AC-7).

## Components

`PageHeader` (an eyebrow "Tarefa nº 12", the title as `h1`, badges, actions, `Breadcrumb`), `StatusBadge` (status, situation, priority; 6.9), `LabeledValue` in a `dl`, `DropdownMenu`, `Button`, the rows of Histórico (below), the dialogs of `task-status-dialogs.md`, `ConfirmDialog`, `Alert`, `Skeleton`, `Empty`, `ForbiddenState`, `RequirePermission`.

## What the page shows

| Label | Content | API field |
|---|---|---|
| (h1) | the title | `title` |
| (eyebrow) | "Tarefa nº {número}" | `number` |
| Badges | status ("A fazer", "Em andamento", "Concluída", "Cancelada"), the situation with its days ("Atrasada · 2 dias", "Vence hoje", "Em dia", "No prazo", "Com atraso · 1 dia"; none for a Cancelada task or one without a deadline), the priority ("Alta", "Média", "Baixa") | `status`, `situation`, `days_late`, `priority` |
| Prazo | date, or "Sem prazo" | `deadline` |
| Concluída em | date; only when Concluída | `concluded_on` |
| Motivo do cancelamento | text; only when Cancelada | `cancel_reason` |
| Área | name; a removed area keeps showing its name; "Sem área" for a task without one | `area.name` |
| Setor | name, or "—" | `sector` |
| Quem pediu | the name; "{nome} (não é mais membro)" when `member` is false; "—" when the user was purged (name `null`) | `requester` |
| Responsáveis | the names separated by commas, each with its mark when it applies: "(não é mais membro)" (AC-8), and for employees "(sem acesso)", "(desligado)", or "Funcionário removido" (#77, the marks table of `employee-responsibles.md`) | `responsibles` |
| Criada em | "10/10/2026 às 09:12" | `created_at` |
| Origem | only when the task came from a finding: "Aberta por uma observação da vistoria"; a link to `/tarefas/observacoes/{id}` for who can read observations, plain text otherwise | `origin` |
| Descrição | text with line breaks kept; "—" when empty | `description` |
| Anotações | the task's notes, same; this is the sheet's column "Observações", renamed on screen so it is not mixed with the observations of the inspection (decided, Q134, 14.1) | `notes` |

## Arquivos

- Each file: a photo's thumbnail or an icon, the name, "Foto · 1,2 MB · quem enviou · quando", and "Ver" (a photo in the viewer, a PDF in another tab) or "Baixar" (Word, Excel). The menu has "Baixar" and, for who may remove it, "Remover", which asks first.
- A responsible or `task:update` sends: "Adicionar arquivo" with a mouse; "Tirar foto" and "Escolher arquivo" on a touch screen; the camera in the phone's bar. The files go one at a time, in parts, and continue from where they stopped. A photo is reduced on the device and loses its location.
- While a file is sent, "Mantenha esta tela aberta até terminar." shows at every width.
  - **"Sair", another company, "Criar companhia" and "Companhias removidas"** ask first: "Sair sem terminar o envio?", with "Voltar" and "Sair desta tela". The sending goes on while the question is open, and stops when the member leaves.
  - **Closing or reloading the tab** shows the browser's own question.
  - **A link to another screen** stops the sending without asking. With the browser's Back the row is there again and goes on by itself from the parts already sent. Opening the task any other way may show no row: choosing the same file again within 24 hours goes on from those parts.
- When the answer to a sending is lost, the list is read again first: a file already there counts as sent; otherwise the row offers "Tentar de novo".
- With 20 files the buttons are off, the phone's camera included. Without files, a reader sees no block.

## Histórico

The task's comments, observations and changes of status together, newest first (`GET /tasks/{id}/timeline`, `tasks_task_timeline_list`; whoever can read the task can read it). 30 at a time; "Mostrar mais" (`outline`) reads the next ones and moves the focus to the first of them.

- **The field "Escreva um comentário"** with "Comentar" (`outline`) is on top, for a responsible or `task:update`. After sending, the field is empty and the toast says "Comentário adicionado."; a refused text stays typed. When the answer is lost, the list is read again, the text stays and an `Alert` says "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado." (the text of every register): the same text sent again enters once.
- **Each item** has who and when: "Ana criou a tarefa", "Ana mudou de A fazer para Em andamento", "Ana concluiu a tarefa", "Ana registrou uma observação"; a comment has the name over its text, line breaks kept and links clickable. "Integração" stands for an integration key.
- **A comment** has "Editado" after its time once corrected. Only its author sees "Editar", which opens a dialog with the text. When it changed meanwhile, the API's message shows, the list is read again and what was typed stays.
- **An observation** keeps its situation, sector and point, text (3 lines), "Fotos e vídeos (n)" with up to 4 small previews (`attachments.md`), "Abriu a tarefa nº 12" (link) and "Ver" to `/tarefas/observacoes/{id}`.
- **A task from before the history:** "Tarefa criada" and "Tarefa concluída" with the date, no name.
- Loading: two skeletons. An error stays inside the block, with "Tentar de novo"; one on "Mostrar mais" keeps what was read.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the task, its steps and its history | `GET /tasks/{id}` (`tasks_task_get`), `GET /tasks/{id}/steps` and `GET /tasks/{id}/timeline` |
| Iniciar, Concluir, Voltar para A fazer, Cancelar tarefa, Reabrir | dialogs in `task-status-dialogs.md` | `POST /tasks/{id}/status` |
| Editar | `/tarefas/{id}/editar` | none |
| Registrar observação | goes to `/tarefas/observacoes/nova?tarefa={id}` (opens the form on the task) | none |
| Ver histórico | opens the audit list filtered to this task | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb; skeleton lines for the data block and 2 skeleton rows in each block |
| A Concluída task | the badges "Concluída" and "No prazo" or "Com atraso · 1 dia"; "Concluída em 16/10/2026"; the primary slot empty; the menu offers "Reabrir" to who may |
| A Cancelada task | the badge "Cancelada"; "Motivo do cancelamento"; no situation; the menu offers "Reabrir" |
| A task of a removed area or sector | the names still show |
| A task new to the person (`is_new`) | opening this page marks it as seen (`POST /tasks/{id}/seen`), once, with no message; in a hidden tab, only when the tab is shown; when that fails the page stays as it is and the next opening tries again. A list, a prefetch or the edit page never marks it |
| 403 | `ForbiddenState`: "Sem permissão para ver esta página" (the API answers 403 also for an id that does not exist, so the page never says which) |
| Error loading | `Alert` (destructive) with the API's message and "Tentar de novo" |
| 409 `conflict` after a change | the dialog's `Alert` and "Atualizar" (`task-status-dialogs.md`) |
| Lost answer on "Adicionar" of Passos or on "Comentar" | `Alert` destructive above the field with the message, as in `task-form.md`; the list is read again, and what was typed stays |
| An earlier step or comment already saved (200, 422 `idempotency_key_reused`, `idempotency_record_removed`), also in the form that lost its answer | the same `Alert`, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message, and the button "Registrar outro", which adds it as a new one. "Adicionar", "Comentar" or `Enter` with the same text says the same again; another text is a new one |
| Offline | the shell's banner; the buttons fail with the toast of section 9 |

## Responsive

360 px is the design: the data as a stacked `dl` (label above value), the badges wrapping, the sticky bar at the bottom with two buttons `flex-1 h-11`, safe-area padding, and `scroll-margin-bottom` on the content so nothing hides under it. The menu `⋯` is a 44 px icon button at the title's right. Below 640 px the breadcrumb is the single link of the parent ("Minhas tarefas" for who cannot read the list, "Tarefas" otherwise). From 768 px the actions go to the header, and there is no sticky bar.

## Accessibility

- One `h1` (the title); the eyebrow is a `p`. "Histórico" and "Detalhes" are `h2`; each item of the history is a list item. "Editar" and "Ver" are named with their date ("Editar o comentário de 17/10/2026 às 08:32", "Ver a observação de 17/10/2026").
- Badges are words with icons. "(não é mais membro)" is text.
- The menu button is named "Mais ações"; the sticky bar is a `div` with `role="group"` and `aria-label` "Ações da tarefa". Buttons' names carry their visible words.
- After a status change focus goes to the page heading (the dialogs' rule) and a polite status says the result.

## Acceptance criteria covered

**AC-1** (the task shows number, status, requester, responsibles), **AC-3** (situations and days late), **AC-5** (cancel with a reason, reopen), **AC-7** (a responsible with no permission opens, moves, and records on his task; the rest answers 403), **AC-8** (former members as "(não é mais membro)").

## Open points

- Decided (Q134, 14.1): the task's `notes` are labelled "Anotações" on screen; the sheet calls the column "Observações", which is also the name of the inspection's records.
- The summary of an observation shows its first line only; the full text is on `observation.md`.
