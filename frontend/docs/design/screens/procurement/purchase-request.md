# Um pedido de compra

**Route:** `/comercial/compras/pedidos/{id}`, a page below the tab "Pedidos de compra" of "Compras" (`purchase-requests.md`, "The tabs of Compras") · **Layout:** App · **Users:** the buyer (registers the quotes, compares the stores, marks the purchase), the approver (decides), the financial clerk (launches the expense), the employee who asked (follows his request), the owner · **Permission to open:** owner or `purchase_request:read`; the prices need `quote:read`; the actions need `quote:create`, `quote:update`, `quote:delete`, `purchase_approval:create`, `purchase_request:update`, `purchase_request:delete`, and, for the expense, `title:create` or `input_purchase:create` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/procurement/CLAUDE.md` (Numbers, quantities, and money; Statuses; This module's permissions), `backend/crates/procurement/docs/requests-and-quotes.md` (PurchaseRequest, Quote, Routes, Errors), `backend/crates/procurement/docs/choosing-and-buying.md` (The lifecycle, Settings, Choosing the store, Approval, Notices, Buying, Canceling, The expense, Routes, Errors), `backend/crates/finance/docs/purchase-request-expenses.md`. Feature: `docs/product/features/purchase-requests-and-quotes.md`. Contract: `procurement_purchase_request_*`, `procurement_quote_*` (confirmed against `openapi.json` when the backend exists). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9, 6.13 (waiting for another module), 6.15 (the anatomy of an operation's page), 7.1, 7.4, 8, 9.

## Purpose

One request, completely: what was asked, what each store quoted (when anything was quoted), which store was chosen, whether it was approved, where and when it was bought, and what the finance module recorded for it. It is the page where the buyer works: the quotes are side by side with their totals, "Menor preço" is marked when there is something to compare, and the next step of the request is the one button the status block offers.

**A quote is never required.** A request with no quote is chosen, approved, and bought with the store and the value typed on the spot ("sem cotação", `choose-buy-dialog.md`). Then nothing is "Menor preço" and no reason is asked; the same when there is a single quote, because there is nothing to compare it with.

It follows the anatomy of 6.15: the header, then **the status block, always first**, then the record, the values, and the money.

The page never shows a number the member may not see. The prices (the quotes, the choice, the approval, the expense) come from the API only for who holds `quote:read`; without it the page is the request and its situation, in words.

## The lifecycle

The statuses are kept by the system; the page only offers the step each status allows (`choosing-and-buying.md`, The lifecycle). "Escolher loja" exists only while the company requires approval; "Marcar compra" only while it does not. With quotes the store is one of them; without quotes the store and the value are typed.

```mermaid
stateDiagram-v2
    state "Aguardando" as Waiting
    state "Em cotação" as Quoting
    state "Aguardando aprovação" as Awaiting
    state "Aprovado" as Approved
    state "Não aprovado" as Rejected
    state "Comprado" as Bought
    state "Cancelado" as Canceled
    [*] --> Waiting: Registrar pedido
    Waiting --> Quoting: Adicionar a primeira cotação
    Quoting --> Waiting: Remover a última cotação
    Waiting --> Bought: Marcar compra sem cotação, sem aprovação
    Waiting --> Awaiting: Escolher loja sem cotação, com aprovação
    Quoting --> Bought: Marcar compra, sem aprovação
    Quoting --> Awaiting: Escolher loja, com aprovação
    Awaiting --> Approved: Aprovar
    Awaiting --> Rejected: Não aprovar
    Awaiting --> Quoting: Desfazer escolha, se há cotações
    Awaiting --> Waiting: Desfazer escolha, se não há
    Approved --> Bought: Marcar compra
    Approved --> Quoting: Desfazer escolha, se há cotações
    Approved --> Waiting: Desfazer escolha, se não há
    Rejected --> Awaiting: Escolher loja, com aprovação
    Rejected --> Bought: Marcar compra, sem aprovação
    Bought --> Approved: Desfazer compra, se houve aprovação
    Bought --> Quoting: Desfazer compra, se não houve e há cotações
    Bought --> Waiting: Desfazer compra, se não houve e não há
    Waiting --> Canceled: Cancelar pedido
    Quoting --> Canceled: Cancelar pedido
    Awaiting --> Canceled: Cancelar pedido
    Approved --> Canceled: Cancelar pedido
    Rejected --> Canceled: Cancelar pedido
```

A Não aprovado request behaves as Em cotação, or as Aguardando when it has no quote. Turning approval off does not move a request that already waits for approval or is approved (AC-11): the approver may still decide, or the buyer undoes the choice and buys directly; the page offers both.

## Layout

Desktop, a request in Em cotação, approval off, three stores (AC-5, AC-6):

```
+------------------------------------------------------------------------------+
| Pedidos de compra / Pedido 012/2026                                          |
|                                                                              |
| Pedido 012/2026  [Em cotação]                      [ Editar ] [Mais ações v] |
| Zé (oficina) pediu em 14/10/2026                                             |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (i) Em cotação                                                           | |
| |     3 lojas consultadas. Menor preço: Loja B, R$ 410,00. Compare e marque| |
| |     a compra na loja escolhida.                    [ Adicionar cotação ] | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| O pedido                                                                     |
|   Item              Cimento CP-II 50 kg                                      |
|   Quantidade        10 sacos                                                 |
|   Solicitado por    Zé (oficina)                                             |
|   Data do pedido    14/10/2026                                               |
|   Observações       —                                                        |
|                                                                              |
| Cotações                                                                     |
| +--------------------------------------------------------------------------+ |
| | Loja                       Produto     Mão de obra        Total          | |
| |                            por Saco    por Saco                          | |
| |--------------------------------------------------------------------------| |
| | Casa do Construtor         R$ 38,00    R$ 5,00         R$ 430,00          | |
| |                                                    R$ 20,00 a mais       | |
| |                                              [ Marcar compra ] [..]      | |
| | Loja B [Menor preço]       R$ 41,00    R$ 0,00         R$ 410,00          | |
| |                                              [ Marcar compra ] [..]      | |
| | Loja C                     R$ 36,50    R$ 8,00         R$ 445,00          | |
| |                                                    R$ 35,00 a mais       | |
| |                                              [ Marcar compra ] [..]      | |
| +--------------------------------------------------------------------------+ |
| Total de cada loja: 10 sacos × (produto + mão de obra).                      |
|                                                                              |
| Ver o histórico deste pedido                                                 |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the quotes table may use the full width. With approval on, the button of each row is "Escolher loja" and the block's last sentence is "Compare e escolha a loja que vai para a aprovação."

Desktop, the same request after the purchase and with its expense recorded (AC-8, AC-20, AC-22):

```
| Pedido 012/2026  [Comprado]                        [ Editar ] [Mais ações v] |
| Zé (oficina) pediu em 14/10/2026                                             |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (v) Comprado: Loja B, R$ 410,00, em 14/10/2026                           | |
| |     Comprado por Marcelino.                                              | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| A despesa                                                                    |
|   Pago: R$ 400,00 · Loja B, cotação de R$ 410,00                             |
|   Ver a conta a pagar                                                        |
|                                                                              |
| O pedido ...                                                                 |
| Cotações (fixas: o pedido foi comprado) ...                                  |
```

Desktop, a request in Aguardando, approval off, nothing quoted yet: the buyer can quote or, when the purchase is small, mark it at once without any quote.

```
| Pedido 013/2026  [Aguardando]                      [ Editar ] [Mais ações v] |
| Zé pediu em 15/10/2026                                                       |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Aguardando                                                               | |
| |   Ainda não há cotações. Registre o preço de cada loja consultada, ou    | |
| |   marque a compra direto se ela não precisa de cotação.                  | |
| |   [ Adicionar cotação ]  [ Marcar compra sem cotação ]                   | |
| +--------------------------------------------------------------------------+ |
| O pedido ...                                                                 |
| Cotações   (nenhuma ainda)                                                   |
```

The first button is the page's one primary; the second is `outline` (with approval on, "Escolher loja sem cotação"). On a phone both are under the title, stacked, full width at 44 px, the primary first.

Desktop, bought without a quote and still missing its expense (AC-8a, AC-20):

```
| +--------------------------------------------------------------------------+ |
| | (v) Comprado: Agropecuária São José, R$ 380,00, em 15/10/2026 ·          | |
| |     sem cotação                                                          | |
| |     Comprado por Marcelino.                                              | |
| +--------------------------------------------------------------------------+ |
| +--------------------------------------------------------------------------+ |
| | (!) Falta lançar                                                         | |
| |     A compra de R$ 380,00 ainda não virou despesa no financeiro. Se o   | |
| |     item entra no estoque, como a gasolina do tanque da fazenda, lance a | |
| |     compra de insumos. Se não entra, como a gasolina posta direto no     | |
| |     carro, lance só a conta a pagar.                                     | |
| |         [ Lançar despesa ]   Lançar como compra de insumos               | |
| +--------------------------------------------------------------------------+ |
```

Phone (360 px), a request in Em cotação:

```
+--------------------------------+
| < Pedidos de compra            |
| Pedido 012/2026                |
| [Em cotação]                   |
| Zé (oficina) · 14/10/2026      |
| [      Adicionar cotação     ] |
| [ Editar ]        [Mais ações] |
|                                |
| (i) Em cotação                 |
|     3 lojas consultadas...     |
|                                |
| O pedido                       |
|  Item                          |
|  Cimento CP-II 50 kg           |
|  Quantidade   10 sacos         |
|  ...                           |
| Cotações                       |
|--------------------------------|
| Loja B [Menor preço]        [..]|
| R$ 410,00                      |
| Produto R$ 41,00 + mão de obra |
| R$ 0,00, por saco              |
| [      Marcar compra         ] |
|--------------------------------|
| Casa do Construtor          [..]|
| R$ 430,00 · R$ 20,00 a mais    |
| ...                            |
+--------------------------------+
```

On a phone each store is a block (the name and its marks, the total in `text-lg` semibold, the difference, the two prices as one line of text, the row button full width at 44 px, the menu at the top right); the stores stay in the order they were registered. The primary button is under the title (`md:hidden` there, and the block keeps only its text below 768 px, so one primary button is on the screen at a time).

## Components

`PageHeader` with `Breadcrumb`, `StatusBadge`, `Alert` (the status block and the expense block, with `AlertTitle` as an `h2`), `LabeledValue` (`dl`), `Table`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `Empty`, `Dialog` (`quote-dialog.md`, `choose-buy-dialog.md`, `approval-dialog.md`, `cancel-and-undo-dialogs.md`), `ConfirmDialog` (`simple`: the undos), `Skeleton`, `Spinner`, `RequirePermission`. Local to `features/procurement`: `RequestStatusBadge`, `QuoteTable` (the table above and its phone blocks), `RequestStatusBlock` (the texts of the table below), `ExpenseBlock`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Pedidos de compra / Pedido 012/2026" (the first item goes to `/comercial/compras/pedidos`); below 640 px a single link "Pedidos de compra" |
| Title | "Pedido 012/2026" (the number, `number`) |
| Badges | the situation (6.9 addition in `purchase-requests.md`), then the mark "Falta lançar" or "Despesa desfeita" for who sees it (none while the page waits for the expense just launched) |
| Description | "{quem pediu} pediu em {data do pedido}" |
| Primary button (phones only) | the status block's button, below 768 px (`md:hidden`); from 768 px it is in the block |
| Button "Editar" | `outline`; owner or `purchase_request:update`; not Cancelado; goes to `/comercial/compras/pedidos/{id}/editar` |
| Menu "Mais ações" | see below |

**Menu "Mais ações"** (named "Mais ações do pedido 012/2026"; shows only what the member may do and the status allows):

| Item | Visible when | What it does |
|---|---|---|
| Desfazer escolha | owner or `quote:update`; status Aguardando aprovação or Aprovado | the confirmation of `cancel-and-undo-dialogs.md` |
| Desfazer compra | owner or `quote:update`; status Comprado. **Disabled** while the expense is recorded (`expense.recorded` is true), with the second line "O pedido já tem despesa lançada. Desfaça a despesa antes." (the API's message) | the confirmation of `cancel-and-undo-dialogs.md` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=purchase_request&registro={id}` |
| Cancelar pedido | owner or `purchase_request:delete`; after a `Separator`, `text-destructive`; any status but Cancelado. **Disabled** when Comprado, with the second line "Já foi comprado. Desfaça a compra antes." | the dialog of `cancel-and-undo-dialogs.md` |

## The status block

One `Alert`, always first, whose title is the `h2` with the hidden prefix "Situação: ". The variant and the texts follow the status; the button is the one primary of the page (from 768 px; on phones it is under the title). `{loja}` and `{R$}` come from `choice` (`store_name`, `amount`) or `approval` (the same names); a member without `quote:read` gets the texts of the last paragraph and no button that needs a price.

| Status | Variant | Title (`h2`) | Text | Button |
|---|---|---|---|---|
| Aguardando | default | "Aguardando" | "Ainda não há cotações. Registre o preço de cada loja consultada, ou marque a compra direto se ela não precisa de cotação." (with approval on, "…ou escolha a loja direto…") | "Adicionar cotação" (`default`; owner or `quote:create`) and, beside it, `outline`: "Marcar compra sem cotação" (approval off) or "Escolher loja sem cotação" (approval on), for the owner or `quote:update` |
| Em cotação | `info` | "Em cotação" | "{n} lojas consultadas. Menor preço: {loja}, {R$}." (a tie: "Menor preço: {loja} e {loja}, {R$}."), then, without approval, "Compare e marque a compra na loja escolhida."; with it, "Compare e escolha a loja que vai para a aprovação." With **one** quote there is nothing to compare: "1 loja consultada." and "Marque a compra nessa loja, ou registre outras cotações." (with approval, "Escolha essa loja, ou registre outras cotações.") | "Adicionar cotação" |
| Aguardando aprovação | `warning` | "Aguardando aprovação: {loja}, {R$}" | "Escolhida por {chosen_by_name} em {data}." (without the name: "Escolhida em {data}.") and, when there is one, "Motivo da escolha: {motivo}." A choice without a quote has no reason and reads "Compra sem cotação." Then, for who may undo the choice, "Para mudar a loja, use “Desfazer escolha” em “Mais ações”." | "Aprovar" (`default`) and "Não aprovar" (`outline`), for the owner or `purchase_approval:create` |
| Aprovado | `success` | "Aprovado: {loja}, {R$}" | "Aprovado por {nome} em {data}." and, when there is one, "Observação: {nota}." | "Marcar compra" (owner or `quote:update`): the approved choice only |
| Não aprovado | `warning` | "Não aprovado: {loja}, {R$}" (AC-10) | "{nome} em {data}." then "Observação: {nota}." when there is one, then "Escolha outra loja ou corrija as cotações." (a request with no quote: "Escolha outra loja, ou registre cotações.") | "Adicionar cotação" (`default`) and, when the request has no quote, `outline` "Marcar compra sem cotação" or "Escolher loja sem cotação" |
| Comprado | `success` | "Comprado: {loja}, {R$}, em {dd/MM/yyyy}" (the shape of "Aprovado: …" and "Não aprovado: …", decided by the user; it avoids a wrong article before a typed store name) and, without a quote, the same followed by " · sem cotação" (AC-8, AC-8a, worded by `product-owner` in this shape) | "Comprado por {quem comprou}." and, when there is one, "Motivo da escolha: {motivo}." and, when it was approved, "Aprovado por {nome} em {data}." | none (the expense block follows) |
| Cancelado | default | "Cancelado" | "Motivo: {motivo}. Cancelado em {data}." and "As cotações ficam guardadas abaixo." | none |

Without `quote:read` the same statuses read: Aguardando "O pedido espera o comprador consultar as lojas."; Em cotação "O comprador está consultando as lojas."; Aguardando aprovação "A compra espera a decisão de quem aprova."; Aprovado "A compra foi aprovada e vai ser feita."; Não aprovado "A compra não foi aprovada. O comprador vai escolher outra loja."; Comprado, title "Comprado em {dd/MM/yyyy}" and "Comprado por {quem comprou}."; Cancelado as above. The titles carry no store and no value.

`{nome}` is the approver's name (`approval.decided_by_name`); when it is `null` it reads "Aprovador não encontrado" (the person is no longer in the system). `{chosen_by_name}` is who chose or bought (`choice.chosen_by_name`). A date with a time reads "14/10/2026 às 15:30".

**Which button, by who is looking.** Aguardando aprovação shows "Aprovar" and "Não aprovar" only to who may decide; the buyer who may not sees the text and, if he can undo the choice, the menu item. Nothing requires the approver to differ from whoever chose the store (the owner can do both). If the member has no permission for the button of the status, the block is only text. "Marcar compra" in Aprovado opens the face "loja aprovada" of `choose-buy-dialog.md`, for a quoted store and for one typed without a quote alike.

**With an amount in the settings** (`approval_from`), each quote's button follows its own total: "Marcar compra" below the amount, "Escolher loja" from it on. A request with no quote has "Compra sem cotação". The text of Em cotação follows the lowest total (the only quote's, when there is one), and Aguardando and Em cotação add the line "A compra de R$ 500,00 ou mais espera a aprovação."

**Approval turned off meanwhile,** or the amount raised above the purchase's. A request in Aguardando aprovação or Aprovado stays as it is (AC-11). While the company does not require approval for that value the block of Aguardando aprovação adds the line "A companhia não exige mais aprovação para esta compra. Quem aprova ainda pode decidir; ou desfaça a escolha e marque a compra direto."

## Content below the block

### A despesa

Drawn for a request that is Comprado, or that has an expense (the expense is kept whatever the status, `choosing-and-buying.md`, The expense). It is an `Alert` when something is missing and plain text when it is done. Never drawn for a request not bought without an expense. (Slice 2.)

| Case | What the member sees | Button |
|---|---|---|
| Comprado, nothing recorded (`pending_expense`) | `warning`, title "Falta lançar", text "A compra de {R$} ainda não virou despesa no financeiro." and the line that says when each kind fits. **Request with a stock product:** "O produto pode entrar no estoque, como a gasolina do tanque da fazenda: lance a compra de insumos. Se não entra, como a gasolina posta direto no carro, lance só a conta a pagar." **Request without one:** "Lance a conta a pagar. Se o item entra no estoque, como a gasolina do tanque da fazenda, lance a compra de insumos." Without `quote:read` the first sentence is "A compra ainda não virou despesa no financeiro." | "Lançar despesa" (`default`: the suggested kind, see below) and, beside it, the `link` button of the other kind: "Lançar como conta a pagar" or "Lançar como compra de insumos" |
| Expense recorded (`expense.recorded` is true) | the section "A despesa" with one line that says the expense's state and what it came from. The state is "Despesa lançada: R$ 400,00" while `expense.payment` is `open` or `null`, "Pago em parte" when `partial`, "Pago: R$ 400,00" when `paid`; then "· Loja B, cotação de R$ 410,00" (AC-22), or, for a purchase without a quote, "· Agropecuária São José, R$ 380,00, sem cotação" (AC-22a); under it the link "Ver a conta a pagar" (an `origin` of `title`, to `/financeiro/contas-a-pagar/{origin_id}`, with `title:read`) or "Ver a compra de insumos" (`input_purchase`, to `/financeiro/compras-de-insumos/{origin_id}`, with `input_purchase:read`); plain text when the member may not open it. Without `quote:read`: the single line "Despesa lançada." | none |
| Expense undone (`recorded` is false) | `warning`, title "Despesa desfeita", text "A conta a pagar foi removida, ou a compra de insumos foi cancelada. Falta lançar a despesa de novo." | "Lançar despesa" and the other kind, as in the first row |
| Just launched (arrived from the finance form with `?despesa=lancada`, or its bill was just created in the window of the purchase and finance is slow: the page writes the same parameter) | `info` with `Spinner` and the text "Estamos atualizando o pedido.", without saying that the expense exists, because the address can be typed by hand. The page asks for the request every 3 seconds, up to 40 times, paused while the tab is hidden (6.13); when the expense arrives a polite status says "Despesa lançada: R$ 400,00." and the parameter leaves the URL. After 2 minutes: "O financeiro ainda não respondeu. Isso pode levar alguns minutos." and the `outline` `sm` button "Atualizar" | none |

**Which kind is suggested, and who sees what.** The finance module accepts either kind for any request: the input purchase enters the stock, the payable does not. The page **suggests the input purchase when the request names a stock product** (`product_id`) and the payable otherwise (`finance`, "Either kind, for any request"); the person may switch with the `link` button, and the text above says when each fits. "Lançar despesa" is the suggested kind when the member may register it, otherwise the other kind when he may; the `link` button shows only the other kind and only when he may register it too. With neither permission (`input_purchase:create`, `title:create`) nothing is drawn (AC-26). All of it also needs the request in Comprado with `pending_expense` true and `purchase_request:read` (he is on the page). The routes are `/financeiro/compras-de-insumos/nova?pedido={id}` and `/financeiro/contas-a-pagar/nova?pedido={id}` (`expense-from-request.md`).

**Created with the purchase (#181).** Who buys may give the supplier, the category and the due date in the window of the purchase (`choose-buy-dialog.md`): the request then arrives here Comprado and with "Despesa lançada", without passing through "Falta lançar".

**Undoing.** The expense is undone in the finance module: the payable is removed (`title.md`), or the purchase of supplies is canceled (`input-purchase.md`). The request then shows "Despesa desfeita" (AC-24). An input purchase reverted because its payable was already settled stays the request's expense, as its payable does. The value shown follows a payable's new total, and the state follows its payments.

### O pedido

A `dl` of `LabeledValue`s (an empty value is "—" with the hidden text "não informado"):

| Label | Content | API field |
|---|---|---|
| Item | the item as typed | `item` |
| Produto do estoque | the name as a link to `/estoque/produtos/{product_id}` (with `product:read`); "Produto removido" when `product_name` is `null`; only when the request names a product | `product_id`, `product_name` |
| Quantidade | the number and the unit ("10 sacos", "2,5 metros lineares"), up to 3 decimals without trailing zeros | `quantity`, `unit` |
| Solicitado por | the typed name | `requested_by` |
| Data do pedido | date | `requested_on` |
| Observações | the notes | `notes` |

### Cotações

Drawn for who holds `quote:read`; for anyone else the section is **not drawn and nothing is said** (the page never hints at data the member may not see). The table is the comparison.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Loja | the store's name (as typed), then the marks: **Menor preço** (`success`, `TrendingDown`; every store with the lowest total, so a tie marks each; **only when the request has two quotes or more**), and, on the store of the choice, **Escolhida** (Aguardando aprovação; `info`, `CircleDot`), **Aprovada** (Aprovado; `success`, `ThumbsUp`), or **Comprada** (Comprado; `success`, `CheckCircle2`) | left | `quotes[].store_name`, `.lowest`, `choice.quote_id` |
| Produto, "por {unidade}" | `Money` of the product's unit price | right, `tabular-nums` | `quotes[].product_unit_price` |
| Mão de obra, "por {unidade}" | `Money` of the labor's unit price ("R$ 0,00" when none) | right, `tabular-nums` | `quotes[].service_unit_price` |
| Total | `Money`, semibold: the quantity times both prices, rounded half up (the API's number; AC-6). Below it, on a store that is not the lowest, "R$ 20,00 a mais" in `text-muted-foreground` (the total minus `lowest_total`); not drawn with a single quote | right, `tabular-nums` | `quotes[].total`, `lowest_total` |
| (Ações) | the row button and the `MoreHorizontal` menu | right | — |

Under the table, `text-sm text-muted-foreground`: "Total de cada loja: {quantidade} {unidade} × (produto + mão de obra)." The stores stay in the order they were registered (the API's); the screen does not sort, so adding a quote never moves the others.

**The row button, by status** (owner or `quote:update`):

| Status | Button of each store |
|---|---|
| Em cotação or Não aprovado, approval off | "Marcar compra" (name "Marcar compra ({loja})") opens `choose-buy-dialog.md` in buy mode |
| Em cotação or Não aprovado, approval on | "Escolher loja" (name "Escolher {loja}") opens it in choose mode |
| Aprovado | "Marcar compra" on the approved store only; the others have none (the API would answer `choice_not_approved`) |
| Aguardando aprovação, Comprado, Cancelado | none |

**The row menu** ("Ações da cotação {loja}"): "Arquivos", in every status, which opens the quote's sheet with its details and files (the same block as in the task, see `../tasks/task-with-quotes.md`; who may send is what the API answers in `meta.can_send`, true also for the member who registered that quote and has no `quote:update`, and each file offers "Remover" only when its `removable` is true; without it and without files the block says "Nenhum arquivo."; up to 5 files); "Corrigir cotação" (owner or `quote:update`) and, after a `Separator`, "Remover cotação" (owner or `quote:delete`, `text-destructive`); these two only in Em cotação and Não aprovado. They open `quote-dialog.md` and its removal confirmation.

**When the quotes are locked** a line sits between the heading and the table: Aguardando aprovação and Aprovado, "A loja já foi escolhida. Para mudar uma cotação, desfaça a escolha."; Comprado, "O pedido foi comprado. Para mudar uma cotação, desfaça a compra."; Cancelado, "O pedido está cancelado. As cotações ficam como estavam."

**Empty** (no quote). Aguardando or Não aprovado: `Empty` with icon `Store`, title "Nenhuma cotação ainda", text "Registre o que cada loja cobrou pelo produto e pela mão de obra, ou marque a compra direto se ela não precisa de cotação. Pode ser quantas lojas você consultar.", and "Adicionar cotação" for who may (on desktop `outline`, because the block's button is the primary); without `quote:create` the text is "O comprador ainda não registrou cotações." A request that was chosen or bought without a quote (Aguardando aprovação, Aprovado, Comprado, Cancelado): the heading and the single line "Este pedido não tem cotações: a loja e o valor foram digitados na compra." (no table, no button).

### Ver o histórico deste pedido

A link, for an owner or `change_record:read`, to `/auditoria/alteracoes?entidade=purchase_request&registro={id}`. The audit keeps the quotes that were removed (AC-18).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the request with its quotes; the rule of approval | `GET /purchase-requests/{id}` (`procurement_purchase_request_get`), `GET /procurement/settings` (`procurement_settings_get`) |
| Adicionar cotação; Corrigir cotação; Remover cotação | the dialog / the confirmation | `POST /purchase-requests/{id}/quotes`, `PATCH` and `DELETE …/quotes/{quote_id}` (`procurement_quote_register`, `_update`, `_remove`); see `quote-dialog.md` |
| Escolher loja; Marcar compra (with or without a quote) | the dialog | `POST /purchase-requests/{id}/choose`, `POST …/buy` (and `POST /titles`, with the bill); see `choose-buy-dialog.md` |
| Aprovar; Não aprovar | the dialog | `POST …/approve`, `POST …/reject`; see `approval-dialog.md` |
| Desfazer escolha; Desfazer compra; Cancelar pedido | the confirmations | `POST …/undo-choice`, `POST …/undo-buy`, `POST …/cancel`; see `cancel-and-undo-dialogs.md` |
| Lançar despesa; Lançar como conta a pagar; Lançar como compra de insumos | goes to the finance form with the request | none; see `expense-from-request.md` |
| Editar | goes to the form | none |
| Atualizar (after the wait for the expense ran out, or in a conflict) | asks the request again | `GET /purchase-requests/{id}` |

Every write sends the request's `version` as the page read it; the answer is the whole request, and the page replaces what it showed with it (no second read). The status block, the buttons, the table, and the menu are all recomputed from that answer, so after any action the person sees the new status at once.

## What the response carries

As documented (flat names): `id`, `number` (`012/2026`), `requested_on`, `item`, `product_id`, `product_name`, `quantity` (a decimal string), `unit`, `requested_by`, `notes`, `status`, `pending_expense`, `quotes[]` (`id`, `store_name`, `product_unit_price`, `service_unit_price`, `total`, `lowest`), `lowest_total`, `choice` (`quote_id` or `null`, `store_name`, `amount`, `lowest` or `null`, `reason`, `chosen_by`, `chosen_by_name`, `chosen_at`), `approval` (`decision`, `quote_id`, `store_name`, `amount`, `note`, `decided_by`, `decided_by_name`, `decided_at`), `bought` (`bought_on`, `bought_by`), `cancellation` (`reason`, `canceled_at`), `expense` (`origin`, `origin_id`, `amount`, `recorded`), `version`, `created_at`. For a caller without `quote:read`, `quotes`, `lowest_total`, `choice`, `approval`, and `expense` are `null`; `bought`, `cancellation`, `pending_expense`, and `status` are not. The page reads "sem cotação" from `choice.quote_id === null`.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then the skeleton of the block, of a `dl`, and of the table |
| Loaded | as in the layout |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para pedidos de compra" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available | `NotAvailableState` |
| Settings could not be read | `Alert` warning above the table: "Não foi possível saber se a companhia exige aprovação." and "Tentar de novo"; the buttons that depend on the rule (the row buttons and the two "sem cotação" ones) are not drawn until it is read (a wrong guess would end in `approval_required` or `approval_not_required`) |
| 409 `conflict`, or a 422 that says the status changed (`purchase_request_choice_made`, `purchase_request_bought`, `purchase_request_canceled`, `purchase_request_not_awaiting_approval`, `purchase_request_no_choice`) | shown inside the dialog that tried it (each dialog's spec): the API's message and "Atualizar", which reads the request again and closes the dialog; on a 409, the quote dialog and "Escolher {loja}?" stay open with what was typed and list what changed |
| Canceled | read-only: no button, no menu but "Ver histórico" and each quote's "Arquivos"; the table and the block say so |
| Success | the toast of the action and the new state of the page |

## Responsive

360 px as described under Layout. The dialogs are full width at the bottom, with rounded top corners and stacked footers (6.4). The row buttons and the menu items are at least 44 px high. The table of the quotes is not drawn below 768 px: the blocks replace it, so nothing scrolls sideways.

## Accessibility

- `h1` "Pedido 012/2026" (`<title>` "Pedido 012/2026 · {APP_NAME}"); the status block title, "O pedido", "Cotações", and "A despesa" are `h2`; the pairs are `dl`; the table has a hidden `caption` "Cotações do pedido 012/2026" and `th scope="col"`; the column heads read "Preço por unidade, por saco" and "Preço da mão de obra, por saco".
- "Menor preço", "Escolhida", "Aprovada", and "Comprada" are words with icons; "R$ 20,00 a mais" is text; no row is distinguished by color or background alone.
- Every row button names its store ("Marcar compra (Loja B)", "Escolher Loja B"); the menu button is named "Ações da cotação Loja B". The two "sem cotação" buttons say it in their names.
- A change of the cheapest store is announced politely after a quote is saved, corrected, or removed, when there are two quotes or more: "Menor preço: Loja B." (and "Menor preço: Loja A e Loja B." in a tie).
- After an action the focus goes to the status block's heading (the block was redrawn); after a quote is added or corrected, to the row of that store (the heading of the table when it was removed); a closed dialog otherwise returns focus to its opener.
- While the expense is awaited, the info `Alert` is a `role="status"`; its end is announced politely.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-5, AC-6 (a store's total, "Menor preço", the tie, the rounding) | the table; the totals are the API's |
| AC-8 (bought: "Comprado: Loja B, R$ 410,00, em 14/10/2026", in "Falta lançar") | the status block and the expense block |
| AC-8a, AC-8b, AC-8c (a purchase without a quote: the block's title ends in "· sem cotação"; a store not quoted is refused with quotes; approval of a typed store) | the status block, the "sem cotação" buttons, `choose-buy-dialog.md` |
| AC-9, AC-10 (approval: Aguardando aprovação, Aprovado, Não aprovado with the note and the approver) | the status block, the row buttons |
| AC-11, AC-11a, AC-11b (approval turned off keeps the status; the notices) | the extra line of Aguardando aprovação; the notices are in the dialogs |
| AC-12, AC-13 (what the status locks; undo; the last quote removed) | the locked lines, the menu, the table |
| AC-14 (cancel, final) | the menu, the block of Cancelado |
| AC-17 (without `quote:read`: no prices) | "Without `quote:read`" in the block, the absent sections |
| AC-20 to AC-22a (Lançar despesa, the expense's state, the quote used or "sem cotação") | "A despesa" |
| AC-21a (either kind of expense for any request, one suggested) | "A despesa": the suggested button and the `link` button |
| AC-24, AC-25 ("Despesa desfeita"; "Desfazer compra" refused while it has an expense) | "A despesa", the disabled menu item |
| AC-26 (the button hidden without permission) | the rule of "Lançar despesa" |

## Open points

- **The title of Comprado** is "Comprado: {loja}, {R$}, em {data}" (the user chose the neutral form over "Comprado na {loja} por …", because the store is typed and the article would be wrong for some names). AC-8 and AC-8a, which still say "Comprado na Loja B por R$ 410,00 em 14/10/2026", are being reworded by `product-owner`; the tests follow the new wording.
- **Where the "other kind" of expense sits.** The `link` button beside "Lançar despesa" is the lightest way to let the clerk switch without a second screen; the finance forms also say, when they are opened on the non-suggested kind, which kind fits when (`expense-from-request.md`).
- The audit entity value `purchase_request` for "Ver histórico" is confirmed when the module exists (`screens/audit/change-records.md`).
- The text "Aprovador não encontrado" covers the person who was erased; the module keeps the id as history (`integration.md`, Events).

## Refused requests and purchases above the limit (2026-12-29)

- `approval_refused`: while the company requires approval, the screens treat the request as above any limit ("Escolher loja", never "Marcar compra").
- Bought without approval, approval on with `approval_from`, and the expense reaching it: warning note under "A despesa" and in the expense form (which checks the total being typed): "Comprado sem aprovação: a despesa de R$ X chega ao valor que pede aprovação (a partir de R$ Y)." It does not block.
