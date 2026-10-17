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

`PageHeader` with `Breadcrumb`, `LabeledValue` (`dl`), `Table`, `Badge`, `Quantity`, `Money`, `DateTime`, `Button` (`outline`), `ReverseMovementDialog` (a `simple` `ConfirmDialog`, 6.5), `Alert`, `Skeleton`, `RequirePermission`.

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
| Motivo | the text | when there is one (adjustments and losses always have one) | `reason` |
| Estorno do movimento | link to the original | origin Estorno | `origin_id` (a reversal's `origin_id` is the movement it undid) |
| Estornado por | link to the reversal | the movement was reversed | `reversed_by_id` (Q21, decided) |

**Linhas do movimento:** one row per balance it changed.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Companhia | the company's name; only when the movement is a transfer between companies. The active company's name comes from `GET /company`; the other one's from `GET /companies` when the person is a member of it, else "Outra companhia" (a line carries `company_id`, never the company's name) | left | the line's `company_id` |
| Produto | `product_name`; "Produto de outra companhia" in `text-muted-foreground` for a line of another company (it carries ids only) | left | `product_id`, `product_name` |
| Dono | `owner_name`; "Estoque da companhia" when `owner_id` is `null`; "Parceiro removido" when `owner_id` is set and `owner_name` is `null`; "—" for a line of another company | left | `owner_id`, `owner_name` |
| Safra | for grain, `harvest_name` or "Sem safra" (`harvest_id` `null`); otherwise "—" | left | `harvest_id`, `harvest_name` |
| Quantidade | signed `Quantity`; for grain, the sacas under the kilos. For a line of another company, the quantity is shown in the unit of the active company's line, because a transfer between companies keeps category, sub-item, and unit | right | `quantity`, `unit` |
| Custo | `Money`, **without sign** (the sign of the quantity already says if it entered or left); "—" for grain | right | `cost` (the API sends it signed, like the quantity: the screen shows its absolute value) |

## Como corrigir (what the page says in each case)

The block appears when the movement is not already reversed. It is plain text, with the action when there is one.

| The movement | Text | Action |
|---|---|---|
| A transfer with purpose Compra or Venda, or an entry of a purchase of supplies | With `movement:create` (or owner): "Se este movimento foi registrado por engano, você pode estornar. O estoque volta ao que era e o movimento original continua no histórico." Without it: "Quem pode registrar movimentos pode estornar este movimento. O estoque volta ao que era e o movimento original continua no histórico." | the button "Estornar" (owner or `movement:create`); without the permission there is no button, only the second text, which says who can |
| A transfer with purpose Correção | "Uma correção se desfaz com outra correção." | the link "Registrar outra correção" to `/estoque/movimentos/novo?tipo=transfer` |
| A movement of a ticket (origin Ticket) | "Este movimento veio de um ticket da balança. Para desfazer, desfaça o lançamento no ticket." | the link "Ver o ticket" to `/balanca/tickets/{origin_id}` (with `ticket:read`; without it the text stays and there is no link) |
| An exit of an application (origin Aplicação no talhão) | "Esta saída é desfeita cancelando a aplicação." | the link "Ver a aplicação" to `/lavoura/aplicacoes/{origin_id}` (with `field_application:read`; without it the text stays and there is no link); no "Estornar" button. Its "Usado na safra" row shows the plantio's safra as for any exit |
| The adjustment of a harvest closing (origin Fechamento de safra) | "Este ajuste vem do fechamento da safra e não pode ser estornado. Se estiver errado, registre outro ajuste." The movement is an **Ajuste** that increases the company's own stock of the harvest, with the reason "Sobra técnica do fechamento da safra {Soja 2025/26}" | the link "Ver o fechamento" to `/comercial/fechamentos-de-safra/{origin_id}` (with `finance_report:read`) and no "Estornar" button; "Registrar ajuste" (with `movement:create`) |
| Any other (a manual entry, exit, adjustment, or loss; a reversal) | "Este movimento não pode ser estornado. Para corrigir um erro, registre um ajuste ou uma transferência de correção." | the links "Registrar ajuste" and "Registrar transferência" (with `movement:create`) |

## Estorno

The button "Estornar" opens a `simple` `ConfirmDialog` (6.5). It has no field: `POST /movements/{id}/reverse` takes no body, so there is no reason to ask for (Q20, decided); the audit record holds who did it and when. The dialog is the shared component `ReverseMovementDialog` (`components/shared`): the pages of a purchase, a sale, and a purchase of supplies in finance (`screens/finance/purchase.md`, `sale.md`, `input-purchase.md`) open the same dialog on their movement, so the words are written once, here.
```
+------------------------------------------------------------+
| Estornar a compra de Soja?                                 |
| O estoque volta ao que era antes. O movimento original     |
| continua no histórico e um movimento de estorno é criado.  |
| O financeiro cancela a compra e remove a conta a pagar     |
| dela. Se a conta já tem baixa, ela é mantida e a compra    |
| fica como «Desfeita»: estorne antes as baixas da conta,    |
| para ela sair junto.                                       |
|                                                            |
| (!) A conta a pagar desta compra tem baixa de R$ 10.980,00.|
|     Ver a conta a pagar                                    |
|                                                            |
|                          [ Cancelar ] [ Estornar ]         |
+------------------------------------------------------------+
```

- **Title:** "Estornar {registro}?", where the registro is "a compra de {produto}", "a venda de {produto}", or "a compra de insumos" (the entries of a purchase of supplies).
- **Body:** the first two sentences always; the financial sentences by case (the finance rules are settled, `crates/finance/docs/stock-and-pricing.md`, step 5):
  - **Purchase:** "O financeiro cancela a compra e remove a conta a pagar dela. Se a conta já tem baixa, ela é mantida e a compra fica como «Desfeita»: estorne antes as baixas da conta, para ela sair junto."
  - **Sale:** "O financeiro cancela a venda e remove a conta a receber dela. Se a venda foi precificada por fixações de um contrato, a quantidade volta a ficar livre nas fixações e o valor sai da conta a receber de cada uma. Se a conta já tem baixa, ela é mantida e a venda fica como «Desfeita»: estorne antes as baixas da conta, para ela sair junto."
  - **Purchase of supplies:** "Todas as entradas desta compra de insumos são estornadas juntas. O financeiro cancela a compra e remove a conta a pagar dela. Se a conta já tem baixa, ela é mantida e a compra fica como «Desfeita»: estorne antes as baixas da conta, para ela sair junto."
- **The warning about a baixa** (an `Alert`, `warning`, inside the dialog): when the dialog can find the operation (the member has its read permission) and its conta has a baixa, it says "A conta a pagar (a receber) desta compra (venda) tem baixa. Estorne a baixa antes, para a conta sair junto." With `title:read` the sentence also gives the amount ("tem baixa de {valor}.") and the link "Ver a conta a pagar" ("Ver a conta a receber" for a sale) is drawn; without it the sentence has no amount and there is no link (the rule is in the paragraph under the table). A sale priced by fixations has no conta of its own, so its warning has no amount and no link either. It does not block the estorno: the API allows it and keeps both marked Desfeita. The page that opens the dialog passes the operation through the dialog's optional `notice` slot, where the warning is drawn. The finance pages fill it from the operation they already hold. **The movement's own page now finds the conta itself,** with the finance reads that exist (the member needs the operation's read permission; without it the warning is simply absent and the dialog works, because the API allows the estorno either way):

| The movement | How the page finds the conta | Needs |
|---|---|---|
| origin `purchase` | `GET /purchases/{origin_id}` (`finance_purchase_get`): `title_id`, `title_amount`, `title_has_settlements` | `purchase:read` |
| origin `input_purchase` | `GET /input-purchases/{origin_id}` (`finance_input_purchase_get`): the same `title_*` fields | `input_purchase:read` |
| a `sale` transfer | `GET /sales?movement_id={id}` (`finance_sale_list`; one sale): the same `title_*` fields (a sale priced by fixations has no `title_id` of its own: the warning then comes from its items' `fixation_receivable_*`, and is shown when any of them is `partial` or `settled`) | `sale:read` |

When `title_has_settlements` is true the warning shows. Its amount ("tem baixa de R$ 10.980,00") comes from `GET /titles/{title_id}` (`settled_amount`) and needs `title:read`; without it the sentence reads "A conta a pagar (a receber) desta compra (venda) tem baixa." with no amount, and the link "Ver a conta a pagar" ("Ver a conta a receber" for a sale) is drawn only with `title:read` and a `title_id`: a sale priced by fixations shows the warning with no amount and no link. The reads start when the dialog opens, never before, so a page nobody estorna makes no finance call.
- **No field.** The dialog is a question and its consequences, nothing to type.
- **Buttons:** "Cancelar" and "Estornar" (`destructive`). Pending: "Estornando…", both disabled. The dialog does not close until the answer comes.
- **Success:** the dialog closes; toast "{Registro} estornado." ("Compra estornada.", "Venda estornada.", "Compra de insumos estornada."); the page uses the answer, the reversed movement with its `reversed_by_id` set, and shows the badge "Estornado" and the link to the reversal; the "Estornar" button and the "Como corrigir" block are gone.
- **Errors, inside the dialog as an `Alert` (destructive) with the API's message (the dialog stays open):** 422 `insufficient_stock` ("Saldo insuficiente."), with the extra line "O estoque já não tem a quantidade. Por exemplo, o grão comprado já foi vendido."; 422 `movement_not_reversible` ("Este movimento não pode ser estornado."; the API also gives it for a movement that was already reversed, so the page reads the movement again and shows it as "Estornado"). Any other error as in section 9: 403 `forbidden` without `movement:create` and 404 `not_found` are toasts; 409 `conflict` ("reversed at the same time") is a toast and the page reads the movement again.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the movement with its lines | `GET /movements/{id}` (`inventory_movement_get`); 404 `not_found` when no line of the movement belongs to the active company |
| Estornar | as above | `POST /movements/{id}/reverse` (`inventory_movement_reverse`), **no body** → 200 with the reversed movement. Only a `purchase` or `sale` transfer, or an entry of an input purchase, can be reversed (for an input purchase, every entry of the purchase is reversed together); needs `movement:create` |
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
| Success | the toast above and the new state of the page |

## Responsive

360 px as above. The estorno dialog is full width with 16 px margins, and its buttons stacked (the confirm on top).

## Accessibility

- `h1` is the title ("Saída de Diesel S10"); the sections are `h2`; the pairs are `dl`; the lines are a real table with a hidden `caption` "Linhas do movimento".
- The signs of the quantities are written ("−1.200 L"); the badges carry words and icons.
- The dialog is an `alertdialog` with title and description; focus starts on "Cancelar" (Radix's default for an `AlertDialog`), so "Estornar" is not the initial focus; focus returns to the "Estornar" button, or to the page heading when the button is gone.
- The links to the reversal and to the original have text that says where they go ("Ver o estorno", "Ver o movimento original").

## Acceptance criteria covered

None (no feature spec). Derived from the inventory rules: a movement is never edited or deleted; only a transfer with purpose Purchase or Sale, or an entry of an input purchase, that was not reversed yet can be reversed (`movement_not_reversible` otherwise); the reversal flips the lines' signs and costs; a balance without the quantity gives `insufficient_stock` and nothing is written; a Correction is undone with another Correction; a ticket's movement is undone through `weighing`; the movement is visible in both companies of a transfer between companies.

## Open points

- The reason (Q20: none) and the reversed mark (Q21: `reversed_by_id`) were answered by the API (`design-system.md`, 14.1). The finance pages (`purchase.md`, `sale.md`, `input-purchase.md`) reuse this component and describe no reason field, so their specs needed no change.
- The sentences about what `finance` does on an estorno are settled with the finance screens (#9): the purchase, the sale, and the purchase of supplies are canceled and their conta is removed, or both are kept as «Desfeita» when the conta has a baixa; the finance pages say the same in their "Como corrigir" blocks. What a person does with a conta kept that way is Q38 in `design-system.md`. The warning about a baixa on this page is now specified (above); the sentences about what `finance` does were checked against the built module (`crates/finance/docs/input-purchases.md`, Input purchases, and `crates/finance/docs/purchases-sales-withdrawals.md`, The stock and the money) and hold.
- A movement of a ticket links to the ticket page (`screens/weighing/ticket.md`), where "Desfazer lançamento" reverses it through `weighing`.
- The exit of an application and the adjustment of a harvest closing answer 422 `movement_not_reversible` to `POST /movements/{id}/reverse`, so the page draws no "Estornar" for them (the application's exit is undone by canceling the application, `screens/farming/application.md`; the closing's adjustment by a new adjustment, `screens/finance/harvest-closing.md`).
