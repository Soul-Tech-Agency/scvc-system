# Uma execução da rotina

**Route:** `/tarefas/execucoes/{id}` · **Layout:** App · **Phone-first** (6.22) · **Users:** the responsible of the run (the farm hand who checks the items), the manager · **Permission to open:** owner, `routine:read`, or a responsible of the run. Concluding needs owner, `routine:update`, or being a responsible

Rules: `backend/crates/tasks/docs/routines.md` (RoutineRun, Concluding a run, Usecases: run get and conclude, Errors), `backend/crates/tasks/docs/observations.md` (Usecases), tasks-and-routines **AC-25**, **AC-27**, **AC-28**. Patterns: `design-system.md` 6.5, 6.9 (routines), 6.22, 7.4, 8, 9.

## Purpose

The one day of one routine: the list of items to check off, and the button that says "feito". The person marks what he did and concludes. Any item can be left unchecked: the day's report lists it. What was marked is never lost in silence: not by a tap without signal, not by a tap sent twice, and not when somebody else concludes first.

## Layout

Phone (360 px), a pending run of today:

```
+--------------------------------+
| (=)  Fazenda Santa Luzia   (JD)|
|--------------------------------|
| < Hoje                         |
| Tratar as galinhas             |  h1
| [Pendente]                     |
| Sábado, 17/10/2026 · Barracão  |
| · Galinheiro                   |
|                                |
| Marque o que você fez          |  h2
| O que você marcar só fica      |
| registrado quando concluir a   |
| rotina.                        |
| 2 de 3 marcados                |
| +----------------------------+ |
| | [x] Ração                  | |
| | [x] Água                   | |
| | [ ] Ovos                   | |
| +----------------------------+ |
|--------------------------------|
| [       Concluir rotina      ] |
+--------------------------------+
```

A concluded run:

```
| Tratar as galinhas             |
| [Feita]                        |
| Sábado, 17/10/2026 · Barracão  |
| · Galinheiro                   |
| Concluída por João Silva em    |
| 17/10/2026 às 08:12.           |
| Itens                          |  h2
| Ração             ✓ Marcado    |
| Água              ✓ Marcado    |
| Ovos              ✗ Não marcado|
|                                |
| Observações desta rotina       |  h2
| João Silva 17/10/2026 às 08:15 |
| [Feito] Galinheiro             |
| Ovos recolhidos à tarde.       |
| Ver                            |
| [    Registrar observação    ] |
```

A run of a past day not concluded shows the badge **Não feita** (`destructive`) and the line "Esta rotina era de 16/10/2026. Você ainda pode concluir.", and the same checklist and button. A run concluded after its day shows **"Feita em 18/10/2026 (atrasada)"** (`warning`, `Clock`).

Desktop: the same column, `max-w-2xl`; the one button is at the end of the list instead of in the bar at the bottom of the screen, where the person finishes marking.

## Components

`PageHeader` (the title, the day and the place as the description, `PageBreadcrumb`), `RunStatusBadge`, `Checkbox` rows (the whole row is the target, 56 px), `Button`, `ConfirmDialog`, `Alert`, `Skeleton`, `ForbiddenState`, `NotFoundState`.

## What the page shows

| Part | Content | API field |
|---|---|---|
| Title | the routine's title as it was when the run was made | `title` |
| Day and place | "Sábado, 17/10/2026 · {área} · {setor}", or without the setor | `day`, `area`, `sector` |
| Badge | Pendente (today), Não feita (a past day), Feita, "Feita em {data} (atrasada)" | `status`, `not_done`, `late`, `concluded_at` |
| Items | the run's own copy of the items, in order, each with its text and whether it was checked | `items[].item_id`, `text`, `checked` |
| Concluded line | "Concluída por {nome} em {dd/mm/aaaa} às {hh:mm}." | `concluded_by`, `concluded_at` |

The items are the copy made with the run: a change to the routine does not touch a run already made (AC-28).

## Checking and concluding

- **Pending run, a person who may conclude:** each item is a `Checkbox` row (the label is the item's text, up to 200 characters, wrapping). Nothing is saved until the run is concluded, and the page says so: "O que você marcar só fica registrado quando concluir a rotina." A line "2 de 3 marcados" (a polite status when it changes) counts them. A run with no items shows "Esta rotina não tem itens. Conclua quando terminar." and the button.
- **The marks stay in the tab** (`lib/drafts.ts`, `execucao:{id}`, per person and company, 8 hours since the last one): leaving the page, reloading it or signing in again after the session expired brings them back. Closing the tab, "Sair" and changing the company clear them. The browser asks nothing on leaving.
- **"Concluir rotina"** opens a `ConfirmDialog` (`default`): title "Concluir a rotina {título}?"; text "Todos os itens foram marcados." or "2 itens ficaram sem marcar." (1: "1 item ficou sem marcar."; neither for a run with no items), always followed by "Depois de concluída, a rotina não muda."; and, below, the list of the unmarked items. Buttons "Cancelar" and "Concluir rotina" (pending "Concluindo…"). Call `POST /routine-runs/{id}/conclude` with `{ checked_item_ids: [...] }` (`tasks_routine_run_conclude`). Success: toast "Rotina concluída."; the page becomes the concluded view with the focus on its title; the person goes back by the breadcrumb link.
- **No answer is never a guess.** The call waits 15 seconds. After any error the page reads the run again, for at most 3 seconds: if it is concluded, that is the result (the first tap had arrived, or somebody else concluded it). Otherwise the dialog stays open with everything marked, and the person taps again; a second conclusion of the same run ends in this reading, not in an error.
- **What was marked and is not in the concluded run** (somebody else concluded with other items, or an earlier tap arrived with fewer) shows in an `Alert` (`warning`) at the top: "Você marcou e não ficou registrado:", the list of those items, "Registrar em uma observação" (for who may record one here, below), which opens the form with "Fiz também: Água, Ovos" already written (`observation-form.md`, `fiz`), and "Entendi". The notice comes back with the page until "Entendi" or until that observation is saved. There is no toast in this case.
- **A new reading** (the person comes back to the tab) that brings the run concluded closes an open dialog by itself.
- **Who may not conclude** (a reader with `routine:read` who is not a responsible, without `routine:update`) sees the items as plain lines, without a state while the run is pending, and no button.
- **A concluded run** shows "Marcado" or "Não marcado" with the icon `Check` or `X`; no checkboxes.

**Errors, when the new reading does not show the run concluded:**

| Answer | Where it shows |
|---|---|
| 422 `run_concluded`, 422 `invalid` on `checked_item_ids`, 409 `conflict` | an `Alert` inside the dialog with the API's message |
| 403 `forbidden` | toast "Você não tem permissão para esta ação."; the permissions and the run are read again |
| network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the dialog stays open and the marks stay |

## Observations on the run

The section "Observações desta rotina" (`h2`) comes after the items and the button, on a pending and on a concluded run.

- **The list**, for who has `observation:read` and for a responsible of the run: `GET /observations?routine_run_id={id}&per_page=100`, newest first. Each row has the author, the date and time, and the same content as an observation in the history of a task (`task.md`): the situation, the sector and point, the text in 3 lines, "Fotos e vídeos (n)" (without the removed ones) with up to 4 small previews (`attachments.md`), "Abriu a tarefa nº 13" (a link only for who can open that task) and "Ver". With none: "Nenhuma ainda.".
- **"Registrar observação"** (`outline`, full width on a phone, under the list), for who has `observation:create` and for a responsible of the run, opens `/tarefas/observacoes/nova?execucao={id}` (`observation-form.md`): it comes as **Feito**, in the run's sector, and returns here after saving (with photos it goes to the observation's page, which sends them). The marks not yet concluded stay.
- Who has neither does not see the section, and nothing is asked of the API.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the title and day skeleton; 3 skeleton rows of items |
| Pending, today | as the first wireframe |
| Pending, past | the badge "Não feita" and the line of the past day |
| Concluded | the concluded view |
| 403 | `ForbiddenState` |
| 404 | `Not found` with "Voltar para Execuções", or "Voltar para Hoje" for who has no `routine:read` |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| Observations loading, or with an error | one skeleton row; `Alert` (destructive) with the API's message and "Tentar de novo", with the rest of the page in use |
| Offline | the shell's banner; concluding needs the signal |

## Responsive

360 px is the design: the items full width at 56 px, the bar fixed at the bottom with the one button, full width, and the safe-area padding, and `scroll-margin-bottom` on the checkboxes. The breadcrumb is a single link: "Hoje" for the person's own run of today and for who has no `routine:read`, "Execuções" for the others. From 768 px, `max-w-2xl` and the button at the end of the list.

## Accessibility

- The checklist is a group named by its heading, "Marque o que você fez"; each `Checkbox` is labelled by its item; the count is a polite status.
- The state of a concluded item is a word and an icon ("Marcado", "Não marcado"), not only a color or a tick.
- The dialog says how many items are unmarked in its description, and the list of them is a real list; focus starts on "Cancelar", returns to "Concluir rotina" on closing, and goes to the title once the run is concluded.
- `h1` the title; `h2` "Marque o que você fez" or "Itens", and "Observações desta rotina".

## Acceptance criteria covered

**AC-25** (checks two of three items and concludes: the run is Feita at that time; "Ovos" is the unchecked item the report lists), **AC-27** (a past run shows "Não feita"; concluded the next day it shows "Feita em … (atrasada)"; concluding twice gets `run_concluded`), **AC-28** (the run keeps the old title and items).

## Open points

- Decided (Q132, 14.1): a past run not concluded is reachable by the employee only through a link; `GET /routine-runs/mine` answers today's runs.
