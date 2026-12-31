# Hoje

**Route:** `/tarefas/hoje` · **Layout:** App · **Phone-first** (6.22) · **Users:** every employee (the farm hand, the weigher, the farm manager) and anyone with routines or tasks · **Permission to open:** every member (no permission); the block "Vistoria de hoje" needs `observation:create`

Rules: `backend/crates/tasks/docs/routines.md` (Hoje, RoutineRun, Concluding a run), `backend/crates/tasks/docs/tasks.md` (Minhas tarefas), tasks-and-routines **AC-25**, **AC-9**. Patterns: `design-system.md` 6.6, 6.9, 6.22, 7.4.

## Purpose

One screen for the question "what do I have to do today?": the routines due today to check off, the tasks that are late or due today, and, for who does the round, how much of the inspection is left. The home of the app (`/`) lands on Início (`screens/staff/employee-home.md`) for a member linked to a current employee and for every member without any permission, and here for a member who is not an employee, has some permission and has nothing else to read (`navigation.md`, the home rule). Hoje stays one tap from Início ("Minhas tarefas de hoje"), and that is how who has no permission gets here: his short menu does not have it.

It does not repeat Minhas tarefas: it shows only what is late or due today, and links to the full list. The routines are shown here and nowhere else for the employee.

## Layout

Phone (360 px):

```
+--------------------------------+
| (=)  Fazenda Santa Luzia   (JD)|
|--------------------------------|
| Hoje                           |
| Sábado, 17/10/2026             |
|                                |
| Rotinas de hoje   1 de 3 feitas|  h2
| +----------------------------+ |
| | Limpar a moega             | |
| | Silo · 5 itens             | |
| | [Pendente]                 | |
| +----------------------------+ |
| +----------------------------+ |
| | Tratar as galinhas         | |
| | Galinheiro · 3 itens       | |
| | [Pendente]                 | |
| +----------------------------+ |
| +----------------------------+ |
| | Dar água aos bezerros      | |
| | Animais · 2 itens          | |
| | [Feita]                    | |
| +----------------------------+ |
|                                |
| Tarefas para hoje (2)          |  h2
| +----------------------------+ |
| | Trocar lâmpada da moega    | |
| | nº 1 · Silos e Armazenagem | |
| | [Atrasada · 2 dias]        | |
| +----------------------------+ |
| +----------------------------+ |
| | Limpar o pátio             | |
| | nº 7 · Barracão            | |
| | [Vence hoje]               | |
| +----------------------------+ |
| Ver todas as minhas tarefas (5)|  link
|                                |
| Vistoria de hoje               |  h2
| 3 setores faltam visitar.      |
| [      Fazer a vistoria      ] |
+--------------------------------+
```

Desktop: the same column, centered, `max-w-2xl`.

## Components

`PageHeader` (title and the date as the description, no breadcrumb), `WorkItemCard` (6.22), `StatusBadge`, `Button`, `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## The blocks

Each block loads and fails on its own, so one slow call never hides the others.

### Rotinas de hoje

| Part | Content | API field |
|---|---|---|
| Heading | "Rotinas de hoje" and, at the right, "{feitas} de {total} feitas" (`text-sm`, `tabular-nums`) | `status` of each run |
| Row | the run's title as a link to `/tarefas/execucoes/{id}`; below, "{setor ou área} · {n} itens" ("sem itens" when the routine has none); a badge: **Pendente** or **Feita** | `title`, `sector`/`area`, `items`, `status` |
| Order | pending first (by title, the API's order), then the done ones | |

A run that is done shows "Feita"; the rest of the card is the same link, so the person can still open it and read what was checked. The block is hidden when the person has no run today. Tapping a row opens the run (`routine-run.md`), where the items are checked; nothing is concluded from Hoje, so a row has no button.

Source: `GET /routine-runs/mine` (`tasks_routine_run_list_mine`) → the caller's runs of today, by title.

### Tarefas para hoje

The person's open tasks that are **Atrasada** or **Vence hoje**, from the same call as Minhas tarefas (`GET /tasks/mine?per_page=100`, filtered on the screen by `situation`). The heading counts them. Each is a `WorkItemCard` without a button: the title link, the context line of Minhas tarefas ("nº 1 · Silos e Armazenagem"), and the situation badge with the days ("Atrasada · 2 dias", "Vence hoje"). At most 5 are listed; under them the link "Ver todas as minhas tarefas ({total de abertas})" goes to `/tarefas/minhas`. With none late or due today but with open tasks the block says one line: "Nenhuma tarefa atrasada nem para hoje." and keeps the link. With no open task at all the block is hidden.

### Vistoria de hoje (`observation:create`)

The way to the page of the round (`inspection-round.md`).

| Case | Text | Button |
|---|---|---|
| the person also has `observation:read` and sectors are missing | "{n} setores faltam visitar." (1: "1 setor falta visitar.") | "Fazer a vistoria" (`default`) |
| the person also has `observation:read` and none is missing | "Todos os setores que pedem visita hoje já foram visitados." | "Ver a vistoria" (`outline`) |
| the person lacks `observation:read`, or the API answers 403 | "Registre o que viu em cada setor." (the count needs the right to read the day's observations; the owner gives it with `observation:create` to who does the round, Q125, 14.1) | "Fazer a vistoria" (`default`) |

Both go to `/tarefas/vistoria`. The count is `not_visited.length` of the day's report: `GET /daily-reports/{hoje}` (`tasks_daily_report_get`, needs `observation:read`). The block is hidden for a member with no `observation:create`, in a company with no sector, and while it is not known whether there is one. The report answers that when it names a sector; when it names none, fails, or cannot be read, `GET /sectors?per_page=1` (`tasks_sector_list`) does.

This is the screen's only primary button, and it appears only for who does the round. For the others the screen has none: the job is to read and open.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header with today's date; a skeleton of 2 cards under each heading; 3 cards without a heading while only the round is left to know |
| The day turns with the page open | by itself, within a minute of midnight in Brasília or as soon as the person comes back to the page (`useToday`, `lib/use-now.ts`): the new date, and every block is read again from the skeleton; what was read yesterday never shows as today's |
| Empty (no routine, no open task, no round) | `Empty` with icon `Sun`, title "Nada para você hoje", text "Quando houver uma rotina ou uma tarefa para você, ela aparece aqui." |
| A block failed | `Alert` (destructive) inside that block with the API's message and "Tentar de novo"; the other blocks stay. In "Vistoria de hoje" the button "Fazer a vistoria" stays under the alert, because the page of the round works without the count |
| Offline | the shell's banner; a block with nothing read today shows "Sem conexão com o servidor. Confira a internet e tente de novo." with "Tentar de novo" |
| No permission | not possible for the page; the third block is simply absent without `observation:create` |

The date line is "Sábado, 17/10/2026" (the weekday spelled out, then the date; Brasília time; the weekday is a convenience, not a relative word).

## Responsive

The design is the phone: 16 px padding, blocks separated by `gap-8`, rows at least 56 px (the pattern's list row) and 72 px for a card with badges. From 768 px the column is `max-w-2xl`, no new layout.

## Accessibility

- `h1` "Hoje"; each block an `h2`; the rows are lists. The count "1 de 3 feitas" is text, not only a bar.
- Badges are words with icons ("Pendente" `CircleDashed`, "Feita" `CheckCircle2`).
- Each row link has the run or task named in full; the "Ver todas…" link says the number.
- Refresh on focus keeps the screen current without moving the focus.

## Acceptance criteria covered

**AC-25** (the routine due today shows in Hoje; the person opens it to check the items and conclude it, `routine-run.md`); **AC-9** (the tasks in order of urgency, reached through the link).

## Open points

- The routines of a past day that were not concluded are not here: `GET /routine-runs/mine` answers only today. The module says a past run can still be concluded; the employee cannot reach one from his phone (the owner or `routine:read` can, from `routine-runs.md`). Decided for now (Q132, 14.1): the manager sees it in Execuções.
