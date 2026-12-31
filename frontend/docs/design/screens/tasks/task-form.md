# Registrar ou editar tarefa

**Route:** `/tarefas/nova` (new, in steps) and `/tarefas/{id}/editar` (edit, one page) · **Layout:** App · **Desktop-first** (the clerk who types the requests that arrive by phone or WhatsApp); it works at 360 px like every screen · **Users:** the office clerk, the owner or manager · **Permission to open:** new, owner or `task:create`; edit, owner or `task:update`

Rules: `backend/crates/tasks/docs/tasks.md` (Task, Number, Usecases: register, update, Errors), `backend/crates/tasks/docs/areas-and-sectors.md`, tasks-and-routines **AC-1**, **AC-2**, **AC-8**. Patterns: `design-system.md` 6.3, 6.20, 6.12, 7.5, 8, 9.

## Purpose

Register a task: what must be done, where, who does it, by when, and how urgent. The clerk types it from a message he received; the manager gives one on the spot. The task gets the company's next number and the status A fazer, and shows in the Minhas tarefas of each responsible.

Editing changes the data of a task that already exists. It never changes the status (that is the buttons of `task-status-dialogs.md`) nor the number.

## Steps (new)

The largest regular branch has 8 questions (título, área, setor, descrição, responsáveis, prazo, prioridade, quem pediu, plus the closed "Anotações"), so it is a step form (6.20) of 2 steps, no review (two data steps; what the person typed is what is saved).

| # | Step | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | A tarefa | Tarefa · Área · Setor (opcional) · Descrição (opcional) | always | `title`, `area_id`, `sector_id`, `description` |
| 2 | Quem e quando | Responsáveis · Prazo (opcional) · Prioridade · Quem pediu · Anotações (opcional, in a closed `Collapsible`, 1 question) | always | `responsible_ids`, `deadline`, `priority`, `requester_id`, `notes` |

```mermaid
flowchart TD
    A["/tarefas/nova"] --> B["Etapa 1: A tarefa"]
    B -->|"Continuar: título e área válidos"| C["Etapa 2: Quem e quando"]
    C -->|"Voltar"| B
    C -->|"Registrar tarefa"| D["POST /tasks"]
    D -->|"201"| E["toast e /tarefas/{id} (ou a mesma tela, em Registrar e adicionar outra)"]
    D -->|"422 com campo"| F["volta à etapa do campo"]
    D -->|"404 sem campo"| G["Alert no topo da etapa 2: Atualizar listas"]
```

- **No `Conferir`.** The consequence is one line in step 2, above the buttons: "A tarefa recebe o próximo número e aparece em Minhas tarefas dos responsáveis com acesso." (#77)
- **`formId`** `tarefa`, `draftVersion` 1. **Sensitive:** none (titles, texts, ids). No link presets, so a saved draft always restores.
- **Opens** on the first step with a required question empty: step 1 for a new entry.
- **Phone:** the standard 6.20 layout; every field full width, 44 px; the bar with `Voltar` and `Continuar` sticky.
- **Registrar e adicionar outra** (`another`): the clerk registers several requests in a row (at the start, the six open tasks of the sheet are typed again). It saves, keeps **Área** and **Quem pediu**, clears the rest (priority back to Média), and reopens on step 1; announcement "Tarefa registrada. Formulário limpo. Etapa 1 de 2."

## Layout

Step 1, desktop (`max-w-2xl`):

```
+------------------------------------------------------------------+
| Tarefas / Nova tarefa                                            |
| Nova tarefa                                                      |
|  (1) A tarefa --- ( 2 ) Quem e quando                            |
| Etapa 1 de 2                                      [ X Cancelar ] |
| A tarefa                                                         |
|                                                                  |
| Tarefa                                                           |
| [ Trocar lâmpada da moega                              ]         |
| Área                          Setor (opcional)                   |
| [ Silos e Armazenagem   v ]   [ Moega 2                    v ]   |
| Descrição (opcional)                                             |
| [                                                          ]     |
|                                                                  |
|                                                  [ Continuar ]   |
+------------------------------------------------------------------+
```

Step 2, phone (360 px):

```
+--------------------------------+
| Nova tarefa                    |
| Etapa 2 de 2    [ X Cancelar ] |
| [████████████████████]         |
| Quem e quando                  |
|                                |
| Responsáveis                   |
| [ João Silva, Pedro Lima    v ]|
| Prazo (opcional)               |
| [ 20/10/2026 ] [cal]           |
| Prioridade                     |
| (•) Alta ( ) Média ( ) Baixa   |
| Quem pediu                     |
| [ Ana Souza                 v ]|
| > Anotações (opcional)         |
| A tarefa recebe o próximo      |
| número e aparece nas tarefas   |
| de quem for responsável.       |
|--------------------------------|
| [  Voltar  ] [Registrar tarefa]|
+--------------------------------+
```

## Components

`PageHeader` with `Breadcrumb`, `StepForm` (6.20), `Field`/`FieldGroup`, `Input`, `Textarea`, `AreaSelect` (a `Select` of the company's areas), `SectorSelect` (a `Select` of the area's sectors), `MemberCombobox` (multiple, `max` 10; and single for "Quem pediu"; 6.12), `RadioGroup` (priority, three options), `DateInput`, `Collapsible`, `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tarefa | `Input`, up to 200 characters, `autocomplete="off"`, `enterkeyhint="next"` | yes | empty | "Informe a tarefa." · "Use até 200 caracteres." | `title` |
| Área | `AreaSelect`; placeholder "Escolha a área" | yes | empty (with a single area, it is preselected) | "Escolha uma área ativa." | `area_id` |
| Setor (opcional) | `SectorSelect` of the chosen area's sectors; placeholder "Sem setor"; disabled until an area is chosen, with the helper "Escolha a área primeiro." | no | empty | "Escolha um setor ativo desta área." | `sector_id` |
| Descrição (opcional) | `Textarea`, 3 rows, no limit shown (10.000 at most) | no | empty | "Use até 10.000 caracteres." | `description` |
| Responsáveis | `ResponsibleCombobox` `multiple`, 1 to 10 (members and current employees, "sem acesso" marked; `employee-responsibles.md`, #77); chips of the chosen labels | yes | empty | "Escolha pelo menos um responsável." · "Escolha no máximo 10 responsáveis." · "Escolha um membro ou um funcionário atual da companhia." | `responsibles` (`[{ kind, id }]`) |
| Prazo (opcional) | `DateInput` (7.5); any date | no | empty | "Data inválida. Use dd/mm/aaaa." | `deadline` (`yyyy-MM-dd`) |
| Prioridade | `RadioGroup`: Alta, Média, Baixa (bordered options, 44 px) | yes | Média | "Escolha a prioridade." | `priority` (`high`, `medium`, `low`) |
| Quem pediu | `MemberCombobox` single | yes | the person registering | "Escolha um membro da companhia." | `requester_id` |
| Anotações (opcional) | `Textarea` inside the `Collapsible` "Anotações (opcional)", 3 rows, no limit shown (10.000 at most); the collapsible opens by itself with a value or an error | no | empty | "Use até 10.000 caracteres." | `notes` |

- **Changing the area clears the sector** (the API wants a sector of that area) and a polite status says "O setor foi limpo." only when a sector was chosen.
- **A past deadline** is allowed and makes the task Atrasada at once; a helper appears under the field when the date is before today: "Esta data já passou. A tarefa será registrada como atrasada." (not an error).
- **No areas yet:** the "Área" field is replaced by an `Alert` (info) "A companhia ainda não tem áreas. Cadastre as áreas para registrar tarefas." with the button "Cadastrar áreas" (to `/tarefas/areas`) for who holds `sector:create` or is an owner, or "Peça a um dono para cadastrar as áreas." for the others; `Continuar` of step 1 stays blocked by the area's own validation.
- **People pickers:** "Responsáveis" and "Quem pediu" read `GET /member-names`, which any member can read (Q124, 14.1), so the clerk who registers tasks needs no `member:read`.
- **The responsible who is chosen is not warned about:** there is no message to a responsible in this version (tasks Pending 2); the helper under "Responsáveis" is "Quem tem acesso vê a tarefa em Minhas tarefas. Quem está sem acesso não recebe aviso: combine com a pessoa." When every chosen person is "sem acesso", the status note of `employee-responsibles.md` appears (#77).

## Actions (new)

| Action | What it does | Call |
|---|---|---|
| Continuar, Voltar, Cancelar | as 6.20 | none |
| Registrar tarefa | on 201: toast "Tarefa registrada.", goes to `/tarefas/{id}` for who may read it, else to `/tarefas/minhas` | `POST /tasks` (`tasks_task_register`) with `title`, `description`, `notes`, `area_id`, `sector_id`, `requester_id`, `responsible_ids`, `priority`, `deadline` (fields left empty are not sent) → 201 with the task, number included |
| Registrar e adicionar outra | saves, toast, resets as said above | `POST /tasks` |

**Errors and where they go** (`apiErrors`):

| Answer | Where it shows |
|---|---|
| 422 `invalid` on `title`, `description`, `notes`, `area_id`, `sector_id`, `responsible_ids`, `deadline`, `priority`, `requester_id` | under the field (AC-2); the person returns to its step, the step is marked, a polite status says so (6.20) |
| 404 `not_found` with no `field` (an area, sector, or member that no longer exists) | `Alert` (destructive) at the top of step 2 with the API's message and the button "Atualizar listas"; the pickers are read again and a chosen option that no longer exists is cleared |
| 403 `forbidden` | `Alert` (destructive) at the top of the step with the API's message |
| 409 `conflict` | toast with the API's message; what was typed stays |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top of the last step, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the last step, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver tarefas" (without `task:read`, "Ver minhas tarefas"), in another tab, and the button "Registrar outro"; what was typed stays |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/tasks`.
- "Registrar outro" after "Registrar e adicionar outra" clears the form for another; otherwise it goes to the task.
- After a lost answer or an earlier record the tasks are read again.

## Edit (one page, 6.20 `mode="page"`)

`/tarefas/{id}/editar`, template Form (`max-w-2xl`). The sections are the steps' names as `h2`, with a `Separator`; the same definitions, the same fields, the same messages. Above them, a read-only block of `LabeledValue`s: "Número" (nº 12), "Status" (the badge, with the sentence "Para iniciar, concluir, cancelar ou reabrir, use os botões da tarefa." and a `link` "Voltar para a tarefa"), and, for a task a finding opened, "Origem". `FormActions`: "Cancelar" and "Salvar".

- **Only what changed is sent**: `PATCH /tasks/{id}` with the dirty fields (`tasks_task_update`); a save with nothing changed sends nothing and the toast is still "Alterações salvas.".
- **The task's area was removed:** "Área" shows its name followed by "(removida)" as the current value; the person need not change it to save other fields; to change it he chooses an active area ("Escolha uma área ativa." if the API refuses).
- **A task without an area:** "Área (opcional)" starts empty and the other fields can be saved without choosing one; once chosen, the area can change but not be removed.
- **A former member** among the responsibles or as the requester stays as a chip "Pedro (não é mais membro)" until the person removes it; he cannot be added again (AC-8). A terminated or purged employee among the responsibles does the same, as "Pedro (desligado)" or "Funcionário removido" (#77, `employee-responsibles.md`). The save is blocked by "Escolha pelo menos um responsável." if nobody who is a member remains.
- **409 `conflict`** (the task changed at the same time): `Alert` (destructive) at the top of the form with the API's message and "Atualizar", which loads the task again (the party specs' rule, section 9).
- **Without `task:update`** the route is a `ForbiddenState`; the responsible with no permission never reaches it.
- **Dirty form:** `Cancelar` asks "Descartar as alterações?" (6.3); no draft on the edit page (6.20).

## States and texts

| State | What the user sees |
|---|---|
| Loading the lists (areas, sectors, members) | the fields show a `Skeleton` for their options; the step is usable |
| Loading the task (edit) | skeleton blocks for the sections |
| Submitting | "Registrando…" / "Salvando…" on the button with `Spinner`; every control disabled |
| Task not found / no permission | `Not found` (6.7) / `ForbiddenState` |
| Error loading a list | the field says "Não foi possível carregar. Tentar de novo." (6.12) |
| Success | toast "Tarefa registrada." · "Alterações salvas." |

## Accessibility

Everything of 6.20 (progress, focus on the step's heading on a touch screen, polite statuses, `Enter` continues). The chips of "Responsáveis" are a list with a remove button each ("Remover João Silva dos responsáveis"). The priority is a real radio group with a legend. The helpers and the area-cleared status are tied with `aria-describedby` or `role="status"`.

## Acceptance criteria covered

**AC-1** (the number, status A fazer, the requester, and the responsibles' Minhas tarefas), **AC-2** (the four messages, under their fields), **AC-8** (a former member cannot be named; he stays visible on an edit).

## Open points

- The default priority Média is the API's (`Medium` when not sent).
