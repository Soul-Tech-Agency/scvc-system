# Minhas tarefas

**Route:** `/tarefas/minhas` · **Layout:** App · **Phone-first** (6.22) · **Users:** the employee on the phone (the farm hand, the weigher, the cleaner), the farm manager, anyone who is a responsible of a task · **Permission to open:** every member (no permission: the responsible always sees his tasks); the button "Registrar tarefa" needs `task:create`

Rules: `backend/crates/tasks/docs/tasks.md` (Minhas tarefas, Situation and days late, The responsible's own tasks), tasks-and-routines **AC-3**, **AC-7**, **AC-9**. Patterns: `design-system.md` 6.6, 6.7, 6.9 (tasks), 6.22, 8, 9.

## Purpose

Show the person his open tasks in the order of urgency and let him start or conclude one with a tap and a confirmation, so he does not depend on a message in WhatsApp. It is the employee's list: nothing to filter, nothing to configure. The manager's list of every task is `tasks.md`.

The order is the API's and is also how the screen reads: **Atrasada** first (the most days late first), then **Vence hoje**, then **Em dia** (the nearest deadline first), then the tasks **sem prazo**; inside each group, Alta before Média before Baixa, then by number.

## Layout

Phone (360 px), the case the screen is made for:

```
+--------------------------------+
| (=)  Cerealista Boa Safra  (JD)|  shell header
|--------------------------------|
| Minhas tarefas                 |
| 5 tarefas abertas              |
|                                |
| Atrasadas (1)                  |  h2
| +----------------------------+ |
| | Trocar lâmpada da moega    | |
| | nº 1 · Silos e Armazenagem | |
| | [Atrasada · 2 dias] [Alta] | |
| | Prazo 15/10/2026           | |
| | [        Iniciar         ] | |
| +----------------------------+ |
| Vencem hoje (1)                |
| +----------------------------+ |
| | Limpar o pátio             | |
| | nº 7 · Pátio e Limpeza     | |
| | [Vence hoje] [Em andamento]| |
| | Prazo 17/10/2026           | |
| | [       Concluir         ] | |
| +----------------------------+ |
| Em dia (2)                     |
| ...                            |
| Sem prazo (1)                  |
| ...                            |
+--------------------------------+
```

Desktop (a clerk checking his own list, or a manager who is also a responsible): the same column, centered, `max-w-2xl`; the cards do not turn into a table. The sidebar and header are the shell's.

## Components

`PageHeader` (title, count, no breadcrumb), `WorkItemCard` (6.22; local to `features/tasks`), `StatusBadge` (task situation, status, priority: 6.9), `Button` (`outline`), `Empty`, `Alert`, `Skeleton`, `Pagination` (only past 100), the dialogs of `task-status-dialogs.md`, `RequirePermission`.

## The card

| Part | Content | API field |
|---|---|---|
| Title | the task's title as a link to `/tarefas/{id}`; up to 3 lines, then ellipsis (the full title is on the task page) | `title` |
| Line 2 | "nº {número} · {área}{ · setor}" in `text-sm text-muted-foreground`; "Sem área" for a task without one | `number`, `area.name`, `sector.name` |
| Badges | "Nova" (`info`, `Sparkles`) first, until the person opens the task; the situation with the days ("Atrasada · 2 dias", "Vence hoje", "Em dia"; nothing for a task without a deadline); "Alta" when the priority is Alta (Média and Baixa are not drawn on the card, to keep it quiet); "Em andamento" when the status is Em andamento ("A fazer" is the normal state and is not drawn). At most four | `is_new`, `situation`, `days_late`, `priority`, `status` |
| Deadline | "Prazo 15/10/2026" or "Sem prazo" (`text-sm`) | `deadline` |
| Action | one full-width `outline` button, 44 px: **Iniciar** when A fazer, **Concluir** when Em andamento | `status` |

Concluding straight from A fazer is possible (the API allows it); it is on the task page ("Concluir"), not on the card, so the card offers one next step and no choice. The person who knows the task is done opens it.

Plural: "1 dia", "2 dias". Dates `dd/MM/yyyy`. A removed member in "Quem pediu" is not shown on the card.

## The notice (#147, S4)

On top of the page, the attention strip (6.16) with one line per count above 0: "{n} tarefa sua vence hoje", "{n} tarefa sua está atrasada" (plurals in `task-with-quotes.md`). Its title, "Tarefas que precisam de você", is the one of `tasks.md` (**proposal**). It has no buttons: the tasks are below. It loads and fails on its own; when it can't be read, nothing is drawn. No sound.

What is new is told in the bell, with a toast and the sound (row 14 of "Notices and order" in `../../system/app-shell.md`; BAL-52, user, 2026-12-29), so it has no line here: each new task has the badge "Nova". Neither the bell nor this page marks a task as seen; opening the task does.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the screen | reads the person's open tasks | `GET /tasks/mine?per_page=100` (`tasks_task_list_mine`) → `{ data: [Task], meta }` in the order above; the pager shows only past 100 |
| Iniciar | `simple` confirm, then the call | `POST /tasks/{id}/status` `{ status: "in_progress" }`; dialogs in `task-status-dialogs.md` |
| Concluir | the dialog with "Concluída em" | `POST /tasks/{id}/status` `{ status: "done" }` (and `concluded_on` when changed) |
| Notice | read on opening, every minute, when the window gets focus and after each change | `GET /tasks/mine/notice` (`tasks_task_notice`) |
| Open a task | goes to `/tarefas/{id}`, which marks it as seen (`task.md`) | none |
| Registrar tarefa (`task:create`) | goes to `/tarefas/nova`; an `outline` button under the title | none |

The list is read again when the window gets focus (the person comes back from the task page or from WhatsApp), and after each change. A card that was changed shows its new state at once: an Iniciar becomes "Em andamento" with "Concluir"; a Concluir leaves the list and the counts in the headings drop.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 3 skeleton cards (5 rows would be too tall on a phone) |
| Loading, again | cards at `opacity-60`, `aria-busy` |
| Empty | `Empty` with icon `ListChecks`, title "Você não tem tarefas abertas", text "Quando alguém der uma tarefa para você, ela aparece aqui." For a member with `task:create` the button "Registrar tarefa" |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| Group headings | "Atrasadas ({n})", "Vencem hoje ({n})", "Em dia ({n})", "Sem prazo ({n})"; a group with no task is not drawn |
| Count | "1 tarefa aberta" · "5 tarefas abertas" |
| Offline | the shell's banner (3.4); the actions fail with the toast of section 9 |
| Success | toasts "Tarefa iniciada." · "Tarefa concluída." and the card's new state |
| No permission | not possible: every member opens it |

## Responsive

360 px is the design; the cards are full width with 16 px page padding, `gap-3` between them, and `gap-6` between groups. The action button is full width at 44 px. From 768 px the column is `max-w-2xl` and the cards keep the same shape.

## Accessibility

- The page has one `h1`; each group is an `h2` and its cards a list (`ul`) named by the heading. The card is a `li`; its title link is the first focusable element; the button is the second.
- The button's accessible name carries the task: "Iniciar a tarefa nº 1: Trocar lâmpada da moega" (the visible word "Iniciar" starts the name, 2.5.3).
- The situation is a word with an icon in a badge; "Atrasada · 2 dias" is read as written.
- After an action the polite status says the result and what is left ("Tarefa 7 concluída. Restam 4 tarefas abertas."); focus goes to the next card's title, or to the group heading, or to the page heading when nothing is left.
- Targets 44 px; nothing depends on hover.

## Acceptance criteria covered

**AC-3** (the situations and days late are shown as the API computes them), **AC-7** (a responsible with no permission sees and moves his tasks), **AC-9** (360 px, Atrasada first, one tap plus a confirmation).

## Open points

- `GET /tasks/mine` is not paginated in the docs' text; the screen asks `per_page=100`. If the API returns every task with no `meta`, the pager is simply not drawn.
