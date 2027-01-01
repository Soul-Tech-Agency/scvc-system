# Escolher a loja e marcar a compra

**Route:** none (a dialog opened from the quotes table of the request's page, `purchase-request.md`, from its status block, and, for the purchase without a quote, from the list's row menu, `purchase-requests.md`) · **Layout:** App · **Users:** the buyer (office clerk), the owner · **Permission to open:** owner or `quote:update` (choosing, buying, and undoing all follow it) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/procurement/docs/choosing-and-buying.md` (Settings, Choosing the store, Buying, Errors), `backend/crates/procurement/docs/requests-and-quotes.md` (Value objects), `backend/crates/finance/docs/purchase-request-expenses.md` (the bill). Features: `docs/product/features/purchase-requests-and-quotes.md`; `docs/product/features/bought-order-bill.md` (#181, the bill in the same window). Contract: `procurement_purchase_request_choose`, `procurement_purchase_request_buy`, `finance_title_register`. Patterns: `design-system.md` 6.4, 7.1, 7.5, 8, 9.

## Purpose

Say which store the purchase went to, and why when it was not the cheapest. One dialog with five faces, chosen by what the request allows, so the buyer meets the same words and the same two to four fields every time. **Quotes are optional** (the user's decision): a small purchase is marked bought with the store, the value, the date, and who bought typed on the spot, with no quote and so with no "Menor preço" and no reason.

| Face | When | What it asks | What happens |
|---|---|---|---|
| **Marcar compra** | the company does not require approval; the request has quotes; it is Em cotação or Não aprovado | the reason (only when the store is not the cheapest of two quotes or more), the date of the purchase, who bought | the request is Comprado (AC-8) |
| **Escolher loja** | the company requires approval; the request has quotes; it is Em cotação or Não aprovado | the reason (only when the store is not the cheapest of two quotes or more) | the request is Aguardando aprovação (AC-9) |
| **Marcar compra, loja aprovada** | the request is Aprovado (the approved store came from a quote or was typed) | the date of the purchase, who bought (the store and the reason are not asked again) | the request is Comprado |
| **Marcar compra sem cotação** | the company does not require approval; the request has no quote; it is Aguardando or Não aprovado | the store, the value of the purchase, the date, who bought | the request is Comprado (AC-8a) |
| **Escolher loja sem cotação** | the company requires approval; the request has no quote; it is Aguardando or Não aprovado | the store, the value of the purchase | the request is Aguardando aprovação (AC-8c) |

The page decides the face from the request's status, whether it has quotes, and the company's rule (`GET /procurement/settings`); the dialog never offers a choice between "buy now" and "send for approval", nor between "with" and "without a quote". Where the faces start: the two "sem cotação" faces from the status block of Aguardando and of Não aprovado without quotes (`purchase-request.md`) and from the list's row menu; the others from the row buttons of the quotes table.

## The bill in the same window (#181, slice 1)

- **Where:** the three buying faces ("Marcar compra", "loja aprovada", "sem cotação"), from the list, the request's page and a task alike. Not in the two "Escolher loja" faces, and, for a request of a stock product, only as in the next section.
- **Who:** `title:create`, with `purchase_request:read`, `partner:read` and `category:read` (the fields and the reread need them). Without one of them the window is the one above, without the block.
- **What:** the group "Conta a pagar (opcional)", after the other fields, with "Fornecedor", "Categoria" and "Vencimento" empty. The three are optional together: all or none. Nothing is guessed from the store, which is a name typed by hand; "Fornecedor" only opens searching it. The block is the one exception to the four fields of a dialog (6.4).
- **It creates** one conta a pagar of one installment, of the value bought, with the description of "Lançar despesa" (`expense-from-request.md`). Several installments, card, or already paid: "Lançar despesa".
- **It says what this bill doesn't do**, with the words of the request's page and of the bill's form: an item typed by hand doesn't enter the stock, and, on a farm, the bill has no talhão. Both are for "Lançar despesa", after marking.
- **The purchase never waits for the bill.** They are two calls, `buy` and then `POST /titles`; a refused bill leaves the request Comprado, in "Falta lançar".
- **A connection that falls is never read as a refusal.** In `buy`, with the three filled, the window reads the request again and goes on to the bill when it is bought as sent (date and who bought) and as the window shows (store, value and quote). In the bill, it reads the request until the expense is there (12 times, half a second apart) before saying that the bill is missing. The same reading follows a bill that was saved, so the page already shows the expense. Each of these readings is given up after 3 seconds.
- **An old window never makes the bill of another purchase.** The same person may have undone the purchase and marked another one the same day, on another device: with another store, value or quote, no bill is sent. A request that already has its expense gets no second bill either.
- **When finance is slow** and the readings end before the expense is there, the request's page waits for it (`purchase-request.md`, "Just launched"), instead of saying that the expense is missing. The list and the task show it at their next reading.
- The lists are read again only after the bill, so the bell doesn't announce "Falta lançar" for a bill that is being created.

```
| Data da compra                 Quem comprou                  |
| [ 14/10/2026 ] [cal]           [ Ana                    ]    |
|                                                              |
| Conta a pagar (opcional)                                     |
| Com os três preenchidos, a conta é criada junto. Sem eles, o |
| financeiro é avisado para lançar. Se o item entra no         |
| estoque, deixe os três em branco e, depois de marcar, use    |
| “Lançar despesa”.                                            |
| Fornecedor                                                   |
| [ Loja Exemplo Ltda                                     v ]  |
| Categoria                      Vencimento                    |
| [ Material de uso         v ]  [ 10/11/2026 ] [cal]          |
| Deixar os três em branco                                     |
|                                                              |
| Ao marcar, o pedido passa para Comprado e a conta a pagar de |
| R$ 410,00 é criada junto.                                    |
```

On a farm: "Se o item entra no estoque, ou a despesa é só de um talhão, deixe os três em branco e, depois de marcar, use “Lançar despesa”."

The last sentence is the one of today until the three are filled with a valid date and the value is known. "Deixar os três em branco" is there while one of them is filled: a chosen category can't be emptied in its own field.

## The purchase of inputs in the same window (#181, slice 2)

- **Hidden until receiving is on:** the three routes read `input_receipts_active` from `GET /finance/settings`, the signal of the purchase form, and hand it over (`receiptsActive`). Off, absent or unread: a request of a stock product has the window without any block.
- **Who:** `input_purchase:create`, with `purchase_request:read`, `partner:read`, `category:read` and `product:read` (for the unit). Without one of them, or when the product is grain (the server refuses it), can't be read or was removed: no block. While the product loads, a skeleton is in its place.
- **What:** the group "Compra de insumos (opcional)", with the three fields above, then "Quantidade", in the product's unit, and "O insumo já chegou?", with nothing filled or marked. All or none. The helper of "Quantidade" says what was ordered: "O pedido foi de 2.000 quilos. Digite a quantidade na unidade do estoque: quilos."
- **Its text:** "Com tudo preenchido, a compra de insumos é registrada junto, com a conta a pagar. Sem nada, o financeiro é avisado para lançar. Se o item não vai para o estoque, como um combustível posto direto em um carro, deixe tudo em branco e, depois de marcar, use “Lançar despesa”."
- **The two answers** have the words of the purchase form: "Já chegou" (everything enters the stock now, with the date of the purchase) and "Ainda não chegou" (the bill now, the stock in "Receber").
- **It creates** one purchase of inputs of one item, costing the value bought, with one installment, by `POST /input-purchases` in place of `POST /titles`. The two calls, the rereads and the old window are those of slice 1.
- **The last sentence**, with everything filled: "Ao marcar, o pedido passa para Comprado e a conta a pagar de R$ 410,00 é criada junto." and then "O insumo entra no estoque com a data da compra." or "O estoque só aumenta quando a chegada for registrada em “Receber”."
- **The other texts:** "Preencha, ou deixe tudo em branco."; "Deixar tudo em branco"; "Compra marcada e compra de insumos registrada."; in the failures, "a compra de insumos não foi registrada" and "não foi possível saber se a compra de insumos foi registrada" in the place of the bill's, and "Lançar despesa" opens `/financeiro/compras-de-insumos/nova?pedido={id}`.

## The contract (`choosing-and-buying.md`, Choosing the store and Buying)

- **With quotes** the body of `choose` and `buy` carries `quote_id`. A store typed instead answers 422 `invalid` on `quote_id` ("Escolha uma das cotações do pedido."): to buy from a store nobody quoted, the buyer registers its quote first (three fields, `quote-dialog.md`). So the two "sem cotação" faces are offered **only while the request has no quote**, and the dialog has no way to type a store over existing quotes.
- **Without quotes** the body carries `store_name` ("Informe a loja.") and `amount`, the value of the whole purchase in cents, above zero ("Informe o valor da compra."). A `quote_id` is a 404.
- Approval applies to both: with the company requiring it, a typed store and value go to Aguardando aprovação, and the approval keeps a copy of `quote_id`, `store_name`, and `amount`.
- In the answer, `choice` is `{ quote_id, store_name, amount, lowest, reason, chosen_by, chosen_by_name, chosen_at }`, with `quote_id` and `lowest` `null` without a quote. The page reads `choice.quote_id === null` as "sem cotação". From Aprovado the body of `buy` carries no store; another quote, store, or value answers `choice_not_approved`.
- **No "Menor preço" and no reason** without quotes, and with a single quote (nothing to compare). The reason is asked only for a quote whose total is above `lowest_total` among two quotes or more.
- After "Desfazer escolha" or "Desfazer compra" the request goes back to Em cotação when it has quotes, to Aguardando when it has none, or to Aprovado after a purchase that was approved.

## Layout

"Marcar compra" on a store that is not the cheapest, desktop (AC-8: Loja C with a reason):

```
+--------------------------------------------------------------+
| Marcar compra (Loja C)?                                     |
| Pedido 012/2026: 10 sacos de Cimento CP-II 50 kg.            |
|                                                              |
| Loja C                                          R$ 445,00    |
| Produto R$ 36,50 + mão de obra R$ 8,00, por saco             |
|                                                              |
| (!) Esta não é a loja de menor preço. A de menor preço é a   |
|     Loja B, com R$ 410,00 (R$ 35,00 a menos).                |
|                                                              |
| Por que não escolheu o menor preço?                          |
| [ Entrega no mesmo dia                                  ]    |
|                                                              |
| Data da compra                 Quem comprou                  |
| [ 14/10/2026 ] [cal]           [ Marcelino              ]    |
|                                                              |
| Ao marcar, o pedido passa para Comprado e fica em “Falta     |
| lançar” até o financeiro lançar a despesa.                   |
|                                           [ Voltar ] [ Marcar compra ] |
+--------------------------------------------------------------+
```

The summary of the store (name, total, the two prices per unit) is plain text, with the total right-aligned. The warning is an `Alert` (`warning`, `role="status"`) shown only when the request has two quotes or more and the store is not the cheapest; in a tie it names every cheapest store ("As de menor preço são a Loja A e a Loja B, com R$ 410,00."). For the cheapest store there is no alert and no reason field. The last sentence is the consequence (the second half belongs to slice 2: before it, the sentence stops at "passa para Comprado.").

"Marcar compra sem cotação", desktop (four fields, the most a dialog may have, 6.4):

```
+--------------------------------------------------------------+
| Marcar compra sem cotação                                    |
| Pedido 011/2026: 6 unidades de Lâmpadas de LED.              |
|                                                              |
| Loja                                                         |
| [ Mercado Z                                             ]    |
| Valor da compra                                              |
| [ R$ 85,00 ]                                                 |
| O valor de toda a compra, não o preço de uma unidade.        |
|                                                              |
| Data da compra                 Quem comprou                  |
| [ 11/10/2026 ] [cal]           [ Marcelino              ]    |
|                                                              |
| Sem cotação: não há preço de outras lojas para comparar.     |
| Ao marcar, o pedido passa para Comprado e fica em “Falta     |
| lançar” até o financeiro lançar a despesa.                   |
|                                           [ Voltar ] [ Marcar compra ] |
+--------------------------------------------------------------+
```

There is no summary of prices, no `Alert` about the cheapest store, and no reason: with no quote there is nothing to compare. The line "Sem cotação: …" is plain text.

"Escolher loja" (approval on):

```
| Escolher Loja C?                                             |
| Pedido 012/2026: 10 sacos de Cimento CP-II 50 kg.            |
|                                                              |
| Loja C                                          R$ 445,00    |
| Produto R$ 36,50 + mão de obra R$ 8,00, por saco             |
| (!) Esta não é a loja de menor preço. ...                    |
| Por que não escolheu o menor preço?   [ ... ]                |
|                                                              |
| O pedido vai para a aprovação. A compra só pode ser marcada  |
| depois de aprovada. O aviso aparece no sininho do sistema,   |
| para quem aprova e pode ver os pedidos.                      |
|                                           [ Voltar ] [ Escolher loja ] |
```

(The summary, the alert, and the reason appear only with two quotes or more.)

"Escolher loja sem cotação": the title is "Escolher loja sem cotação", the fields are "Loja" and "Valor da compra", the last sentence is the same as above, and the confirm is "Escolher loja".

**With an amount in the settings** ("Exigir a partir de"), what is needed depends on the purchase. A quote opens "Marcar compra" or "Escolher loja" by its own total. Without a quote the value is not known yet, so the button and the title are "Compra sem cotação": the dialog opens as "Marcar compra sem cotação", with the line "A compra de R$ 500,00 ou mais espera a aprovação."; once the value typed reaches the amount, the date and who bought leave, and the last sentence and the confirm become those of "Escolher loja sem cotação". What was typed stays, and so does the focus.

**The notice sentence.** A request that waits shows in the bell of who has `purchase_approval:create` and `purchase_request:read` (the owners have both), whoever chose included, who gets no toast and no sound (`system/app-shell.md` 3.3, row 8a; user, 2026-12-29, BAL-52). So the sentence is the same for everyone: "O aviso aparece no sininho do sistema, para quem aprova e pode ver os pedidos." The toast is only "Loja escolhida.": the window has just said the rest.

"Marcar compra, loja aprovada": the title is "Marcar compra (Loja C)?", the summary line adds "Aprovada por {nome} em {data}.", there is no alert and no reason, and the fields are the date and who bought. For an approved store that came without a quote the summary shows the store and the value only.

Phone: full width at the bottom, with rounded top corners, fields at 44 px, "Data da compra" and "Quem comprou" stacked, "Categoria" and "Vencimento" too, the footer stacked with the confirm on top.

## Components

`Dialog` (`sm:max-w-lg`), `Alert`, `Field`, `FieldSet`, `Textarea`, `NameInput`, `MoneyInput`, `DateInput`, `PartnerCombobox`, `QuantityInput`, `RadioField`, `Skeleton`, `Money`, `Button`, `Spinner`. The `CategorySelect` belongs to `finance`: the three routes hand it over (`renderCategory`).

## Fields

| Label | Type and mask | Shown when | Default | Validation message | API field |
|---|---|---|---|---|---|
| Por que não escolheu o menor preço? | `Textarea`, 2 rows, no limit shown (10.000 at most) (trimmed); helper "Escreva em poucas palavras. Fica guardado no pedido." | the request has two quotes or more, the quote's `lowest` is false, and the face has a quote and is not "loja aprovada" | empty; autofocus | "Informe por que não escolheu o menor preço." | `reason` |
| Loja | `NameInput` (suggestions from `GET /purchase-requests/store-names?search=`), max 200 characters. Placeholder "Ex.: Mercado Z" | the two "sem cotação" faces | empty; autofocus | "Informe a loja." | `store_name` |
| Valor da compra | `MoneyInput` (7.1), above zero; helper "O valor de toda a compra, não o preço de uma unidade." | the two "sem cotação" faces | empty | "Informe o valor da compra." (empty or R$ 0,00) | `amount` (cents, above zero) |
| Data da compra | `DateInput` (7.5) | "Marcar compra" in its three forms and "loja aprovada" | today in Brasília time | "Informe a data da compra." · "Data inválida. Use dd/mm/aaaa." · "A data da compra não pode ser futura." | `bought_on` |
| Quem comprou | `NameInput` (suggestions from `GET /purchase-requests/person-names?search=`); the same person is typed the same way | the same | the logged member's name (`GET /me`); editable | "Informe quem comprou." | `bought_by` |
| Fornecedor | `PartnerCombobox`, suppliers first, opening with the store's name in the search; "Cadastrar parceiro" opens in another tab, with nothing of the request in the address | the group "Conta a pagar (opcional)" | empty | "Preencha, ou deixe os três em branco." | `partner_id` of the bill |
| Categoria | `CategorySelect`, expense categories | the same | empty | the same | `category_id` of the bill |
| Vencimento | `DateInput`; a past date is accepted | the same | empty | the same · "Data inválida. Use dd/mm/aaaa." | the installment's `due_on` |

- **For a request of a stock product** the group is "Compra de insumos (opcional)", and two fields follow "Vencimento": "Quantidade" (`QuantityInput` in the product's unit; "A quantidade deve ser maior que zero."; the item's `quantity`) and "O insumo já chegou?" (`RadioField`; `awaits_delivery`). The message of an empty one is "Preencha, ou deixe tudo em branco."

- **The reason is asked when the store's total is above `lowest_total`** (`quotes[].lowest` is false) among two quotes or more, and only then: the cheapest store needs no explanation, so the dialog has no field for it. A tie marks each cheapest store, and each of them is a "menor preço". With a single quote, or without a quote, there is nothing to compare and the dialog never asks for a reason.
- **Focus** goes to the reason when it is there, to "Loja" in the "sem cotação" faces, otherwise to "Data da compra" (for "Escolher loja" with the cheapest store there is no field, and focus goes to the confirm button).
- **`bought_on` defaults to today** and is sent only when the person changed it; the API defaults to today in Brasília as well.
- **The store typed without a quote is not a quote.** It does not appear in the table of quotes, but the suggestions of "Loja" (`store-names`) include the stores of the choices made without a quote, so it comes back spelled the same way.

## Actions

| Action | What it does | Call |
|---|---|---|
| Marcar compra (submit; Enter, not inside the reason) | closes; toast "Compra marcada."; the page shows the request answered by the API (Comprado) and moves focus to the status block | `POST /purchase-requests/{id}/buy` with `quote_id` (or, without a quote, `store_name` and `amount`), `reason` (when asked), `bought_on`, `bought_by`, and `version` (`procurement_purchase_request_buy`) |
| Marcar compra, with the three filled | the same, and the bill; toast "Compra marcada e conta criada."; the page shows "Despesa lançada" with "Ver a conta a pagar" | the same, then `POST /titles` with `purchase_request_id`, `purchase_request_version` (the one `buy` answered) and an `Idempotency-Key` (`finance_title_register`) |
| Deixar os três em branco | empties the supplier, the category and the due date, and moves focus to "Fornecedor" | none |
| Escolher loja | closes; toast "Loja escolhida."; the page shows Aguardando aprovação | `POST /purchase-requests/{id}/choose` with `quote_id` (or `store_name` and `amount`), `reason` (when asked), and `version` (`procurement_purchase_request_choose`) |
| Voltar / Esc | closes; what was typed is lost without asking | none |

## States and texts

| State | What the user sees |
|---|---|
| Submitting | "Marcando…" (buy) or "Escolhendo…" (choose) with `Spinner` on the button; the fields disabled |
| 422 `invalid` | the API's message under the field in `field` (`reason`, `bought_on`, `bought_by`, `store_name`, `amount`) |
| 422 `invalid` on `quote_id` ("Escolha uma das cotações do pedido.": a store was typed while the request has quotes, because a quote was registered in another tab while the dialog was open) | `Alert` destructive inside the dialog with the API's message and "Atualizar", which reads the request again and closes the dialog, so the buyer meets the table of quotes |
| 422 `approval_required` (the rule changed while the page was open: approval is now required) | `Alert` destructive inside the dialog with the API's message ("A companhia exige aprovação antes da compra. Escolha a loja e envie para aprovação.") and "Atualizar": the page reads the request and the rule again and closes the dialog, so the buyer meets "Escolher loja" |
| 422 `approval_not_required` | `Alert` destructive with the API's message ("A companhia não exige aprovação para esta compra. Marque a compra direto.") and "Atualizar" (the same) |
| 422 `purchase_request_awaiting_approval`, `choice_not_approved` ("Compre na loja aprovada, ou desfaça a escolha antes."), `purchase_request_bought`, `purchase_request_choice_made`, `purchase_request_canceled` | `Alert` destructive with the API's message and "Atualizar", which reads the request again and closes the dialog (the request moved while the dialog was open) |
| 404 `not_found` (the quote was removed meanwhile) | `Alert` destructive with the API's message and "Atualizar" |
| 409 `conflict` | the same `Alert` with "Atualizar" |
| 403 `forbidden` | toast with the API's message; the permissions are refreshed (section 8) |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the dialog stays with what was typed. With the bill filled, only after the reread says that the request wasn't bought |
| One or two of the bill's fields filled | "Preencha, ou deixe os três em branco." under each empty one; nothing is saved, the purchase included |
| The bill refused (closed month, a payroll category, an equal bill, no permission) or not saved because the connection fell | the dialog closes and the request is Comprado, in "Falta lançar"; error toast "A compra foi marcada, mas a conta não foi criada: {API's message}" with the button "Lançar despesa" (`/financeiro/contas-a-pagar/nova?pedido={id}`), where an equal bill is confirmed |
| The connection fell and the request can't be read again either | the same, with "A compra foi marcada, mas não foi possível saber se a conta foi criada: {message}" |
| The purchase wasn't saved now, because the same person had already marked it on the same day, in another store, for another value or by another quote | the dialog closes and the page shows the purchase that is there; no bill is sent; error toast "A conta não foi criada, porque a compra marcada no pedido é outra: Loja Dois, cotação de R$ 380,00." ("Loja Dois, R$ 380,00, sem cotação" for a typed one) with "Lançar despesa", or without it when that purchase already has its expense |
| The same purchase was already marked and already has its expense (another tab, or another person at the same moment: 422 `purchase_request_has_expense`) | the dialog closes; no other bill is created; toast "Compra marcada. O pedido já tem despesa lançada, e nenhuma conta nova foi criada." |
| Success | the toasts above |

## Responsive

As under Layout. The footer stacks below 640 px (6.4). The date field opens the calendar as a popover; the calendar's button is 44 px on phones.

## Accessibility

- The title names the store, or says "sem cotação"; the description names the request; the summary is plain text read before the fields.
- The warning is a `role="status"` `Alert` with the icon `TriangleAlert` and the words; the reason field is tied to it by `aria-describedby`.
- The reason's required state is in its label ("Por que não escolheu o menor preço?") and its error; nothing depends on color.
- "Valor da compra" has its helper tied by `aria-describedby`, so a screen reader hears that it is the whole purchase and not a unit price.
- With an amount in the settings, the last sentence of "Compra sem cotação" is `role="status"`, so the change to the approval is heard while the value is typed.
- "Conta a pagar (opcional)" is a `fieldset` whose legend says that it is optional and whose text is tied to it; its three fields are not marked as required. With the block on the screen, the last sentence is `role="status"`, so the change to "a conta a pagar de R$ 410,00 é criada junto" is heard.
- Focus returns to the button that opened the dialog, unless it is gone (it then goes to the status block's heading).

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-8 (Loja B bought on 14/10/2026 by "Marcelino": Comprado; Loja C without a reason: "Informe por que não escolheu o menor preço."; with "Entrega no mesmo dia": accepted; `choose` without approval: `approval_not_required`) | "Marcar compra"; the reason; the 422 states |
| AC-9 (with approval: the choice goes to Aguardando aprovação; buying from Em cotação: `approval_required`; buying from Aguardando aprovação: `purchase_request_awaiting_approval`; Loja B after Loja C was approved: `choice_not_approved`) | "Escolher loja"; "loja aprovada"; the 422 states |
| AC-10 (choosing again after "Não aprovado" sends it back to Aguardando aprovação) | "Escolher loja" is offered again from Não aprovado |
| AC-16 (who bought is suggested from earlier names; so is the store) | "Quem comprou"; "Loja" |
| AC-8a (bought without a quote at "Agropecuária São José" for R$ 380,00 on 15/10/2026 by "Marcelino": Comprado, no reason, no "Menor preço"; "Informe a loja."; "Informe o valor da compra.") | "Marcar compra sem cotação" |
| AC-8b (with quotes, a store that wasn't quoted: "Escolha uma das cotações do pedido.") | the face is not offered over existing quotes; the 422 `quote_id` state |
| AC-8c (approval on, no quotes: Aguardando aprovação; approved; another store or value: `choice_not_approved`; "Desfazer escolha" back to Aguardando) | "Escolher loja sem cotação"; "loja aprovada" |
| AC-11a (the notice to the approvers) | the notice sentence |
| #181 AC-1 to AC-5 (the three fields, empty; all or none; not for who can't create bills) | "The bill in the same window"; Fields |
| #181 AC-6, AC-7 (a refused bill leaves the purchase; the connection falls; pressed twice; never the bill of another purchase) | the bill's states; the rereads |
| #181 AC-8 (undoing a purchase with a bill) | as today: `cancel-and-undo-dialogs.md` |
| #181 AC-9 (the list, the request's page and a task; never when only choosing) | "Where" |
| #181 AC-10, AC-11 (a stock product: the quantity and the arrival; today's window for who can't register the purchase) | "The purchase of inputs in the same window" |

## Open points

- The buying dialog does not ask for the amount paid: the system takes the store's total (or the value typed) as what was bought and learns the expense's state from its account in the finance module (slice 2).
- The consequence sentence of "Marcar compra" names "Falta lançar" only from slice 2.
- The notice to whoever chose, when a decision is made, is in `approval-dialog.md`.
