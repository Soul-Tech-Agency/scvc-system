# Marcar ou desmarcar pesagem avulsa

**Route:** none of its own: a `Dialog` opened from the tickets list (`tickets.md`, row menu) and from the ticket page (`ticket.md`, menu "Mais ações"); the long form (`ticket-correction.md`) has the same flag as a checkbox · **Layout:** App · **Users:** the office clerk (fixes the scale's mistake), the scale operator with `ticket:update` · **Permission:** owner or `ticket:update`, a person only · **Company kind:** grain merchant only

Rules: `docs/product/features/third-party-weighing.md` (#8), `docs/product/features/ticket-correction.md` (#7: marking is a correction, so it needs a reason and leaves the "Corrigido" mark), `backend/crates/weighing/docs/scales-and-import.md` (Import), `backend/crates/weighing/docs/stock.md` (Stock), `backend/crates/weighing/docs/corrections.md` (Correcting a ticket, Routes, Errors); routes in `backend/crates/weighing/src/infra/http/ticket.rs`. Patterns: `design-system.md` 6.4, 6.9, 9.

## Purpose

A pesagem avulsa is a third party's truck that the company weighs: a neighbor's load, a truck checking its weight before a trip. It never moves the stock and is never charged. The scale's automation sends the flag when it knows; when it got it wrong, the clerk changes it here.

One job, one field: choose to mark or unmark, say why, and see what will happen to the ticket before confirming. It is a correction like any other (a reason, the "Corrigido" mark, the audit), so the reason is required; it is a dialog and not the long correction page because the fix is this one flag, and the clerk should not walk through a long form for it (6.4: one short task, at most four fields).

The flag moves the stock, so it follows the stock's rule: a ticket that is in the stock (Aguardando o estoque, No estoque, Desfazendo no estoque) cannot be marked until its launch is undone. The entry points are disabled in that case, with the reason written in the item.

## Layout

Marking, desktop:

```
+--------------------------------------------------------------+
| Marcar o ticket 48213 como pesagem avulsa?              [x]  |
| Pesagem avulsa é o caminhão de terceiros que a balança       |
| pesa. Não entra no estoque e não gera cobrança.              |
|                                                              |
| (i) Ao salvar, o ticket fica como “Fora do estoque”.         |
|     O motivo da recusa do estoque deixa de aparecer.         |
|                                                              |
| Motivo da correção                                           |
| [__________________________________________________]        |
| [__________________________________________________]        |
| Fica registrado com o seu nome, a data e o que mudou.        |
|                                                              |
|                    [ Cancelar ] [ Marcar como avulsa ]       |
+--------------------------------------------------------------+
```

Unmarking:

```
+--------------------------------------------------------------+
| Desmarcar a pesagem avulsa do ticket 48213?             [x]  |
| O ticket passa pela mesma checagem de um ticket novo.        |
|                                                              |
| (i) O produto e o produtor estão vinculados: ao salvar, o    |
|     ticket vai para o estoque (entrada de 17.460 kg).        |
|                                                              |
| Motivo da correção                                           |
| [__________________________________________________]        |
|                                                              |
|                                                              |
|                  [ Cancelar ] [ Desmarcar avulsa ]           |
+--------------------------------------------------------------+
```

`sm:max-w-lg` (a dialog with a form, 2.3). Below 640 px it is full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4).

## Components

`Dialog`, `Alert` (info, the consequence; destructive, an error), `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Textarea`, `Button`, `Spinner`.

The dialog takes the ticket (its id, code, direction, final weight, situation, product, producer, and whether the links are complete) and the new value of the flag. The weight in the lines below is the ticket's **final weight** (the net weight minus the discounts, `final_weight_kg`), the weight the stock takes since "Stock by the final weight" (`docs/product/features/stock-final-weight.md`): it is what the unmarked ticket will post.

## What the dialog says will happen

The line in the `info` `Alert` is worked out from the ticket as the page knows it. The API decides at the end; the line is a preview, written as a fact only for what the rules fix.

| Action | The ticket is | The line |
|---|---|---|
| Marcar | Fora do estoque (it was not avulsa: no product, or final weight 0) | "Ao salvar, o ticket continua “Fora do estoque”, agora como pesagem avulsa." |
| Marcar | Aguardando vínculo | "Ao salvar, o ticket fica “Fora do estoque” e deixa de esperar vínculo. Não gera aviso para o responsável da balança." |
| Marcar | Recusado pelo estoque or Lançamento desfeito | "Ao salvar, o ticket fica “Fora do estoque”. O motivo da recusa do estoque deixa de aparecer." (for Lançamento desfeito: "Ao salvar, o ticket fica “Fora do estoque” e não volta para o estoque.") |
| Desmarcar | links complete, with a product and a final weight above 0 | "O produto e o produtor estão vinculados: ao salvar, o ticket vai para o estoque ({entrada\|saída} de {17.460 kg})." (the final weight) |
| Desmarcar | the product or the producer is not linked | "Falta vincular {o produto\|o produtor\|o produto e o produtor}: ao salvar, o ticket fica aguardando vínculo." |
| Desmarcar | no product, or final weight 0 | "{O ticket não tem produto\|O peso final do ticket é 0 kg}: ao salvar, continua fora do estoque." |

For a ticket in the stock the dialog does not open (the item is disabled). If it was opened from a page that was out of date, the API answers `ticket_in_stock` (see the states).

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Motivo da correção | `Textarea`, 3 rows, no counter: the limit is never shown until it is reached | none | yes | empty; autofocus | "Informe o motivo da correção." · "Use pelo menos 3 caracteres." · "Use no máximo 500 caracteres." (counted without the spaces at the ends) | `reason` |

The flag itself is not a field: the title decides it. The request is `{ third_party: true, reason }` to mark and `{ third_party: false, reason }` to unmark.

## Actions

| Action | What it does | Call |
|---|---|---|
| Marcar como avulsa / Desmarcar avulsa (the submit button; Enter inside the reason is a line break, as in 6.3) | sends the correction. On 200 the dialog closes, a toast says "Ticket corrigido.", the list or the page asks for the ticket again and shows the new situation and the "Corrigido" and "Avulsa" marks (the second only while the flag is on) | `PATCH /tickets/{id}` `{ third_party, reason }` (`weighing_ticket_update`) → 200 with the ticket (a ticket marked is `skipped` and its `stock_rejection` is cleared; one unmarked goes through the check of a new ticket). Only a person can call it |
| Cancelar, `X`, Esc | closes the dialog with no question (the reason can be typed again) | none |

After unmarking, when the ticket goes to the stock the page waits for the answer as in 6.13.

## States and texts

| State | What the user sees |
|---|---|
| Ready | as in the layout, with the focus in the reason |
| Submitting | the button "Salvando…" with `Spinner`; the field and both buttons disabled; the dialog does not close until the API answers |
| 422 `invalid` on `reason` | `FieldError` under the reason: the API's message; focus on the field |
| 422 `ticket_in_stock` | `Alert` (destructive) inside the dialog: the API's message ("Desfaça o lançamento do ticket no estoque antes de corrigir este campo.") and the button "Atualizar", which asks for the ticket again and closes the dialog; the confirm button stays disabled |
| 422 `ticket_unchanged` | `Alert` (info) inside the dialog: the API's message ("A correção não altera nenhum campo do ticket."); the ticket already has this value |
| 409 `conflict` | `Alert` (destructive) inside the dialog with the API's message (the ticket changed at the same time) and the button "Atualizar", which asks for the ticket again and closes the dialog |
| 404 `not_found` | the ticket was removed: the dialog closes and the not-found state of the page applies (6.7); in the list, the row leaves and a toast says "Esse ticket não existe mais." |
| 403 `forbidden`, or a 422 `invalid` that is not on `reason` | `Alert` (destructive) in the dialog with the API's message; for the 403 the member's permissions are refreshed (section 8) |
| Network failure | `Alert` (destructive) "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Any other error | toast (destructive) with the API's message |
| Success | the dialog closes and the toast "Ticket corrigido." |

## Responsive

360 px as above: full-width dialog, the reason at 44 px minimum height with `text-base`, the footer stacked with the confirm button on top. With the on-screen keyboard open the dialog scrolls inside itself and the focused field is never hidden.

## Accessibility

- `role="dialog"` with the title as its name and the first sentence as its description; the consequence `Alert` is read after the description (`role="status"`, present when the dialog opens); an error `Alert` after a submit has `role="alert"`.
- Focus starts in the reason and returns to the item of the menu that opened the dialog, or to the page heading when the item is gone.
- The counter is `aria-hidden` and the limit is also said by the error message; the field's helper is tied with `aria-describedby`.
- The primary button is named for the action ("Marcar como avulsa", "Desmarcar avulsa"), never "Salvar" or "OK".

## Acceptance criteria covered

From `docs/product/features/third-party-weighing.md`:

| AC | Where |
|---|---|
| AC-3 (marking a `Posted` ticket is 422 `ticket_in_stock`) | the entry points are disabled for a ticket in the stock; the `ticket_in_stock` row of the states for an out-of-date page |
| AC-4 (marking a `Reverted` or `Rejected` ticket makes it `Skipped` and clears the rejection) | the line of the table above; the page then shows "Fora do estoque" and no cause of refusal |
| AC-5 (unmarking sends the ticket to the check of a new one: `Requested`, or `AwaitingLinks`) | the three "Desmarcar" lines of the table above, and the wait of 6.13 |
| AC-6 (an avulsa ticket waiting more than 24 hours gives no alert) | the sentence in the "Marcar" line for a ticket that was awaiting links |
| AC-9 (marking and unmarking are audited as `weighing.ticket.update`, before and after) | the same record as any correction, reachable by "Ver histórico" |
| AC-1, AC-2, AC-7, AC-8 | the flag sent by the automation, the default, the list filter (`tickets.md`), and the resend conflict: the first, second, and last have no interface of their own |

From `docs/product/features/ticket-correction.md`: AC-2 (the reason is required, at least 3 characters) and AC-3 (the "Corrigido" mark after saving).

From `docs/product/features/stock-final-weight.md`: AC-7 (a ticket with a final weight of 0 stays “Fora do estoque”) and AC-9 (a pesagem avulsa with discounts never goes to the stock): the lines about the weight use the final weight (a decimal string of up to 3 places, written with its comma and without trailing zeros, "33.442,5 kg", never rounded), and a final weight of 0 keeps the ticket out.

## Open points

- The preview line is worked out on the client from what the page knows (links, product, final weight). If the API answered with the resulting situation in a dry-run, the line could be exact; the docs have no such call, so the line is only a preview and the toast plus the page show the result.
- Nothing here is assumed any more: the `PATCH` body and the codes are the module's own (Q33 is in 14.1). The module is in `backend/openapi.json`.
