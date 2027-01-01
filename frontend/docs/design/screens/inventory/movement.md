# Um movimento

**Route:** `/estoque/movimentos/{id}` · **Layout:** App · **Users:** the office clerk and the owner or manager (to check a movement and, when it was a mistake, to reverse it) · **Permission to open:** owner or `movement:read`; to reverse, owner or `movement:create`

Rules: `backend/crates/inventory/docs/movements.md` (Movement, MovementLine, Value objects), `backend/crates/inventory/docs/stock-balances.md` (Average cost), `backend/crates/inventory/docs/tickets-and-purchases.md` (Purchases, Input purchases, Tickets), `backend/crates/inventory/docs/transfers-and-reversals.md` (Transfer purposes, Reversing a movement, Transfer between companies). Patterns: `design-system.md` 3.5 (Detail), 6.5 (estorno), 6.7, 6.9, 7.1, 7.2, 8, 9.

## Purpose

Show one movement completely: what it was, when it happened, where it came from, why, and each balance it changed with the quantity and, for products that are not grain, the cost. And, for the few movements that can be undone, offer the estorno.

A movement is never edited or deleted. This page tells the person how a mistake is fixed in each case, so nobody has to guess.

## Layout

```
+------------------------------------------------------------------------------+
| Movimentos / Saída de Diesel S10                                             |
|                                                                              |
| Saída de Diesel S10   [Saída]                            [ Estornar ]        |
|                                                                              |
| O movimento                                                                  |
|   Aconteceu em    14/10/2026 14:30                                           |
|   Registrado em   14/10/2026 14:32                                           |
|   Origem          Manual                                                     |
|   Usado na safra  Soja 2025/26                                               |
|   Comprador       —                                                          |
|   Motivo          Abastecimento da colheitadeira                             |
|                                                                              |
| Linhas do movimento                                                          |
| +--------------------------------------------------------------------------+ |
| | Produto      Dono                  Safra   Quantidade        Custo       | |
| | Diesel S10   Estoque da companhia  —       −1.200 L       R$ 7.320,00    | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Como corrigir                                                                |
|   (texto conforme o tipo; ver abaixo)                                        |
|                                                                              |
| Ver o histórico deste movimento                                              |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the lines table may use the full width. A reversed movement (`reversed_by_id` is not `null`) has the badge "Estornado" next to the kind badge and, under "Origem", the row "Estornado por" with the link "Ver o estorno" to `/estoque/movimentos/{reversed_by_id}`. A reversal has the row "Estorno do movimento" with the link "Ver o movimento original" to its `origin_id`. The links carry no date: the API gives the id only, and the page does not fetch the other movement to write it.

Phone (360 px): the pairs stack; each line is a block: the product as a heading, then "Dono", "Safra", "Quantidade", and "Custo" as labelled pairs. "Estornar" goes under the title, full width, `outline`.

## Components

`PageHeader` with `Breadcrumb`, `LabeledValue` (`dl`), `Table`, `Badge`, `Quantity`, `Money`, `DateTime`, `Button` (`outline`), `ReverseMovementDialog` (a `simple` `ConfirmDialog` for purchase, sale, and purchase of supplies, with the field "Motivo do estorno" for a purchase of grain; a `Dialog` with the field "Motivo do estorno" for a manual exit, loss, or adjustment, 6.5), `NegativeBalanceConfirm` (`inventory/negative-balance.md`, section 4), `Input`, `Alert`, `Skeleton`, `RequirePermission`.

## Content

**Title:** "{Tipo} de {produto}": "Entrada de Soja", "Saída de Diesel S10", "Transferência de Soja", "Ajuste de Ureia 46%", "Perda de Soja", "Estorno de Soja". The kind badge comes from 6.9. The product is the `product_name` of the first line of the active company (a line of another company has no names).

| Label | Content | Shown when | API field |
|---|---|---|---|
| Aconteceu em | `DateTime` | always | `occurred_at` |
| Registrado em | `DateTime` | always | `created_at` |
| Origem | "Manual", "Ticket", "Compra", "Compra de insumo", "Aplicação no talhão", "Fechamento de safra", or "Estorno"; for "Ticket", the text is a link to `/balanca/tickets/{origin_id}` with `ticket:read`; for "Compra", a link to `/comercial/compras/{origin_id}` with `purchase:read`; for "Compra de insumo", a link to `/financeiro/compras-de-insumos/{origin_id}` with `input_purchase:read`; for "Aplicação no talhão", a link to `/lavoura/aplicacoes/{origin_id}` with `field_application:read`; for "Fechamento de safra", a link to `/comercial/fechamentos-de-safra/{origin_id}` with `finance_report:read` (without the permission each stays plain text) | always | `origin`, `origin_id` |
| Objetivo | "Compra", "Venda", or "Correção" | a transfer inside one company | `transfer_purpose` |
| Comprador | the partner's name | an exit with a buyer | `counterparty_name` (`counterparty_id` is the buyer's id) |
| Usado na safra | the harvest's name, as a link to `/estoque/safras/{id}/custos` (with `harvest:read`) | an exit or loss of a product that is not grain, when it says so | `used_in_harvest_name`, `used_in_harvest_id` |
| Motivo | the text | when there is one (adjustments and losses always have one; a reversal has the one typed in "Motivo do estorno", when typed) | `reason` |
| Estorno do movimento | link to the original | origin Estorno | `origin_id` (a reversal's `origin_id` is the movement it undid) |
| Estornado por | link to the reversal | the movement was reversed | `reversed_by_id` (Q21, decided) |

**Linhas do movimento:** one row per balance it changed.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Companhia | the company's name; only when the movement is a transfer between companies. The active company's name comes from `GET /company`; the other one's from its line's `company_name`, or "Outra companhia" when it is `null` (that company was removed) | left | the line's `company_id`, `company_name` |
| Produto | `product_name`; "Produto de outra companhia" in `text-muted-foreground` for a line of another company (its `product_id`, `owner_id`, `harvest_id` and names are `null`) | left | `product_id`, `product_name` |
| Dono | `owner_name`; "Estoque da companhia" when `owner_id` is `null`; "Parceiro removido" when `owner_id` is set and `owner_name` is `null`; "—" for a line of another company | left | `owner_id`, `owner_name` |
| Safra | for grain, `harvest_name` or "Sem safra" (`harvest_id` `null`); otherwise "—" | left | `harvest_id`, `harvest_name` |
| Quantidade | signed `Quantity`; for grain, the sacas under the kilos. For a line of another company, the quantity is shown in the unit of the active company's line, because a transfer between companies keeps category, sub-item, and unit | right | `quantity`, `unit` |
| Custo | `Money`, **without sign** (the sign of the quantity already says if it entered or left); "—" for grain | right | `cost` (the API sends it signed, like the quantity: the screen shows its absolute value) |

## Como corrigir (what the page says in each case)

The block appears when the movement is not already reversed. It is plain text, with the action when there is one.

| The movement | Text | Action |
|---|---|---|
| A transfer with purpose Compra or Venda (except the charge of a grain debt, below), or an entry of a purchase of supplies | With `movement:create` (or owner): "Se este movimento foi registrado por engano, você pode estornar. O estoque volta ao que era e o movimento original continua no histórico." Without it: "Quem pode registrar movimentos pode estornar este movimento. O estoque volta ao que era e o movimento original continua no histórico." | the button "Estornar" (owner or `movement:create`); without the permission there is no button, only the second text, which says who can |
| The charge of a grain debt (origin Dívida de grão, purpose Venda) | While the undo is off: "Por enquanto a cobrança de uma dívida de grão não pode ser estornada." Once on: "Só o dono estorna esta cobrança, em Dívidas de grão, na aba Histórico." | the link "Ver o histórico das dívidas" to `/estoque/dividas-de-grao?aba=historico`; no "Estornar" button |
| A transfer with purpose Correção | "Uma correção se desfaz com outra correção." | the link "Registrar outra correção" to `/estoque/movimentos/novo?tipo=transfer` |
| A movement of a ticket (origin Ticket) | "Este movimento veio de um ticket. Para desfazer, desfaça o lançamento no ticket." | the link "Ver o ticket" to `/balanca/tickets/{origin_id}` (with `ticket:read`; without it the text stays and there is no link) |
| An exit of an application (origin Aplicação no talhão) | "Esta saída é desfeita cancelando a aplicação." | the link "Ver a aplicação" to `/lavoura/aplicacoes/{origin_id}` (with `field_application:read`; without it the text stays and there is no link); no "Estornar" button. Its "Usado na safra" row shows the plantio's safra as for any exit |
| The adjustment of a harvest closing (origin Fechamento de safra) | "Este ajuste vem do fechamento da safra e não pode ser estornado. Se estiver errado, registre outro ajuste." The movement is an **Ajuste** that increases the company's own stock of the harvest, with the reason "Sobra técnica do fechamento da safra {Soja 2025/26}" | the link "Ver o fechamento" to `/comercial/fechamentos-de-safra/{origin_id}` (with `finance_report:read`) and no "Estornar" button; "Registrar ajuste" (with `movement:create`) |
| A manual exit, loss, or adjustment (origin Manual; #83) | With `movement:create` (or owner): "Se este movimento foi registrado por engano, você pode estornar. O estoque volta ao que era e o movimento original continua no histórico." For an exit or loss with "Usado na safra", the first sentence ends "…volta ao que era, o custo sai da safra {safra} e o movimento original continua no histórico." Without the permission: "Quem pode registrar movimentos pode estornar este movimento. O estoque volta ao que era e o movimento original continua no histórico." | the button "Estornar" in the header (owner or `movement:create`); no second button in the block |
| Any other (a manual entry; a reversal) | "Este movimento não pode ser estornado. Para corrigir um erro, registre um ajuste ou uma transferência de correção." | the links "Registrar ajuste" and "Registrar transferência" (with `movement:create`) |

## Estorno

The button "Estornar" opens the shared component `ReverseMovementDialog` (`components/shared`): the pages of a purchase, a sale, and a purchase of supplies in finance (`screens/finance/purchase.md`, `sale.md`, `input-purchase.md`) open the same dialog on their movement, so the words are written once, here. It has two variants:

- **Purchase, sale, purchase of supplies** (below): a `simple` `ConfirmDialog` (6.5). **A purchase of grain asks the required "Motivo do estorno"** (item 161), whether it was registered in Compras or typed in the stock. A sale and a purchase of supplies keep **no field** (2026-11-19, Q-FE-2) and send no body.
- **A manual exit, loss, or adjustment** (#83, `docs/product/features/manual-movement-reversal.md`, S2): a `Dialog` with the optional field "Motivo do estorno" and, when a partner's balance would go below zero, the confirmation step of #82. See [Estorno of a manual movement](#estorno-of-a-manual-movement).

The audit record holds who did it and when in both.

### Estorno of a purchase, a sale, or a purchase of supplies
```
+------------------------------------------------------------+
| Estornar a compra de Soja?                                 |
| O estoque volta ao que era antes. O movimento original     |
| continua no histórico e um movimento de estorno é criado.  |
| O financeiro cancela a compra e estorna a conta a pagar    |
| dela. Se a conta já tem baixa, o estorno é recusado:       |
| estorne antes as baixas da conta.                          |
| A nota ligada a esta compra, se houver, pode ser usada de  |
| novo: as opções ficam na página dela.                      |
|                                                            |
| (!) A conta a pagar desta compra tem baixa de R$ 10.980,00.|
|     Ver a conta a pagar                                    |
|                                                            |
| Motivo do estorno                                          |
| [______________________________________________________]   |
|                                                            |
|                          [ Cancelar ] [ Estornar ]         |
+------------------------------------------------------------+
```

- **Title:** "Estornar {registro}?", where the registro is "a compra de {produto}", "a venda de {produto}", or "a compra de insumos" (the entries of a purchase of supplies).
- **Body:** the first two sentences always; the financial sentences by case (the finance rules are settled, `crates/finance/docs/stock-and-pricing.md`, step 5):
  - **Purchase:** "O financeiro cancela a compra e estorna a conta a pagar dela. Se a conta já tem baixa, o estorno é recusado: estorne antes as baixas da conta." and then "A nota ligada a esta compra, se houver, pode ser usada de novo: as opções ficam na página dela." (`docs/product/features/note-to-purchase.md`, AC-43)
  - **Sale:** "O financeiro cancela a venda, e a conta a receber dela fica no histórico como “Estornada”. Se a venda foi precificada por fixações de um contrato, a quantidade volta a ficar livre nas fixações, e só a parte desta venda é estornada na conta a receber de cada uma. Se a conta já tem baixa, o estorno é recusado: estorne antes as baixas da conta."
  - **Purchase of supplies:** "Todas as entradas desta compra de insumos são estornadas juntas. O financeiro cancela a compra e estorna a conta a pagar dela. Se a conta já tem baixa, o estorno é recusado: estorne antes as baixas da conta." and then "A nota ligada a esta compra, se houver, continua nela. Para usar a nota em outra compra, a ligação é trocada na própria nota, em “Editar”."
- **The warning about a baixa** (an `Alert`, `warning`, inside the dialog): when the dialog can find the operation (the member has its read permission) and its conta has a baixa, it says "A conta a pagar (a receber) desta compra (venda) tem baixa. Estorne a baixa antes, para a conta sair junto." (a sale: "…para a conta ser estornada junto.") With `title:read` the sentence also gives the amount ("tem baixa de {valor}.") and the link "Ver a conta a pagar" ("Ver a conta a receber" for a sale) is drawn; without it the sentence has no amount and there is no link (the rule is in the paragraph under the table). A sale priced by fixations has no conta of its own, so its warning has no amount and no link either. The API refuses the estorno while there is a baixa. The page that opens the dialog passes the operation through the dialog's optional `notice` slot, where the warning is drawn. The finance pages fill it from the operation they already hold. **The movement's own page now finds the conta itself,** with the finance reads that exist (the member needs the operation's read permission; without it the warning is simply absent and the dialog works, because the API itself refuses it when there is a baixa):

| The movement | How the page finds the conta | Needs |
|---|---|---|
| origin `purchase` | `GET /purchases/{origin_id}` (`finance_purchase_get`): `title_id`, `title_amount`, `title_has_settlements` | `purchase:read` |
| origin `input_purchase` | `GET /input-purchases/{origin_id}` (`finance_input_purchase_get`): the same `title_*` fields | `input_purchase:read` |
| a `sale` transfer | `GET /sales?movement_id={id}` (`finance_sale_list`; one sale): the same `title_*` fields (a sale priced by fixations has no `title_id` of its own: the warning then comes from its items' `fixation_receivable_*`, and is shown when any of them is `partial` or `settled`) | `sale:read` |

When `title_has_settlements` is true the warning shows. Its amount ("tem baixa de R$ 10.980,00") comes from `GET /titles/{title_id}` (`settled_amount`) and needs `title:read`; without it the sentence reads "A conta a pagar (a receber) desta compra (venda) tem baixa." with no amount, and the link "Ver a conta a pagar" ("Ver a conta a receber" for a sale) is drawn only with `title:read` and a `title_id`: a sale priced by fixations shows the warning with no amount and no link. The reads start when the dialog opens, never before, so a page nobody estorna makes no finance call.
- **Field, only for a purchase of grain:** "Motivo do estorno", a required `Textarea` under the warning, sent as `reason` in one line (line breaks become spaces). The dialog still opens on "Cancelar". Empty or only spaces: "Informe o motivo do estorno." on the field, which gets the focus, and nothing is sent. 422 `invalid` with `field: reason` shows the API's message on the field and keeps the text. The text stays while the dialog asks about the negative balance and is forgotten when it closes. A sale and a purchase of supplies have nothing to type.
- **A purchase of supplies with a reason (#107, off until `INPUT_PURCHASE_UNDO_ASKS_REASON`):** the same field, kept with its line breaks. An entry with `input_receipt_id` undoes only its receipt: title "Estornar o recebimento de {data}?" (the entry's date), text "Só o que chegou neste recebimento sai do estoque. A compra e a conta a pagar continuam, e a quantidade volta para “Falta receber”.", no warning about a baixa, `scope: "receipt"`, toast "Recebimento estornado."; `insufficient_stock` adds "O estoque já não tem tudo o que chegou neste recebimento. Se parte já foi aplicada, cancele a aplicação em Lavoura antes." An entry without it undoes the whole purchase, with `scope: "purchase"` (`screens/finance/input-purchase.md`).
- **Buttons:** "Cancelar" and "Estornar" (`destructive`). Pending: "Estornando…", both disabled. The dialog does not close until the answer comes.
- **Success:** the dialog closes; toast "{Registro} estornado." ("Compra estornada.", "Venda estornada.", "Compra de insumos estornada."); the page uses the answer, the reversed movement with its `reversed_by_id` set, and shows the badge "Estornado" and the link to the reversal; the "Estornar" button and the "Como corrigir" block are gone.
- **Errors, inside the dialog as an `Alert` (destructive) with the API's message (the dialog stays open):** 422 `insufficient_stock` ("Saldo insuficiente."), with the extra line "O estoque já não tem a quantidade. Por exemplo, o grão comprado já foi vendido."; 422 `negative_balance_unconfirmed` (a purchase of grain whose grain already left the company's stock, from the release that allows it), with the line "Estornar assim? Depois, registre a entrada ou a transferência que falta."; the button becomes "Estornar assim" and sends `confirm_negative_balance`, and closing the dialog forgets it; 422 `movement_not_reversible` ("Este movimento não pode ser estornado."; the API also gives it for a movement that was already reversed, so the page reads the movement again and shows it as "Estornado"). 422 `harvest_closing_in_force` (a purchase of a harvest with a closing in force: "A safra {safra} está fechada. Reabra o fechamento da safra antes de estornar esta compra."), with the link "Ver a safra" from `error.harvest_id` and, for who is not the owner, the line "Só o dono da companhia pode reabrir o fechamento.", as in the manual estorno below. The pages of finance that open this dialog show the same. 422 `title_has_settlements` (the conta still has a baixa), with the link "Ver a conta a pagar" or "Ver a conta a receber" from `title_id` and `title_kind` in `error.details`, which come only with `title:read`. 422 `sale_invoiced` (FIS-P6: the sale has an NF-e authorized or waiting for SEFAZ), with the link "Ver a nota {número}" from `invoice_id` and `invoice_number` in `error.details`, which come only with `invoice:read`. Any other error as in section 9: 403 `forbidden` without `movement:create` and 404 `not_found` are toasts; 409 `conflict` ("reversed at the same time") is a toast and the page reads the movement again.

### Estorno of a manual movement

Shown for a movement with origin `manual`, kind `exit`, `loss`, or `adjustment` (increase or decrease), `reversed_by_id` `null`, to the owner or a member with `movement:create` (Q-1). Never for a manual entry, a `Correção` transfer, a reversal, or the origins Ticket, Aplicação no talhão, and Fechamento de safra (unchanged). **Detail page only:** the movements list keeps no actions column (`movements.md`, user decision Q-FE-1). The predicate `reversibleRecord()` gains the manual case; the finance-only maps (the baixa warning) never receive it.

It is a **`Dialog`**, not an `AlertDialog`, because it has a field (6.5; like "Reabrir a safra", `screens/finance/harvest-closing.md`). It shares the pending, error, and focus behaviour of the other variant.

```
+--------------------------------------------------------------+
| Estornar a saída de Score Flexi?                        [x]  |
| O estoque volta ao que era antes. O movimento original       |
| continua no histórico e um movimento de estorno é criado.    |
| O custo sai da safra Soja 2026/27.                           |
|                                                              |
| O que é desfeito                                             |
|   Produto         Score Flexi                                |
|   Dono            Estoque da companhia                       |
|   Quantidade      10 L voltam ao estoque                     |
|   Custo           R$ 2.615,43                                |
|   Usado na safra  Soja 2026/27                               |
|                                                              |
| Motivo do estorno (opcional)                                 |
| [__________________________________________________]        |
|                                                      0/200   |
| Fica registrado no estorno e no histórico do movimento.      |
|                                                              |
|                          [ Cancelar ] [ Estornar ]           |
+--------------------------------------------------------------+
```

`sm:max-w-lg`; below 640 px full width at the bottom, with rounded top corners, the pairs stacked (label over value), the footer stacked with the confirm on top (6.4). The body scrolls inside the dialog, with the title and the footer fixed, so it works at 360 px with the phone's keyboard open.

- **Title:** "Estornar {registro}?": "a saída de {produto}", "a perda de {produto}", "o ajuste de {produto}" (the product as in the page title).
- **Body, by case:**
  - Always: "O estoque volta ao que era antes. O movimento original continua no histórico e um movimento de estorno é criado."
  - An exit or loss with `used_in_harvest_name`: "O custo sai da safra {safra}." (the harvest costs net the reversal through its link to the original; the reversal itself carries no "Usado na safra", Q-7).
  - An **increase** adjustment (its line's quantity is positive): the first sentence becomes "O ajuste tinha aumentado o saldo: ao estornar, essa quantidade sai do estoque. O movimento original continua no histórico e um movimento de estorno é criado."
  - A manual exit from a **producer's** balance (a withdrawal in finance, Q-4; the web knows it as a manual `exit` whose line has an `owner_id`, ADR 0032 C-6; a loss or an adjustment with an owner gets no finance sentence): "O financeiro cancela a retirada e a conta a receber da taxa dela. Se a conta já tem baixa, o estorno é recusado: estorne antes as baixas da conta." (`crates/finance/docs/stock-and-pricing.md`, step 5). On a farm, which charges no fee: "O financeiro cancela a retirada."
  - No baixa warning (`notice`) for manual movements.
- **"O que é desfeito"** (AC-17): a `dl` under a visible label, one group per line of the active company (a manual movement has one), from the movement the page already holds (the dialog reads nothing):

| Label | Content | API field |
|---|---|---|
| Produto | `product_name` | the line's `product_name` |
| Dono | `owner_name`; "Estoque da companhia" when `owner_id` is `null`; "Parceiro removido" when the name is `null` | `owner_id`, `owner_name` |
| Quantidade | the absolute `Quantity` and words: "{q} voltam ao estoque" (exit, loss, decrease adjustment) or "{q} saem do estoque" (increase adjustment); grain in kg with the sacas under it | `quantity`, `unit` |
| Custo | `Money`, no sign; not shown for grain | `cost` |
| Usado na safra | the harvest's name, plain text (no link inside the dialog) | `used_in_harvest_name` (only when set) |
| Safra | grain only: `harvest_name` or "Sem safra" | `harvest_name` |

- **Field:**

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Motivo do estorno (opcional) | `Input`, one line, counter "0/200" | no | empty; initial focus | "Use no máximo 200 caracteres." (counted after trimming the ends, in characters); the API's `invalid` on `reason` ("O motivo tem caracteres inválidos.") under the field | `reason`; trimmed; omitted when empty |

  The limit is the movement reason's (`backend/crates/inventory/docs/products-and-harvests.md`, Routes: trimmed, no control characters, at most 200), which the reversal body uses (ADR 0032 D2, C-1). **Line breaks are refused by the API**, so the field is a single-line `Input`: a pasted line break or tab becomes a space. **Enter in the field does not submit** (the estorno is destructive; only the button sends it). Hint under the counter: "Fica registrado no estorno e no histórico do movimento." The counter turns `text-destructive` over the limit. The reason is shown only on the reversal's page ("Motivo"), never in a toast or a live message.
- **Buttons:** "Cancelar" (`outline`) and "Estornar" (`destructive`). Cancel, Esc, [x], and a click outside write nothing. Pending: "Estornando…"; both buttons, the field, and [x] disabled; Esc and outside clicks ignored; the dialog stays until the answer. One click sends one request.
- **Request:** `POST /movements/{id}/reverse` with `{ "reason": "…" }` when typed, else no body (`{}`-equivalent).

**A partner's balance would go below zero (Q-2, #82 S1 rule).** The reversal of an increase adjustment takes stock. When the owner is a **partner** and the balance no longer has the quantity, the API answers 422 `negative_balance_unconfirmed` with `error.balance` (`current`, `resulting`, `unit`, `harvest_id`; quantities only for the owner or `stock_balance:read`). The estorno dialog then shows the #82 confirmation (`negative-balance.md`, section 4; `components/shared/negative-balance-confirm.tsx`) **in place of its body**, keeping the typed reason:

```
+--------------------------------------------------------------+
| O saldo do produtor vai ficar negativo                       |
| O saldo de Magno Filho em Soja na safra Soja 2025/26 vai     |
| ficar em −440,21 sc (−26.412,66 kg). Estornar assim?         |
| Depois, transfira grão para ele.                             |
|                                                              |
|                         [ Voltar ] [ Estornar assim ]        |
+--------------------------------------------------------------+
```

- Text with the numbers (`error.balance.resulting` is set): grain "O saldo de {produtor} em {produto} na safra {safra} vai ficar em −{x} sc (−{kg} kg). Estornar assim? Depois, transfira grão para ele."; not grain "O saldo de {produtor} em {produto} vai ficar em −{x} {unidade}. Estornar assim? Depois, transfira o produto para ele." Without the numbers (`null`, no `stock_balance:read`): the API's message, then the same question.
- "Estornar assim" (`default`, not destructive, as in #82) sends the same request with `confirm_negative_balance: true` and the same reason; "Estornando…", both buttons disabled. "Voltar" and Esc return to the first step with the reason kept, focus on "Estornar". Initial focus on "Voltar".
- **Company stock:** its grain asks the same confirmation (EST-10; user, 2026-12-30). Another product never goes below zero: there the answer is 422 `insufficient_stock` ("Saldo insuficiente no estoque da companhia."), shown as an error (below), with no confirmation.
- After success, the toast carries the balance: "Ajuste estornado. O saldo de {produtor} ficou em −{x} sc." (from the 200's `negative_balances`; "O saldo de {produtor} ficou negativo." when its quantity is `null`).

**Success:** the dialog closes; toast "Saída estornada.", "Perda estornada.", or "Ajuste estornado." (with the balance sentence above when a partner went below zero); the page uses the answer as in the other variant (badge "Estornado", "Estornado por · Ver o estorno"; the button and "Como corrigir" are gone). The web also invalidates the harvest costs, the planting costs, and the harvest closing preview, so those pages show the new figures on the next load (AC-18).

**Errors, inside the dialog as an `Alert` (destructive, `role="alert"`) unless said; nothing on the page changes (AC-19):**

| Case | Code | What the dialog shows | Then |
|---|---|---|---|
| Already reversed | 422 `movement_not_reversible`, `reason` `already_reversed` | "Este movimento já foi estornado." | the page reads the movement again; the footer becomes one button "Fechar"; the page then shows "Estornado" |
| It is a reversal (stale page only) | 422 `movement_not_reversible`, `is_reversal` | "Um estorno não pode ser estornado." | as above |
| Not reversible (stale page only) | 422 `movement_not_reversible`, `not_reversible` | "Este movimento não pode ser estornado." | as above |
| The withdrawal or the sale of the exit has a conta with a baixa | 422 `title_has_settlements` | the API's message, with the conta's name and the link "Ver a conta a receber" for who has `title:read` | the footer becomes one button "Fechar" |
| The sale of the exit has an NF-e authorized or waiting for SEFAZ (FIS-P6) | 422 `sale_invoiced` | the API's message and the link "Ver a nota {número}" for who has `invoice:read`; when the sale also has a baixa, "Ver a conta a receber" below it, for who has `title:read` | the footer becomes one button "Fechar" |
| A harvest of the movement has a closing in force (partial included) | 422 `harvest_closing_in_force`, `error.harvest_id` (the closed harvest; the message names it) | the API's message: "A safra {safra} está fechada. Reabra o fechamento da safra antes de estornar este movimento." With `harvest:read` and `finance_report:read`, the link "Ver a safra" to `/estoque/safras/{id}`, where the page shows the closing with "Ver o fechamento"; `{id}` is `error.harvest_id`; if it is missing, the movement's `used_in_harvest_id`, else its line's `harvest_id`; with none, no link. For a member who is not the owner, the extra line "Só o dono da companhia pode reabrir o fechamento." | the dialog stays open; "Estornar" stays enabled (the closing can be reopened in another tab) |
| Company stock of a product that isn't grain lacks the quantity (increase adjustment) | 422 `insufficient_stock` with `error.balance` | "Saldo insuficiente no estoque da companhia." and "O estoque já não tem a quantidade que este ajuste adicionou." With the numbers (`current`, `resulting` set): "Hoje: {current}. Depois do estorno ficaria em −{x}." (the product's unit; sacas and kg for grain). No confirm option: only the company's grain goes below zero | stays open |
| Reason invalid | 422 `invalid`, `field` `reason` | the message under the field; focus to the field | stays open |
| No connection | — | "Sem conexão com o servidor. Confira a internet e tente de novo." | the reason is kept; buttons enabled again |
| 409 `conflict`, 403, 404 | | as in the other variant (toasts; 409 re-reads the movement) | the dialog closes |

Codes and fields follow ADR 0032 (`docs/arch-manual-reversal`); if it lands with other names, the codes change here and the texts stay.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the movement with its lines | `GET /movements/{id}` (`inventory_movement_get`); 404 `not_found` when no line of the movement belongs to the active company |
| Estornar | as above | `POST /movements/{id}/reverse` (`inventory_movement_reverse`) → 200 with the reversed movement and `negative_balances`. A `purchase` or `sale` transfer, or an entry of an input purchase (every entry of the purchase is reversed together): **no body**. A manual exit, loss, or adjustment (#83): optional body `{ reason?, confirm_negative_balance? }` (ADR 0032). Needs `movement:create` |
| Ver o histórico deste movimento (owner or `change_record:read`) | goes to `/auditoria/alteracoes?entidade=movement&registro={id}` | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area, then skeleton pairs and 1–2 line blocks |
| Loaded | as in the layout |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para movimentos" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Reversing | the dialog's button "Estornando…" |
| A partner would go below zero (manual) | the #82 confirmation step inside the estorno dialog |
| Success | the toast above and the new state of the page |

## Responsive

360 px as above. The estorno confirmation stays in the center, 16 px from the edges, with its buttons stacked (the confirm on top). The manual variant is a `Dialog`: full width at the bottom, with rounded top corners. Its summary pairs stack, and its body scrolls between the fixed title and footer.

## Accessibility

- `h1` is the title ("Saída de Diesel S10"); the sections are `h2`; the pairs are `dl`; the lines are a real table with a hidden `caption` "Linhas do movimento".
- The signs of the quantities are written ("−1.200 L"); the badges carry words and icons.
- The dialog is an `alertdialog` with title and description; focus starts on "Cancelar" (Radix's default for an `AlertDialog`), so "Estornar" is not the initial focus; focus returns to the "Estornar" button, or to the page heading when the button is gone.
- The links to the reversal and to the original have text that says where they go ("Ver o estorno", "Ver o movimento original").
- **The manual variant** is a `dialog` with `aria-labelledby` (title) and `aria-describedby` (the body sentences, not the summary or the field). Focus starts in "Motivo do estorno" (Enter there does not submit, so nothing is sent by accident, and the destructive button is never the first focus); tab order: field, "Cancelar", "Estornar", [x]. The field has a visible `Label`; the hint and the counter are tied by `aria-describedby`; the counter speaks only on reaching the limit ("Limite de 200 caracteres atingido.", polite), not on each key; a field error sets `aria-invalid`. The error `Alert` is `role="alert"` and does not move focus, except the reason error, which moves it to the field. The quantity says its direction in words ("voltam ao estoque", "saem do estoque"), and a negative balance carries the minus sign (U+2212), never colour alone. In the #82 step, focus starts on "Voltar" and returns to "Estornar" when going back. Focus after success: the page heading.

## Acceptance criteria covered

#83 S2 (`docs/product/features/manual-movement-reversal.md`): AC-16 (who sees "Estornar", detail only by Q-FE-1), AC-17 (the summary and "Motivo do estorno"; cancel writes nothing), AC-18 (the links and the reason after the reversal; the cost pages invalidated), AC-19 (each refusal in the dialog), and the Q-2 change (a partner below zero on confirmation; company stock never).

Otherwise none (no feature spec). Derived from the inventory rules: a movement is never edited or deleted; only a transfer with purpose Purchase or Sale, or an entry of an input purchase, that was not reversed yet can be reversed (`movement_not_reversible` otherwise); the reversal flips the lines' signs and costs; a balance without the quantity gives `insufficient_stock` and nothing is written; a Correction is undone with another Correction; a ticket's movement is undone through `weighing`; the movement is visible in both companies of a transfer between companies.

## Open points

- The reason (Q20: none, except for a purchase of grain, item 161) and the reversed mark (Q21: `reversed_by_id`) were answered by the API (`design-system.md`, 14.1). The finance pages (`purchase.md`, `sale.md`, `input-purchase.md`) reuse this component and describe no reason field, so their specs needed no change. **#83 reopened Q20 for manual movements only** (user, 2026-11-19, Q-FE-2): the manual variant has the optional "Motivo do estorno"; purchase, sale, and purchase of supplies keep no field.
- #83 contract (ADR 0032, `docs/arch-manual-reversal`): the code `harvest_closing_in_force` (with `error.harvest_id`, ADR 0032 @ 33324b04), the `reason` sub-codes of `movement_not_reversible`, and the reverse body `{ reason?, confirm_negative_balance? }` with `negative_balance_unconfirmed` and `error.balance` as in #82 S1. Rechecked against ADR 0032 @ 6698959e (D9, C-1..C-6): single-line `Input` (no line breaks), the link uses `error.harvest_id` (33324b04), with the movement's own harvest as fallback, `insufficient_stock` with `error.balance`, withdrawal = manual exit with an owner. The ADR's example button "Estornar mesmo assim" is written here "Estornar assim", matching #82's "Lançar assim".
- The sentences about what `finance` does on an estorno are settled with the finance screens (#9): the purchase, the sale, and the purchase of supplies are canceled and their conta is removed, and the estorno is refused while the conta has a baixa (user, 2026-12-29; “Desfeita” is left for the operations undone before that and for a baixa saved between the estorno and the answer of the financeiro); the finance pages say the same in their "Como corrigir" blocks. What a person does with a conta kept that way is Q38 in `design-system.md`. The warning about a baixa on this page is now specified (above); the sentences about what `finance` does were checked against the built module (`crates/finance/docs/input-purchases.md`, Input purchases, and `crates/finance/docs/purchases-sales-withdrawals.md`, The stock and the money) and hold.
- A movement of a ticket links to the ticket page (`screens/weighing/ticket.md`), where "Desfazer lançamento" reverses it through `weighing`.
- The exit of an application and the adjustment of a harvest closing answer 422 `movement_not_reversible` to `POST /movements/{id}/reverse`, so the page draws no "Estornar" for them (the application's exit is undone by canceling the application, `screens/farming/application.md`; the closing's adjustment by a new adjustment, `screens/finance/harvest-closing.md`).
