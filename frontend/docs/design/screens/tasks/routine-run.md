# Uma execução da rotina

**Route:** `/tarefas/execucoes/{id}` · **Layout:** App · **Phone-first** (6.22) · **Users:** the responsible of the run (the farm hand who checks the items), the manager · **Permission to open:** owner, `routine:read`, or a responsible of the run. Concluding needs owner, `routine:update`, or being a responsible

Rules: `backend/crates/tasks/docs/routines.md` (RoutineRun, Concluding a run, Usecases: run get and conclude, Errors), tasks-and-routines **AC-25**, **AC-27**, **AC-28**. Patterns: `design-system.md` 6.5, 6.9 (routines), 6.22, 7.4, 8, 9.

## Purpose

The one day of one routine: the list of items to check off, and the button that says "feito". The person marks what he did, concludes, and, if something deserves a record, adds an observation with photos (it comes as "Feito" by default). Any item can be left unchecked: the day's report lists it.

## Layout

Phone (360 px), a pending run of today:

```
+--------------------------------+
| (=)  Fazenda Santa Luzia   (JD)|
|--------------------------------|
| < Hoje                         |
| Tratar as galinhas             |  h1
| Sábado, 17/10/2026             |
| Barracão · Galinheiro          |
| [Pendente]                     |
|                                |
| Marque o que você fez          |  h2
| 2 de 3 marcados                |
| +----------------------------+ |
| | [x] Ração                  | |
| | [x] Água                   | |
| | [ ] Ovos                   | |
| +----------------------------+ |
|                                |
| Observações desta rotina (0)   |  h2
| Nenhuma ainda.                 |
|--------------------------------|
| [ Registrar observação ][Concluir rotina]|
+--------------------------------+
```

A concluded run:

```
| Tratar as galinhas             |
| Sábado, 17/10/2026             |
| [Feita]                        |
| Concluída por João Silva em 17/10/2026 às 08:12. |
| Itens                          |
| ✓ Ração          Marcado       |
| ✓ Água           Marcado       |
| ✗ Ovos           Não marcado   |
```

A run of a past day not concluded shows the badge **Não feita** (`destructive`) and the line "Esta rotina era de 16/10/2026. Você ainda pode concluir.", and the same checklist and button. A run concluded after its day shows **"Feita em 18/10/2026 (atrasada)"** (`warning`, `Clock`).

Desktop: the same, `max-w-2xl` (the manager reads it from the runs list); the buttons are in the `PageHeader` (the secondary "Registrar observação" `outline` and the primary "Concluir rotina") and there is no sticky bar.

## Components

`PageHeader` (the title, the day as the description, `Breadcrumb`), `StatusBadge`, `Checkbox` rows (the whole row is the target, 56 px), `Button`, the observation rows of `task.md`, `ConfirmDialog`-style `Dialog`, `Alert`, `Skeleton`, `Empty`, `ForbiddenState`.

## What the page shows

| Part | Content | API field |
|---|---|---|
| Title | the routine's title as it was when the run was made | `title` |
| Day | "Sábado, 17/10/2026" | `day` |
| Where | "{área} · {setor}" or the área alone | `area`, `sector` |
| Badge | Pendente (today), Não feita (a past day), Feita, "Feita em {data} (atrasada)" | `status`, `not_done`, `late`, `concluded_at` |
| Items | the run's own copy of the items, in order, each with its text and whether it was checked | `items[].item_id`, `text`, `checked` |
| Concluded line | "Concluída por {nome} em {dd/mm/aaaa} às {hh:mm}." | `concluded_by`, `concluded_at` |
| Observações desta rotina | the observations recorded on the run (`GET /observations?routine_run_id={id}`), as the rows of `task.md` | |

The items are the copy made with the run: a change to the routine does not touch a run already made (AC-28).

## Checking and concluding

- **Pending run, a person who may conclude:** each item is a `Checkbox` row (the label is the item's text, up to 200 characters, wrapping). Checking is **local**: nothing is saved until the run is concluded. A line "2 de 3 marcados" (a polite status when it changes) counts them. A run with no items shows "Esta rotina não tem itens. Conclua quando terminar." and the button.
- **"Concluir rotina"** (`default`; the right button of the sticky bar) opens a `Dialog`: title "Concluir a rotina {título}?"; text, when every item is checked, "Todos os itens foram marcados."; when some are not, "Itens sem marcar: Ovos, Vassoura. O relatório do dia vai listar o que ficou sem marcar." with the unchecked texts in a short list; and always "Depois de concluída, a rotina não muda." Buttons "Cancelar" and "Concluir rotina" (pending "Concluindo…"). Call `POST /routine-runs/{id}/conclude` with `{ checked_item_ids: [...] }` (`tasks_routine_run_conclude`). Success: toast "Rotina concluída."; the page becomes the concluded view and the person goes on to Hoje by the breadcrumb link; no automatic redirect.
- **Who may not conclude** (a reader with `routine:read` who is not a responsible, without `routine:update`) sees the items as plain lines with their state (no checkboxes) and no button.
- **A concluded run** shows ✓ "Marcado" and ✗ "Não marcado" with the icon `Check` or `X` and the word; no checkboxes.
- The checks are lost if the person leaves the page before concluding; there is no draft (a few taps to redo). Closing the tab shows the browser's warning only while at least one item is checked.

**Errors:**

| Answer | Where it shows |
|---|---|
| 422 `run_concluded` ("Esta rotina já foi concluída.") (someone else concluded it first) | the dialog closes, a toast shows the API's message, and the page reads the run again (now concluded) |
| 422 `invalid` on `checked_item_ids` ("Item da lista não encontrado.") | `Alert` (destructive) inside the dialog with the message and "Atualizar", which reads the run again; should not happen |
| 403 `forbidden` | toast "Você não tem permissão para esta ação."; the page reads the run again |
| 404 `not_found` | `Not found` (6.7) |
| 409 `conflict` | `Alert` inside the dialog with the API's message and "Atualizar" |
| network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the dialog stays open and the checks stay |

## Observations on the run

"Registrar observação" (`outline`, left of the primary in the bar; for who may conclude, and for the owner or `observation:create`) opens `/tarefas/observacoes/nova?execucao={id}`: the form comes with the situation **Feito**, the run's sector, and the steps of `observation-form.md`. After saving, the person returns here. An observation about a run is the way to show a photo of the work done ("Feito" + photo).

## States and texts

| State | What the user sees |
|---|---|
| Loading | the title and day skeleton; 3 skeleton rows of items |
| Pending, today | as the first wireframe |
| Pending, past | the badge "Não feita" and the line of the past day |
| Concluded | the concluded view |
| 403 | `ForbiddenState` |
| 404 | `Not found` with "Voltar para Hoje" |
| Error | `Alert` (destructive) with the API's message and "Tentar de novo" |
| Offline | the shell's banner; concluding needs the signal |

## Responsive

360 px is the design: the items full width at 56 px, the sticky bar with two buttons `flex-1 h-11` and the safe-area padding, `scroll-margin-bottom` on the rows. The breadcrumb is the single link "Hoje" (for who reached it from Hoje) or "Execuções" (for who reads the list). From 768 px, `max-w-2xl` and the buttons in the header.

## Accessibility

- The checklist is a `fieldset` with the legend "Marque o que você fez"; each `Checkbox` is labelled by its item; the count is a polite status.
- The state of a concluded item is a word and an icon ("Marcado", "Não marcado"), not only a color or a tick.
- The dialog's list of unchecked items is a real list; focus starts on "Cancelar" and returns to "Concluir rotina" on closing.
- `h1` the title; `h2` "Marque o que você fez" and "Observações desta rotina".

## Acceptance criteria covered

**AC-25** (checks two of three items and concludes: the run is Feita at that time; "Ovos" is the unchecked item the report lists), **AC-27** (a past run shows "Não feita"; concluded the next day it shows "Feita em … (atrasada)"; concluding twice gets `run_concluded`), **AC-28** (the run keeps the old title and items).

## Open points

- Decided (Q132, 14.1): a past run not concluded is reachable by the employee only through a link; `GET /routine-runs/mine` answers today's runs.
