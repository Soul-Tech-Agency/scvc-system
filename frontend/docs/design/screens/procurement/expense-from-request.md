# Lançar a despesa de um pedido (slice 2)

**Routes:** `/financeiro/compras-de-insumos/nova?pedido={id}` (an input purchase: the items enter the stock) and `/financeiro/contas-a-pagar/nova?pedido={id}` (a plain payable: nothing enters the stock); either is valid for any request, one is suggested · **Layout:** App · **Users:** the financial clerk, the owner · **Permission to open:** owner or `input_purchase:create` (the first route) or `title:create` (the second); the request is read with `purchase_request:read`, its value with `quote:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/purchase-request-expenses.md` (Linking, The event, Routes, Errors), `backend/crates/procurement/docs/choosing-and-buying.md` (The expense), `backend/crates/finance/docs/input-purchases.md`, `backend/crates/finance/docs/titles-and-settlements.md`. Feature: `docs/product/features/purchase-requests-and-quotes.md`, slice 2 (AC-20 to AC-26). Contract: `procurement_purchase_request_get`, `finance_input_purchase_register`, `finance_title_register`. Patterns: `design-system.md` 6.3, 6.12, 6.13, 6.14, 6.20, 7.1, 8, 9.

This file is the only place that describes the hand-off from a request to the finance forms. The two forms keep their own specs (`screens/finance/input-purchase-form.md`, `screens/finance/title-form.md`) with a short section that points here.

## Purpose

A request that was bought has to become an expense in the finance module. The clerk should not retype what the system already knows (the item, the quantity, the store, the value, the date). The button "Lançar despesa" on the request opens the form with those answers in place, and what the clerk still decides is what only he knows: the supplier as the company registered him, the category, the nota, how it is paid.

**There are two kinds of expense and either is valid for any request** (the user's decision; `finance` checks nothing against the item): an **input purchase** puts the items into the stock, a **plain payable** does not. Gasoline poured into the farm's tank is an input purchase, because it enters the stock; gasoline put straight into a car is a plain payable, because it does not. The screen **suggests the input purchase when the request names a stock product and the payable when it does not**, says in its own words when each fits, and lets the clerk switch.

**A bill may be born with the purchase** (#181, `choose-buy-dialog.md`): who buys gives the supplier, the category and the due date there. This hand-off is for what is still missing, for several installments, card or already paid, and for the inputs while receiving is off (`choose-buy-dialog.md`, slice 2).

Why the finance forms and not a new one: the expense follows `finance`'s rules and permissions exactly as today (AC-26). Nothing in the finance forms changes except what a request fills and shows.

## The flow

```mermaid
flowchart TD
    A["Pedido Comprado, falta lançar"] --> B{"O pedido tem produto do estoque?"}
    B -->|"sim: sugere a compra de insumos"| C["/financeiro/compras-de-insumos/nova?pedido=id"]
    B -->|"não: sugere a conta a pagar"| D["/financeiro/contas-a-pagar/nova?pedido=id"]
    B -.->|"o outro botão"| C
    B -.->|"o outro botão"| D
    C --> E{"O pedido está Comprado e sem despesa?"}
    D --> E
    E -->|"não"| F["Aviso no lugar do formulário, com o botão Ver o pedido"]
    E -->|"sim"| G["Formulário aberto com o que o pedido já sabe"]
    G -->|"Cancelar"| M["Volta ao pedido"]
    G -->|"Registrar"| H["POST com purchase_request_id"]
    H -->|"201"| I["Toast do formulário e volta ao pedido com despesa=lancada"]
    I --> J["O pedido espera o financeiro avisar: a cada 3 s, até 40 vezes"]
    J --> K["O pedido mostra a situação da despesa e sai de Falta lançar"]
    H -->|"422 purchase_request_not_bought ou has_expense"| L["Alert no formulário, com o botão Ver o pedido"]
```

## Entry points

| Where | What |
|---|---|
| The request's page, block "A despesa" | the button "Lançar despesa" (the suggested kind) and, beside it, the `link` button of the other kind: "Lançar como conta a pagar" or "Lançar como compra de insumos" (`purchase-request.md`) |
| The list's row menu | the item "Lançar despesa" (the suggested kind; `purchase-requests.md`) |
| The notice of a purchase whose bill was not created | "Lançar despesa" opens the payable's form (`choose-buy-dialog.md`) |
| The list, filtered by "Falta lançar" | the clerk's queue: each row opens the request or launches directly |
| The bell | the card "Falta lançar a despesa" leads to that list, with every period (`design-system.md`, app shell, Avisos) |

"Lançar despesa" is the suggested kind when the member may register it, otherwise the other kind when he may; the `link` button shows only the other kind and only when he may register it too. With neither `input_purchase:create` nor `title:create` nothing is drawn (AC-26). The finance module's own pages ("Registrar compra de insumos", "Nova conta a pagar") do not change for someone who comes without a request.

**The words that say when each kind fits** are the same wherever the choice is offered (the block "A despesa" of `purchase-request.md`, and the `Alert` below):

- **Request with a stock product:** "O produto pode entrar no estoque, como a gasolina do tanque da fazenda: lance a compra de insumos. Se não entra, como a gasolina posta direto no carro, lance só a conta a pagar."
- **Request without one:** "Lance a conta a pagar. Se o item entra no estoque, como a gasolina do tanque da fazenda, lance a compra de insumos."

When the form is opened on the kind that is **not** the suggested one (by the `link` button, or by the address), an `Alert` (info) at the top of the form says it, in the same words and with the button that goes to the other form:

| The form opened | The `Alert` | The button |
|---|---|---|
| Conta a pagar, for a request with a stock product | "Este pedido é de um produto do estoque. Na conta a pagar ele não entra no estoque: use quando o produto não vai para lá, como a gasolina posta direto no carro. Se vai, como a gasolina do tanque da fazenda, lance a compra de insumos." | "Lançar a compra de insumos" |
| Compra de insumos, for a request without a product | "Este pedido não é de um produto do estoque. A compra de insumos coloca o item no estoque: use quando ele vai para lá, como a gasolina do tanque da fazenda. Se não vai, como a gasolina posta direto no carro, lance só a conta a pagar." | "Lançar como conta a pagar" |

Neither is a block: the API accepts both, so the clerk may go on. The `Alert` is not drawn on the suggested form.

## What the form reads and checks

On opening, the form reads the request (`GET /purchase-requests/{id}`) and decides before drawing any field:

| The request | What the page shows |
|---|---|
| Loading | the page header and the skeleton of the form |
| Comprado, `pending_expense` true | the form below |
| Not Comprado | an `Alert` (warning) in place of the form: title "O pedido ainda não foi comprado", text "Marque a compra no pedido antes de lançar a despesa." and the button "Ver o pedido" |
| Comprado with an expense recorded | an `Alert` (info): title "Este pedido já tem despesa lançada", text "Só pode haver uma despesa por pedido. Se ela foi lançada errado, desfaça-a e lance de novo." and the button "Ver o pedido". Who can't undo it (`title:delete` for a conta a pagar, `movement:create` for a compra de insumos; both when the request doesn't say which it is) reads "… peça a quem pode desfazê-la e lançar de novo." |
| 404 `not_found` | the not-found state of 6.7, button "Voltar para pedidos de compra" |
| The request changed while the form is open | the form keeps what was typed, the values and the notice of the first read, and the link to the request, also when the read answers 403; "Este pedido já tem despesa lançada" or "O pedido ainda não foi comprado" shows above the form, with the same text and button |
| The purchase undone and redone while the form is open: another product, item, quantity, amount, store, model, or date | an `Alert` (warning) above the form, title "O pedido mudou enquanto você preenchia", text "Agora ele diz: {quantidade} de {item}. Comprado: {loja}, {valor}, em {data}." and "Para registrar, escolha entre os valores novos e o que está no formulário."; the submit button is disabled until the clerk chooses. "Usar os valores novos" fills the amount and the date (a due date only while it is still the old purchase date, and on an input purchase only the line that came from the request), says at once when several installments no longer add up, empties the supplier when the store changed and the product when it changed, and keeps a description he typed. "Manter o que digitei" keeps the form, and the `Alert` says "Você manteve o que está no formulário."; another change asks again. Both leave the focus in the amount |
| 403 `forbidden` (no `purchase_request:read`) | the preset is dropped: the form opens as it does without a request, with an `Alert` (info) "Você não tem permissão para ver o pedido, então o formulário abriu vazio." and `purchase_request_id` is not sent |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |

The API checks again when the form is saved (AC-23).

## What the request fills

`{número}` is `012/2026`; the quantity is written with a decimal comma and without trailing zeros; **the value is what was bought** (`choice.amount`): the chosen quote's total, or, for a purchase without a quote, the value typed (AC-20). Without `quote:read` the value and the store are `null` and the fields they fill stay empty, the notice below omits them, and the clerk types the value from the supplier's paper.

**The notice** (both forms): an `Alert` (info, `role="status"`) right under the page header, above the form, on every step: title "Despesa do pedido 012/2026", text "10 sacos de Cimento CP-II 50 kg. Comprado: Loja B, R$ 410,00, em 14/10/2026." (a purchase without a quote ends "… · sem cotação."; without `quote:read`: "10 sacos de Cimento CP-II 50 kg. Comprado em 14/10/2026."). It has no link; "Cancelar" returns to the request.

**Conta a pagar** (`title-form.md`):

| Field | What it receives |
|---|---|
| Descrição | "Pedido 012/2026: 10 sacos Cimento CP-II 50 kg" (`Pedido {número}: {quantidade} {unidade} {item}`; at 200 characters the item is cut with "…"); editable |
| Pagar a | empty, required; the picker puts suppliers first (`typeFirst="supplier"`) and its search starts with the store's name ("Loja B"); under the field "Na compra, a loja foi “Loja B”. Procure o fornecedor com esse nome ou cadastre um novo." The clerk chooses: the system never picks a supplier by the name alone |
| Categoria | empty, required |
| Valor total | R$ 410,00; editable (the expense may differ from the quote: AC-22) |
| Parcelas | one parcela due on the purchase date (14/10/2026), the whole total; the generator's "A partir de" is the same date. A past date is allowed (6.14) |

**Compra de insumos** (`input-purchase-form.md`):

| Field | What it receives |
|---|---|
| Fornecedor | as "Pagar a" above |
| Data da compra | the purchase date (14/10/2026); not in the future |
| Nota, Categoria | empty (the category is required) |
| Item 1, Produto | the request's product when it names one (its name is read from `GET /products/{id}`; a product the stock no longer finds leaves the field empty with the `Alert` (warning) "O produto do pedido não existe mais. Escolha o produto."); empty when the request names none, and the clerk chooses it |
| Item 1, Quantidade | empty, in the product's unit (L, kg, or un), with the line "O pedido foi de 2 galões. Digite a quantidade na unidade do estoque: litros." ("quilos", "unidades") (AC-21). When the request's unit is the product's own (Litro with a liter product, Quilo with a kilogram one, Unidade with a unit one) the quantity is prefilled with the request's number, editable |
| Item 1, Custo total | R$ 410,00 (the value bought); editable |
| Como foi pago | "A pagar", one parcela due on the purchase date |

The clerk can still add items (a nota may carry other things) and change the product; the form does not lock what the request filled. A request launched without `product:read` shows the picker's usual message "Você não tem permissão para ver os produtos." and the `Alert` (info) of the finance form, as the form does today.

**What does not change:** the rules, validations, messages, parcelas, and permissions of each form. "Registrar e adicionar outra" is not offered (one expense per request). `Cancelar` goes to the request, not to the finance list. In a step form (6.20), the form opens on the first step with a required question empty: for the conta a pagar, "A conta" (the supplier and the category); for the purchase of supplies, "A compra" (the same); the review (`Conferir`) of the purchase of supplies adds a line "Pedido de compra: 012/2026" to the group "A compra" and ends its consequence sentence with " O pedido 012/2026 passa a mostrar esta despesa."

**The draft.** `formId` is `conta-a-pagar:pedido:{id}` or `compra-de-insumos:pedido:{id}`: the draft belongs to the request, like a payment account belongs to its partner (6.20), so a clerk who leaves to register the supplier finds what he typed. For this reason `pedido` alone does not count as a preset that suppresses the draft; the request's answers are the defaults and a restored draft replaces them. The draft holds no field marked `sensitive`.

## Registering the supplier from here

The picker's empty list says "Nenhum fornecedor cadastrado. Digite para buscar em todos os parceiros." and, for a member with `partner:create`, the link "Cadastrar fornecedor" to `/parceiros/novo?tipo=supplier&nome={loja}&retorno={este endereço}`. The parameters `nome` (fills the name) and `retorno` (where the partner form goes after saving, with `parceiro={id}` added so the form can choose the new supplier) are read by the partner form (`screens/party/partner-form.md`, "What the link can preset"). Without them the link is `/parceiros/novo?tipo=supplier`, and the clerk returns to the request and clicks "Lançar despesa" again (his draft is kept).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the form | reads the request, the product's name (purchase of supplies) | `GET /purchase-requests/{id}`, `GET /products/{id}` |
| Registrar conta a pagar; Registrar compra de insumos (submit; Enter) | registers, shows the form's own toast ("Conta a pagar registrada." or "Compra de insumos registrada."), and goes to `/comercial/compras/pedidos/{id}?despesa=lancada`, where the request waits for the finance module's answer (`purchase-request.md`, "A despesa") | `POST /titles` or `POST /input-purchases` with the form's usual body plus `purchase_request_id` (`finance_title_register`, `finance_input_purchase_register`) |
| The button of the other kind (in the `Alert`) | leaves for the other form of the same request; the typed data of this form stays in its draft | none |
| Cancelar | back to the request; with unsaved changes, asks "Descartar as alterações?" (6.3); the draft is kept unless the person discards | none |

The request's page, not the new conta's, is where the clerk lands: his work is a queue of requests, and the request is the page that shows the expense arrived and that has the link to the conta or the purchase.

## States and texts

| State | What the user sees |
|---|---|
| The request cannot take an expense | the `Alert` of the table above, in place of the form |
| 422 `purchase_request_not_bought` ("O pedido 012/2026 ainda não foi comprado.") | `Alert` destructive at the top of the last step with the API's message and the button "Ver o pedido"; the typed data stays |
| 422 `purchase_request_has_expense` ("O pedido 012/2026 já tem despesa lançada.") | the same `Alert` and button |
| 422 `purchase_request_changed` ("Atualize o pedido e tente de novo.") | the API's message in a toast; the form rereads the request before it can be sent again. When the purchase is another, the `Alert` "O pedido mudou enquanto você preenchia" shows; when it is the same, the next press saves. The form sends the `version` of the last read as `purchase_request_version` |
| 404 `not_found` with no `field` (the request, a supplier, a category, or a product no longer exists) | the form's `Alert` of its own spec (the API does not say which one); the pickers are read again, and the request is read again |
| The finance form's own errors | as in `title-form.md` and `input-purchase-form.md` |
| Waiting on the request's page | `purchase-request.md`, "A despesa", the row "Just launched" |

## Responsive

As each form. The notice and the kind `Alert` are full-width `Alert`s above the form; on phones each is one short paragraph and the button of the kind `Alert` is full width at 44 px. The request's page opens at the "A despesa" block after the save.

## Accessibility

- The notice is `role="status"`; the supplier hint is tied to the picker by `aria-describedby`; the picker's search starts with the store's name and the screen reader reads the search field's content.
- The `Alert` of a purchase redone is `role="alert"`.
- The blocking `Alert` is the first thing after the heading; its button is the only action. The kind `Alert` is `role="status"` and its example is plain text.
- After the save the request's page announces "Estamos atualizando o pedido."; it says the expense was recorded only when the request shows it

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-20 (the payable form opens with the description "Pedido 012/2026: 10 sacos Cimento CP-II 50 kg", the value bought, the purchase date, and the supplier's search filled with "Loja B"; saved, the request shows "Despesa lançada: R$ 410,00" with a link and leaves "Falta lançar") | "What the request fills"; the return to the request |
| AC-21 (a stock product: the input purchase form opens with the product, the cost, and the date; the quantity is typed in liters) | the table of the purchase of supplies |
| AC-21a (the clerk chooses a plain payable for a stock product, or an input purchase for a request without one: accepted) | "Entry points": the suggested kind, the other button, the kind `Alert` |
| AC-22, AC-22a (the expense's state with the quote used, or "sem cotação") | the value is editable; the request shows the line of `purchase-request.md` |
| AC-23 (not bought: `purchase_request_not_bought`; a second expense: `purchase_request_has_expense`) | "What the form reads and checks"; the 422 states |
| AC-24 (the payable removed or the purchase canceled: "Despesa desfeita", back to "Falta lançar") | the request's page; "Lançar despesa" is offered again |
| AC-26 (without the permission the button is not shown; the expense follows `finance`'s rules) | "Entry points" |

## Open points

- **The supplier is never chosen for the clerk.** The feature says the search is filled, not the supplier chosen. If the store's name equals a registered supplier's name, one tap would do; the screen leaves it to the clerk to avoid a wrong supplier in a payable. If the user wants a unique exact match preselected, it is a rule of the picker.
- The date of the purchase fills the first due date because the payable has no purchase date of its own; if the user prefers the first due date to be empty or at 30 days, it is a default of this link only.
- The prefill of the quantity when the units match (Litro, Quilo, Unidade) is a convenience, not a rule; AC-21 only requires that the clerk can type liters.
- The example in the words (gasoline in the tank, gasoline in the car) is the user's own. If the company has other cases that decide the kind, the sentence is one string.
