# Cancelar o pedido e desfazer a escolha ou a compra

**Route:** none (dialogs opened from the "Mais ações" menu of the request's page, `purchase-request.md`; "Cancelar pedido" also from the list's row menu, `purchase-requests.md`) · **Layout:** App · **Users:** the buyer (office clerk), the owner · **Permission to open:** owner or `purchase_request:delete` (cancel), owner or `quote:update` (undo the choice, undo the purchase) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/procurement/docs/choosing-and-buying.md` (The lifecycle, Choosing the store, Buying, Canceling, The expense, Errors). Feature: `docs/product/features/purchase-requests-and-quotes.md`. Contract: `procurement_purchase_request_cancel`, `procurement_purchase_request_undo_choice`, `procurement_purchase_request_undo_buy`. Patterns: `design-system.md` 6.4, 6.5, 8, 9.

## Purpose

The three ways back. Nothing in this module is deleted: a request is **canceled with a reason** and stays in the list and in the history; a store chosen by mistake is **undone** and the request goes back to quotation; a purchase marked by mistake is **undone** while the finance module has no expense for it.

On this page the word "Cancelar" means one thing only: canceling the request. So every dialog of the module dismisses with **"Voltar"**, never "Cancelar" (the rule of 6.5 for a confirmation whose action is called "Cancelar", applied to the whole page so the two words never sit side by side).

## Cancelar pedido

A `Dialog` (not an `AlertDialog`, because it has a field), `sm:max-w-md`.

```
+--------------------------------------------------------------+
| Cancelar o pedido 012/2026?                                  |
| Cimento CP-II 50 kg, 10 sacos.                               |
|                                                              |
| O pedido fica guardado com as cotações, mas não pode mais    |
| ser comprado nem mudar. Esta ação não pode ser desfeita.     |
|                                                              |
| Motivo do cancelamento                                       |
| [ Não precisa mais, o serviço foi feito pela equipe     ]    |
|                                                              |
|                                  [ Voltar ] [ Cancelar pedido ] |
+--------------------------------------------------------------+
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Motivo do cancelamento | `Textarea`, 2 rows, no limit shown (10.000 at most) (trimmed); autofocus | yes | empty | "Informe o motivo do cancelamento." · "Use no máximo 10.000 caracteres." | `reason` |

- The confirm button "Cancelar pedido" is `destructive` (the end of a request cannot be undone). It stays enabled while the reason is empty; the message shows on submit, as every form does (6.3).
- **When it is offered:** any status but Comprado and Cancelado. In a bought request the menu item is disabled with "Já foi comprado. Desfaça a compra antes." (AC-14).
- **Call:** `POST /purchase-requests/{id}/cancel` with `reason` and `version`. Success: the dialog closes, toast "Pedido cancelado.", the page shows the request answered by the API (Cancelado, with the reason and the date) and moves focus to the status block; from the list the row is refreshed.

## Desfazer escolha

A `simple` `ConfirmDialog` (6.5), `default` confirm, because the choice can be made again.

- Title: "Desfazer a escolha da {loja}?"
- Text, from Aguardando aprovação: "A espera pela aprovação termina e o pedido volta para {Em cotação | Aguardando}. Você pode escolher outra loja." From Aprovado: "A aprovação de {nome} se perde e o pedido volta para {Em cotação | Aguardando}. Você pode escolher outra loja." The request goes back to **Em cotação when it has quotes and to Aguardando when it has none** (a choice typed without a quote leaves no quote behind); the text names the one that is true.
- Buttons "Voltar" and "Desfazer escolha" (pending "Desfazendo…").
- **Call:** `POST /purchase-requests/{id}/undo-choice` with `version`. Success: toast "Escolha desfeita."; the request is Em cotação and its quotes are editable again (AC-12).
- Offered in Aguardando aprovação and Aprovado, also when the company stopped requiring approval (AC-11): the buyer undoes the choice and buys directly.

## Desfazer compra

A `simple` `ConfirmDialog`, `default` confirm.

- Title: "Desfazer a compra na {loja}?"
- Text: "A compra de {R$} em {data} sai do pedido, que volta para {Aprovado | Em cotação | Aguardando}. Você pode marcar a compra de novo. O pedido sai de “Falta lançar”." The last sentence is always true: a purchase is undone only while its expense isn't recorded (below). It says **Aprovado** when the request has an approval (`approval` is not `null`); otherwise **Em cotação** when it has quotes and **Aguardando** when it has none (AC-12).
- Buttons "Voltar" and "Desfazer compra" (pending "Desfazendo…").
- **Call:** `POST /purchase-requests/{id}/undo-buy` with `version`. Success: toast "Compra desfeita."
- **While the expense is recorded** the menu item is disabled with the API's message under it, "O pedido já tem despesa lançada. Desfaça a despesa antes." (AC-25), and the request's "A despesa" section has the link to where it is undone. If the page was out of date and the API answers `purchase_request_has_expense`, the same message shows in the dialog's `Alert` with "Atualizar" and the link "Ver a despesa".

## States and texts

| State | What the user sees |
|---|---|
| Submitting | the pending label of the button with `Spinner`; both buttons disabled; the field disabled |
| 422 `invalid` (the reason) | the API's message under "Motivo do cancelamento" |
| 422 `purchase_request_bought` (cancel of a bought request, which the menu already refuses) | `Alert` destructive inside the dialog with the API's message ("O pedido já foi comprado. Desfaça a compra antes.") and "Atualizar" |
| 422 `purchase_request_canceled` | `Alert` with the API's message ("O pedido está cancelado.") and "Atualizar" |
| 422 `purchase_request_no_choice` (undo a choice that is gone) | `Alert` with the API's message ("O pedido não tem loja escolhida.") and "Atualizar" |
| 422 `purchase_request_not_bought` (undo a purchase that is gone) | `Alert` with the API's message ("O pedido ainda não foi comprado.") and "Atualizar" |
| 422 `purchase_request_has_expense` | `Alert` with the API's message and "Atualizar" |
| 409 `conflict` | the same `Alert` with "Atualizar" |
| 403 `forbidden` | toast with the API's message; the permissions are refreshed (section 8) |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the dialog stays |

"Atualizar" reads the request again and closes the dialog; the page then shows what is true now.

## Responsive

Dialogs are full width at the bottom, with rounded top corners and stacked footers (6.4); the confirm is on top. The `Textarea` is 44 px minimum high.

## Accessibility

- Each dialog has a title and a description; the first control of "Cancelar pedido" is the reason; the `ConfirmDialog` focuses "Voltar" first (Radix's default for an alert dialog).
- The consequence is in the text, not only in the button; "Esta ação não pode ser desfeita." appears only in the cancel, where it is true.
- After a success, focus goes to the status block's heading (the block was redrawn).

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-12, AC-8c ("Desfazer escolha" brings it back to Em cotação, or to Aguardando without quotes; "Desfazer compra" to Aprovado when it was approved, otherwise to Em cotação, or to Aguardando when it has no quotes) | the two confirmations |
| AC-14 (cancel needs a reason; Cancelado with its quotes; a bought request cannot be canceled; nothing removes a request) | "Cancelar pedido"; the disabled menu item |
| AC-25 ("Desfazer compra" with an expense: "O pedido já tem despesa lançada. Desfaça a despesa antes.") | "Desfazer compra" |
| AC-11 (the choice can be undone after approval is turned off) | "Desfazer escolha" |

## Open points

- **A canceled request cannot be reopened.** The module has no route for it, and the dialog says so ("Esta ação não pode ser desfeita."). If a request is canceled by mistake, a new one is registered. Whether the user wants a way back is a question for the module, not for this screen.
