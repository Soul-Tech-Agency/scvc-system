# Mudar o status de uma tarefa (dialogs)

**Not a route.** Four dialogs and one menu item that change a task's status: "Iniciar", "Concluir", "Cancelar tarefa", "Reabrir", and "Voltar para A fazer". They are opened from Minhas tarefas, the task page, and the row menu of the tasks list, and from the cards of Hoje when one is added. · **Phone-first** (6.22) · **Users:** the responsible (start, conclude, back to A fazer), the owner or `task:update` (everything) · **Permission:** see the table

Rules: `backend/crates/tasks/docs/tasks.md` (Status changes, The responsible's own tasks), tasks-and-routines **AC-4**, **AC-5**, **AC-7**, **AC-9**. Patterns: `design-system.md` 6.4, 6.5, 6.8, 7.5, 9.

## Who sees which action

| Action | Task status now | Who | Dialog |
|---|---|---|---|
| Iniciar | A fazer | owner, `task:update`, or a responsible of the task | `simple` `ConfirmDialog` |
| Concluir | A fazer or Em andamento | owner, `task:update`, or a responsible | `Dialog` with the date |
| Voltar para A fazer | Em andamento | owner, `task:update`, or a responsible | `simple` `ConfirmDialog` |
| Cancelar tarefa | A fazer or Em andamento | owner or `task:update` | `Dialog` with the reason |
| Reabrir | Concluída or Cancelada | owner or `task:update` | `simple` `ConfirmDialog` |

A button for an action the person may not do is not drawn (section 8). A Concluída task cannot be canceled: "Cancelar tarefa" is not offered for it (the API answers `task_concluded`; to cancel, reopen first). The person who is a responsible and holds no permission sees the first three only, on his own tasks.

One tap plus one confirmation: tapping the button opens the dialog and the dialog's button does it (AC-9). The words of the confirm button repeat the action ("Iniciar", "Concluir tarefa", "Voltar para A fazer", "Cancelar tarefa", "Reabrir tarefa"). The dismiss button is "Cancelar", except in the dialog that cancels the task, where the business also calls the action "Cancelar" and the dismiss is "Voltar" (6.5), so the two words never sit side by side.

## Iniciar

`ConfirmDialog` `simple`. Title "Iniciar a tarefa nº 12?"; text "{título}. Ela passa para Em andamento."; buttons "Cancelar" and "Iniciar" (pending "Iniciando…"). Call `POST /tasks/{id}/status` with `{ status: "in_progress" }` (`tasks_task_change_status`). Success: the dialog closes and a toast says "Tarefa iniciada."

## Concluir

A `Dialog` with one fact and one optional field.

```
+------------------------------------------------+
| Concluir a tarefa nº 12?                  [x]  |
| Trocar lâmpada da moega                        |
|                                                |
| Concluída em 17/10/2026 (hoje)   [ Outra data ]|
|                                                |
|               [ Cancelar ] [ Concluir tarefa ] |
+------------------------------------------------+
```

- The line "Concluída em {data de hoje} (hoje)" is plain text (`LabeledValue`), with a `link` `Button` "Outra data". Tapping it replaces the line by a `DateInput` ("Concluída em", 7.5) prefilled with today; the maximum is today.
- The date is **not sent while the person did not touch it**: `{ status: "done" }` only, so the API uses today in Brasília time (AC-4). Sent only after "Outra data": `{ status: "done", concluded_on: "2026-10-16" }`.
- Validation: a date after today is refused on the field: "A data de conclusão não pode ser no futuro." (the API's `invalid` on `concluded_on` shows in the same place; if the field is still hidden, it is revealed and focused). An empty or malformed date: "Data inválida. Use dd/mm/aaaa."
- Buttons "Cancelar" and "Concluir tarefa" (pending "Concluindo…"). Success: toast "Tarefa concluída." The footer note that the date cannot be changed afterwards is the line under the field: "Para corrigir a data depois, reabra a tarefa e conclua de novo." (only when "Outra data" is open).
- To fix a conclusion's date later: reopen and conclude again (rule of the module).

## Voltar para A fazer

`ConfirmDialog` `simple`. Title "Voltar a tarefa nº 12 para A fazer?"; text "{título}. Ela deixa de estar Em andamento."; buttons "Cancelar" and "Voltar para A fazer" (pending "Voltando…"). Call `{ status: "to_do" }`. Success toast "Tarefa voltou para A fazer."

## Cancelar tarefa

A `Dialog` (it has a field), owner or `task:update` only.

```
+------------------------------------------------+
| Cancelar a tarefa nº 12?                  [x]  |
| Ela sai das tarefas abertas e do % no prazo.   |
| Você pode reabrir depois.                      |
|                                                |
| Motivo do cancelamento                         |
| [______________________________________]       |
| [______________________________________]       |
|                                                |
|                 [ Voltar ] [ Cancelar tarefa ] |
+------------------------------------------------+
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Motivo do cancelamento | `Textarea`, 3 rows, no limit shown (10.000 at most), autofocus | yes | empty | "Informe o motivo do cancelamento." · "Use até 10.000 caracteres." | `reason` |

Call `POST /tasks/{id}/status` with `{ status: "canceled", reason }`. The confirm button is `destructive` ("Cancelar tarefa"; pending "Cancelando…"). Success: toast "Tarefa cancelada."; the task keeps its number and stays in the history. A 422 `task_concluded` (the task was concluded by someone else meanwhile) shows its message in an `Alert` inside the dialog, "Uma tarefa concluída não pode ser cancelada. Reabra a tarefa antes.", with the button "Fechar"; the page reads the task again.

## Reabrir

`ConfirmDialog` `simple`. Title "Reabrir a tarefa nº 12?". Text by the status it leaves: from Concluída, "{título}. Ela volta para A fazer e a data de conclusão é apagada."; from Cancelada, "{título}. Ela volta para A fazer e o motivo do cancelamento é apagado." Buttons "Cancelar" and "Reabrir tarefa" (pending "Reabrindo…"). Call `{ status: "to_do" }`. Success: toast "Tarefa reaberta."

The API also allows reopening straight to Em andamento; the screen reopens to A fazer and the person taps "Iniciar" if it is already under way. One decision fewer on the phone (decided, Q129, 14.1).

## Errors (all five)

| Answer | Where it shows |
|---|---|
| 422 `invalid` on `concluded_on` | under the date (revealed if hidden) |
| 422 `invalid` on `reason` | under "Motivo do cancelamento" |
| 422 `task_concluded` | `Alert` inside the cancel dialog (above) |
| 403 `forbidden` (the person lost the right, or is no longer a responsible) | toast "Você não tem permissão para esta ação."; the dialog closes and the page reads the task again; the member's permissions are refreshed (section 8) |
| 404 `not_found` | the dialog closes; the page shows "Registro não encontrado" (6.7) |
| 409 `conflict` (the task changed at the same time) | `Alert` inside the dialog with the API's message and the button "Atualizar", which closes the dialog and reads the task again |
| network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the dialog stays open |
| any other | toast with the API's message |

## After a change

The queries of Minhas tarefas, Hoje, the tasks list, the task page, and the month's summary are invalidated. Focus: from a card, it goes to the next card's title (or the group heading, or the page heading when the list is empty); from the task page, to the page heading. A polite status says the result: "Tarefa 12 concluída. Restam 3 tarefas abertas." (on Minhas tarefas) or "Tarefa 12 concluída." elsewhere.

## Responsive and accessibility

- Below 640 px each dialog is full width with the footer stacked, the confirm button on top (6.4), 44 px high. The dialogs open from the bottom of the screen as shadcn's `Dialog` does on small screens; nothing needs a different component.
- Focus starts on the first control (the "Outra data" link, the reason's `Textarea`) or on the dismiss button in a `simple` confirm (Radix default); it returns to the button or menu item that opened the dialog, or to the next item when the opener left the list.
- The task's title is in the dialog's description so the person sees what he is changing. The button names contain their visible words.

## Acceptance criteria covered

**AC-4** (the date: today by default, earlier allowed, future refused), **AC-5** (cancel needs a reason; reopening clears `concluded_on`; Concluída cannot be canceled), **AC-7** (a responsible starts and concludes; cancel and reopen are not offered to him), **AC-9** (one tap plus a confirmation).

## Open points

- Reopening goes to A fazer only (decided, Q129, 14.1).
