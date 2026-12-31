# Registrar ou editar observação

**Route:** `/tarefas/observacoes/nova` (new, in steps; the link parameters `setor`, `tarefa`, `execucao`, `situacao`, `fiz` answer what they can; `ver` is the view of the round to go back to) and `/tarefas/observacoes/{id}/editar` (edit, one page) · **Layout:** App · **Phone-first** (6.22) for the new one; the edit page is desktop-first · **Users:** who does the round, the responsible of a task or of a routine's run, the manager · **Permission to open:** new, owner or `observation:create`; with `tarefa` or `execucao`, also a responsible of that task or run (no permission); edit, owner or `observation:update`

Rules: `backend/crates/tasks/docs/observations.md` (Observation, A finding opens a task, The sector's score, Usecases), `backend/crates/tasks/docs/attachments.md`, `backend/crates/tasks/docs/routines.md` (Concluding a run), tasks-and-routines **AC-14**, **AC-17**, **AC-20**, decision 11. Patterns: `design-system.md` 6.20, 6.3, 6.9 (inspection), 6.12, 7.5, 8, 9, 6.17 (`attachments.md`).

## Purpose

Record what was seen or done: where, how serious, what it is, with photos and videos, and, when it needs an action, the task that will fix it. It is the screen the team will use most on the phone, outdoors, with one hand: few choices per screen, big targets, nothing typed twice.

One form serves three places: the **inspection** (a sector of the round), a **task** (what the responsible did or found), and a **routine's run** (a "Feito" with photos). The context changes only the sector's rule and the default situation.

## Context

| Link | Context | Sector | Default situation | Where it goes after saving, without files |
|---|---|---|---|---|
| `?setor={id}` | inspection | the one in the link, locked | none | the round, on the sector it was saved in: `/tarefas/vistoria?setor={id}`, with the `ver` of the link (`inspection-round.md`) |
| no parameter | inspection | chosen in step 1 | none | the same |
| `?tarefa={id}` | task nº N | the task's sector, if it has one; optional | none | `/tarefas/{id}` |
| `?execucao={id}` | run of a routine | the run's sector; chosen by the person when it has none or it was removed; required | **Feito** | `/tarefas/execucoes/{id}` |

With files, it goes to the observation's page in every context, because that is where they are sent (`attachments.md`); from the round the address takes `setor` and `ver` along, for the way back (`observation.md`). **Cancelar** goes to the same place as saving without files, on the sector of the link.

**`fiz`** (only with `execucao`; ids of the run's items separated by commas) comes from "Registrar em uma observação" of the run's page (`routine-run.md`): the text opens as "Fiz também: Água, Ovos", with the items of the link that the concluded run does not have, in the run's order. That link also carries `etapa=1`, so the person reads the text before going on, though every question is already answered. Once saved, the marks the device kept for that run are cleared, so its page no longer shows the notice.

Under the `h1` "Nova observação" a line of `text-muted-foreground` says where it belongs: "Na vistoria de hoje" · "Na tarefa nº 7: Trocar lâmpada da moega" · "Na rotina Tratar as galinhas, 17/10/2026". With `tarefa` or `execucao` the screen reads that record first (`GET /tasks/{id}` or `GET /routine-runs/{id}`); one the person cannot read answers 403 and the screen shows `ForbiddenState`; a run that does not exist shows `Not found` with "Voltar para Hoje", and a sector of the link that does not exist shows it with "Voltar para Vistoria".

## Steps (new)

Largest regular branch: 10 questions (setor, ponto, situação, o que foi visto, a data, the files, and the four of the task), so a step form of up to 3 steps (6.20). The optional steps always come last.

| # | `id` and name | Questions (labels) | Shows when | `optional` | API fields it holds |
|---|---|---|---|---|---|
| 1 | `observacao` · A observação | Setor · Ponto (opcional) · Situação · O que você viu ou fez · "Foi em outro dia?" (a closed `Collapsible`, 1 question) | always | no | `sector_id`, `point`, `situation`, `text`, `date` |
| 2a | `tarefa-obrigatoria` · Tarefa para resolver | "Abrir uma tarefa para resolver isso" (checked and locked) · O que precisa ser feito · Responsáveis · Prazo (opcional) · Prioridade | situation is Grave | no | `action.title`, `action.responsible_ids`, `action.deadline`, `action.priority` |
| 2b | `tarefa` · Tarefa (opcional) | "Abrir uma tarefa para resolver isso" · and, when checked, the four above | situation is Leve or Média | yes | the same |
| 3 | `arquivos` · Fotos e vídeos (opcional) | the three buttons and the list (`attachments.md`) | always | yes | none (the files go after the observation is saved) |

So an OK or a Feito observation has 2 steps (1, 3); a Leve or Média one has 3 (the middle one is optional and short while the box is unchecked); a Grave one has 3. The progress recounts at once when the situation changes ("Agora são 3 etapas."). The saving verb is on the last step, **"Registrar observação"**, pending "Registrando…". No `Conferir`: what the person typed is what is saved.

```mermaid
flowchart TD
    A["/tarefas/observacoes/nova (setor, tarefa ou execucao)"] --> B["Etapa 1: A observação"]
    B -->|"Continuar, situação OK ou Feito"| F["Fotos e vídeos (opcional)"]
    B -->|"Continuar, Leve ou Média"| T["Tarefa (opcional)"]
    B -->|"Continuar, Grave"| TO["Tarefa para resolver (obrigatória)"]
    T --> F
    TO --> F
    F -->|"Registrar observação"| P["POST /observations"]
    P -->|"201, sem arquivos"| R["toast e volta ao contexto"]
    P -->|"201, com arquivos"| U["toast e a página da observação, que envia cada arquivo"]
    P -->|"422 com campo"| E["volta à etapa do campo"]
```

- **`formId`** `observacao:{contexto}` where the context is `vistoria`, `tarefa:{id}`, or `execucao:{id}` (a draft belongs to its record, 6.20). `draftVersion` 1. **Sensitive:** the files (`file: true`). `hasPreset` is true when `setor`, `tarefa`, `execucao`, or `situacao` is in the link.
- **It opens** on step 1 (the situation and the text are always empty).
- **There is no "Registrar e adicionar outra"** in the form: the photos are sent after saving, on the observation's page. From the round the next observation in the same sector is one tap on its row.
- **Phone:** the standard 6.20 layout. The step 1 radio for the situation is a grid (below); the text area is 4 rows; nothing needs scrolling sideways.

## Layout

Step 1, phone (360 px), from the round:

```
+--------------------------------+
| Nova observação                |
| Na vistoria de hoje            |
| Etapa 1 de 2    [ X Cancelar ] |
| [██████████░░░░░░░░░░]         |
| A observação                   |
|                                |
| Setor                          |
| Galinheiro · Barracão  Trocar  |  locked line
| Ponto (opcional)               |
| [ telhado                    ] |
| Situação                       |
| [ OK ][ Feito ]                |
| [ Leve ][ Média ][ Grave ]     |
| O que você viu ou fez          |
| [ Goteira sobre os sacos     ] |
| [ de adubo                   ] |
| > Foi em outro dia?            |
|--------------------------------|
|              [   Continuar   ] |
+--------------------------------+
```

The situation (`RadioGroup`, one tab stop, arrow keys) is a 6-column grid of bordered options at 48 px: **OK** and **Feito** take three columns each on the first row; **Leve**, **Média**, **Grave** take two each on the second row. Each option has its icon and word (6.9: OK `CheckCircle2`, Feito `CheckCheck`, Leve `CircleAlert`, Média `TriangleAlert`, Grave `OctagonAlert`); the selected one has a `primary` border, a tinted background, and a `Check`. Under the group a line explains the chosen one (`FieldDescription`): "OK: o que está bom." · "Feito: algo que foi feito, não um problema." · "Leve: arrumar, capinar." · "Média: sujeira acumulada, quebra, goteira." · "Grave: risco de acidente, perda de grão, máquina parada."

Step 2 (Grave), phone:

```
| Etapa 2 de 3                   |
| Tarefa para resolver           |
| Uma observação grave sempre    |
| abre uma tarefa.               |
| [x] Abrir uma tarefa para      |
|     resolver isso   (bloqueado)|
| O que precisa ser feito        |
| [ Consertar o telhado        ] |
| Responsáveis                   |
| [ João Silva, Pedro Lima   v ] |
| Quem cuida do setor vem marcado|
| Prazo (opcional)               |
| [ 18/10/2026 ] [cal]           |
| Prioridade                     |
| (•) Alta ( ) Média ( ) Baixa   |
| Sugerida pela situação.        |
```

Step 3, phone: see `attachments.md` (the three buttons, the counter, the list).

After saving with files, the person goes to the observation's page, which sends them (`attachments.md`, Sending).

## Components

`PageHeader` with `Breadcrumb` (hidden: `Cancelar` is the way out, 6.20), `StepForm`, `Field`, `SectorCombobox` (local to `features/tasks`: a combobox of the sectors grouped by área, searchable, opening as a bottom `Sheet` on phones; 6.12), `Input`, `RadioGroup` (the situation, priority), `Textarea`, `Collapsible`, `DateInput`, `Checkbox`, `MemberCombobox`, `MediaChooser` (`attachments.md`), `ConfirmDialog`, `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Setor | `SectorCombobox`; with a preset it is a locked line "Galinheiro · Barracão" and a `link` "Trocar" that unlocks the combobox. Inspection and run: "Setor"; task: "Setor (opcional)" and a clear button | inspection and run: yes | the link's, else empty (task and run: their record's) | "Escolha o setor." · "Escolha um setor ativo." | `sector_id` |
| Ponto (opcional) | `Input`, up to 200 characters, placeholder "Ex.: telhado", helper "Onde no setor: telhado, portão, a Mulk." | no | empty | "Use até 200 caracteres." | `point` |
| Situação | `RadioGroup` grid above | yes | `done` for a run; else none | "Escolha a situação." | `situation` (`ok`, `done`, `minor`, `moderate`, `severe`) |
| O que você viu ou fez | `Textarea`, 4 rows, no limit shown (10.000 at most), `enterkeyhint="enter"` (a line break; step 1 continues with its button), placeholder "Ex.: Goteira sobre os sacos de adubo" | yes | empty | "Descreva o que foi visto." · "Use até 10.000 caracteres." | `text` |
| Foi em outro dia? | `Collapsible` (closed; opens by itself with a value or an error) holding `DateInput` "Data da observação", helper "Use para registrar depois algo que foi visto em outro dia." | no | today (not sent while untouched: the API uses today in Brasília time) | "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." | `date` (`yyyy-MM-dd`) |
| Abrir uma tarefa para resolver isso | `Checkbox` | Grave: always on and disabled with "Uma observação grave sempre abre uma tarefa."; Leve and Média: optional | unchecked (Grave: checked) | "Uma observação grave precisa de uma ação." (from the API) | decides whether `action` is sent |
| O que precisa ser feito | `Input`, up to 200 characters | when the box is checked | empty | "Informe a ação." | `action.title` |
| Responsáveis | `ResponsibleCombobox` `multiple`, 1 to 10 (#77, `employee-responsibles.md`; any member reads `GET /tasks/people`, ADR 0021 Delta 2 D-1) | when the box is checked | the sector's caretakers (marked, with the helper "Quem cuida do setor vem marcado."); none when the sector has none or there is no sector | "Escolha pelo menos um responsável." · "Escolha um membro ou um funcionário atual da companhia." | `action.responsibles` (`[{ kind, id }]`; `action.responsible_ids` in the fallback; same shape and checks as `POST /tasks`, ADR 0021 Delta 2 D-5) |
| Prazo (opcional) | `DateInput`; a past date shows "Esta data já passou. A tarefa nasce atrasada." (a helper, not an error) | no | empty | "Data inválida. Use dd/mm/aaaa." | `action.deadline` |
| Prioridade | `RadioGroup` Alta, Média, Baixa | when the box is checked | by the situation: Grave → Alta, Média → Média, Leve → Baixa, with the helper "Sugerida pela situação." until the person chooses | "Escolha a prioridade." | `action.priority` |

- **The situation changes the steps.** Choosing Leve, Média, or Grave adds the task step; choosing OK or Feito removes it. A value typed in a step that goes away stays in the form and is not sent (6.20). Changing between Leve, Média, and Grave resets "Prioridade" to the new suggestion unless the person had chosen one.
- **Changing the sector** (step 1) replaces the caretakers marked in "Responsáveis" only if the person has not touched that field.
- **The task a finding opens** has the observation's área and setor, the requester is the author, and it is numbered by the company (`observations.md`). The consequence is one line at the end of step 2: "Ao registrar, abrimos uma tarefa para {responsáveis} e ela aparece em Minhas tarefas deles."
- **The responsibles' picker** reads `GET /member-names`, which any member can read (Q124, 14.1), so the person who does the round needs no `member:read`. If the sector has caretakers they are marked by default (the API takes the caretakers when `responsible_ids` is not sent).
- **No photo and no signal at the moment** (decision 11): the person records the observation later and sets "Foi em outro dia?"; the photo is added on the observation's page afterwards (`attachments.md`).

## Actions (new)

| Action | What it does | Call |
|---|---|---|
| Continuar, Voltar, Cancelar | as 6.20 | none |
| Registrar observação | saves the observation (and its task) | `POST /observations` (`tasks_observation_register`) with `sector_id`, `point`, `text`, `situation`, `date` (only if changed), `task_id` or `routine_run_id` (from the link), `action: { title, responsible_ids, deadline, priority }` (only when the box is checked) → 201 with the observation and `opened_task` |
| Send the files | on the observation's page, one request per file, one at a time | `POST /observations/{id}/attachments` (`attachments.md`) |

On 201 without files: toast "Observação registrada." (with a task: "Observação registrada. Tarefa nº 13 aberta.") and the person goes to the context's page. With files: the same toast, and the observation's page. Files that were refused do not count: with nothing else to send it is as without files. The draft is cleared on the 201, not after the files. Who left the form before the answer gets a toast that stays: "As fotos e os vídeos da observação ainda não foram enviados. Abra a observação para enviar.", with "Abrir observação" (`attachments.md`).

**Errors and where they go:**

| Answer | Where it shows |
|---|---|
| 422 `invalid` on `sector_id`, `point`, `text`, `situation`, `date` | under the field in step 1 (`date` opens the collapsible) |
| 422 `invalid` on `action` ("Uma observação grave precisa de uma ação.") | under the checkbox, step 2a |
| 422 `invalid` on `action.title`, `action.responsibles` (or `action.responsible_ids`), `action.deadline`, `action.priority` | under the field in step 2 |
| 422 `invalid` on `action` ("Só uma observação leve, média ou grave abre uma tarefa.") | cannot happen (the step is removed for OK and Feito); if it does, an `Alert` at the top |
| 404 `not_found` with no field (the task, run, or sector no longer exists) | `Alert` (destructive) at the top of the last step with the API's message and the button "Atualizar listas" |
| 403 `forbidden` | `Alert` (destructive) at the top of the step with the API's message |
| 409 `conflict` | toast with the API's message; what was typed stays |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top of the last step, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the last step, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver observações" (only with `observation:read`), or "Ver a tarefa" / "Ver a rotina" in the observation of a task or run, in another tab, and the button "Registrar outro"; what was typed stays |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/observations` and the task or the run, when the observation is of one.
- The task a finding opens is saved with it, so it is opened once too.
- After a lost answer or an earlier record the observations and the tasks are read again.

## Edit (one page)

`/tarefas/observacoes/{id}/editar`, template Form (`max-w-2xl`), sections as `h2`: **A observação** (Setor, Ponto, Situação, Data da observação shown as a normal `DateInput`, O que você viu ou fez) and, when the observation has not opened a task yet and its situation is Leve, Média, or Grave, **Tarefa para resolver** (the same four questions and the box). An observation that **already opened a task** shows instead a `LabeledValue` "Tarefa aberta": the number, title, status badge, responsibles, and deadline as they are now, with a link to the task, and the line "Mudar a situação da observação não muda a tarefa." The sector is required, except on a task. Not editable here: where it belongs (inspection, task, or run), its author, and the files (they are managed on the observation's page). `FormActions` "Cancelar" and "Salvar", which go back to the observation with the `setor` and the `ver` of the address (who came from the round); `PATCH /observations/{id}` with the changed fields (`tasks_observation_update`); toast "Alterações salvas.". A Grave observation with no task yet must send `action` ("Uma observação grave precisa de uma ação."). 409 `conflict`: `Alert` with "Atualizar". Without `observation:update` the route is a `ForbiddenState`.

## States and texts

| State | What the user sees |
|---|---|
| Loading the context or the sector | `Skeleton` where the line goes; the form is usable |
| Submitting | "Registrando…" with `Spinner`; every control disabled |
| The record of the link is not found / not allowed | `Not found` / `ForbiddenState` |
| Offline | the shell's banner; saving needs the signal |
| Leaving by a link, the menu, the browser's Back, another company or "Sair" | asks first (`useLeaveGuard`) when something would be lost: files chosen, which no draft holds, or what was typed in a form opened with a parameter, which has no draft. "Sair sem registrar a observação?", with "As fotos e os vídeos que você escolheu serão perdidos.", "O que você digitou e as fotos e os vídeos que você escolheu serão perdidos." or "O que você digitou será perdido."; "Continuar editando" / "Sair desta tela". Refused files alone do not ask, and going back a step never does. While it saves: "Sair antes de terminar de salvar?" (6.3) |
| Success | toasts above |

## Responsive

360 px is the design: one column, 44 px controls, the situation grid, the bar with `Voltar` and `Continuar`. From 768 px the same steps with the step list (6.20) and the situation as one row of five options.

## Accessibility

6.20 in full. The situation is a `fieldset` with a legend, a real radio group, and the explanation tied by `aria-describedby`; selection is shown by border, tint, and `Check`, not by color alone. The locked checkbox of a Grave observation uses `aria-disabled="true"` (not `disabled`) so it stays in the tab order and its reason ("Uma observação grave sempre abre uma tarefa.", tied by `aria-describedby`) is read when it gets focus. The files' step follows `attachments.md`.

## Acceptance criteria covered

**AC-14** (the date today, the author the caller; "Descreva o que foi visto."; "A data não pode ser no futuro."), **AC-17** (a Grave must open a task: the step cannot be left empty; the priority from the situation; the caretakers by default; "Só uma observação leve, média ou grave abre uma tarefa." is prevented by the step), **AC-20** (the files go after the observation, each in its own request).

## Open points

- Decided (14.1): no one-tap "Tudo certo" for now (Q126); the author cannot edit his own observation without `observation:update` (Q128).
- The draft of the step form holds the text of the observation (not a `sensitive` field: free text is kept, 6.20); the photos never.
- "Registrar em uma observação" and `fiz` were not in the first design (2026-12-31).
