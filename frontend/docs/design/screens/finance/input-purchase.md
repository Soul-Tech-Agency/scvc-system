# Uma compra de insumos

**Route:** `/financeiro/compras-de-insumos/{id}` · **Layout:** App · **Users:** the office clerk (checks what was typed, undoes a mistake), the owner or manager · **Permission to open:** owner or `input_purchase:read`; the estorno needs `movement:create` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/input-purchases.md` (Input purchases, InputPurchase, InputPurchase usecases), `backend/crates/finance/docs/integration.md` (Events), `backend/crates/inventory/docs/tickets-and-purchases.md` (Input purchases), `backend/crates/inventory/docs/stock-balances.md` (Average cost), `backend/crates/inventory/docs/transfers-and-reversals.md` (Reversing a movement). Contract: `src/infra/http/input_purchase.rs` (`finance_input_purchase_get`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (finance), 6.13, 6.15 (operations that follow the stock), 7.1, 7.2, 8, 9.

## Purpose

Show one purchase of supplies as it was typed and say where it stands: whether the stock already has its entries, and what conta it made. It is never edited or removed. What the page offers is the way to undo a mistake: reverse the entries in the stock, which cancels the purchase and leaves its conta “Estornada”.

It follows the anatomy of 6.15.

A purchase that waited for its goods also shows "Entrega", and who only receives sees the page without values: [input-purchase-receive.md](input-purchase-receive.md).

## Layout

Desktop:

```
+------------------------------------------------------------------------------+
| Compras de insumos / Compra de Posto Boa Estrada                             |
|                                                                              |
| Compra de insumos  [Registrada]                          [Mais ações v]      |
| Posto Boa Estrada · 14/10/2026 · NF 123456                                   |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (v) Registrada                                                           | |
| |     A compra está registrada: R$ 12.000,00 a pagar a Posto Boa Estrada.  | |
| |     O estoque registrou as entradas.                                     | |
| |     Ver a conta a pagar · Ver os movimentos                              | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| A compra                                                                     |
|   Fornecedor   Posto Boa Estrada                                             |
|   Data         14/10/2026                                                    |
|   Nota         123456                                                        |
|   Categoria    Combustível                                                   |
|                                                                              |
| Itens                                                                        |
| +--------------------------------------------------------------------------+ |
| | Produto        Quantidade      Custo total        Custo por unidade      | |
| | Diesel S10     2.000 L         R$ 12.000,00       R$ 6,00 / L            | |
| |--------------------------------------------------------------------------| |
| | Total                          R$ 12.000,00                              | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Como corrigir                                                                |
|   Se digitou errado, estorne a compra: as entradas dela saem do estoque      |
|   juntas, o financeiro cancela a compra e a conta a pagar fica como          |
|   Estornada. O estoque só estorna se ainda tiver tudo o que entrou.          |
|                                                        [ Estornar compra ]   |
|                                                                              |
| Ver o histórico desta compra                                                 |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the table may use the full width. Phone (360 px): the status block first; the pairs stack; each item is a block (product as the heading, then quantity, total cost, and cost per unit).

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the status block, with `AlertTitle` as an `h2`), `Badge` (6.9), `LabeledValue` (`dl`), `Table`, `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `ReverseMovementDialog` (`components/shared`), `OperationInvoices` (`components/shared`, the block "Notas fiscais"), `Skeleton`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Compras de insumos / Compra de {fornecedor}"; below 640 px a single link "Compras de insumos" |
| Title | "Compra de insumos" |
| Badge | the situation (6.9: Registrada, Cancelada, Desfeita) |
| Description | "{fornecedor} · {data}" and, with a nota, " · NF {número}" |
| Menu "Mais ações" | "Ver conta a pagar" (owner or `title:read`); "Ver os movimentos" (owner or `movement:read`); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Estornar compra" (owner or `movement:create`, `text-destructive`; only while Registrada and the entries exist) |

## The status block

One block, always first; its title is the situation's word with the hidden prefix "Situação: ". The variant follows 6.15.

| Situation | Sentence | Buttons |
|---|---|---|
| Registrada, the entries exist | "A compra está registrada: {total} a pagar a {fornecedor}. O estoque registrou as entradas." and the links "Ver a conta a pagar" and "Ver os movimentos" | none |
| Registrada, the entries do not exist yet | "A compra está registrada: {total} a pagar a {fornecedor}." and the line "Aguardando o estoque: as entradas ainda não foram registradas. Costuma levar poucos segundos." | none |
| Registrada, and nothing came yet (`delivery` `awaiting`, #107) | "A compra está registrada: {total} a pagar a {fornecedor}.", one "Falta receber: {quantidade}" for each item with something missing ("Falta receber: 3.000 kg de {produto}" in a purchase with two or more items), and the link "Ver a conta a pagar". No waiting line and no live refetch: the goods may take months | none |
| Cancelada | "Esta compra foi cancelada e não gera conta a pagar. As entradas dela foram estornadas no estoque." When nothing had come (`awaits_delivery` with no `receipts`): "Esta compra foi cancelada e não gera conta a pagar. Nada dela tinha entrado no estoque." Under it, with `undone`: "Estornada por {nome} em {data}: {motivo}", without the name for an integration key and without ": {motivo}" when none was sent; nothing for one undone before this | none |
| Registrada, with `undone` filled (the stock already undid it, the financeiro answers in seconds) | the line "Estornada por…" alone, and the page reads again | none |
| Desfeita | `warning`: "O estoque estornou as entradas desta compra, mas a conta a pagar já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la." and the link "Ver a conta a pagar" | none |

**Waiting for the stock** (6.13): while the purchase is Registrada, isn't waiting for its goods, and its entries do not exist (the movements of origin `input_purchase` are none), the page asks for the purchase and the movements every 3 seconds, up to 40 times, paused while the tab is hidden; when the entries appear a polite status says "O estoque registrou as entradas." After 2 minutes: "O estoque ainda não respondeu. Isso pode levar alguns minutos." and the `outline` `sm` button "Atualizar".

## Content below the block

### A compra

| Label | Content | API field |
|---|---|---|
| Fornecedor | the name as a link to `/parceiros/{supplier_id}` (with `partner:read`); "Fornecedor removido" when `supplier_name` is `null` | `supplier_id`, `supplier_name` |
| Data | `purchased_on` | `purchased_on` |
| Nota | the number, a link to the note's page when the purchase was registered from it; "—" when none | `invoice_number`, `fiscal_note` |
| Categoria | the category's name | `category_id`, `category_name` |
| Frete | only with a freight: "{valor}, na mesma nota", or "{valor}, de uma transportadora" and the link "Ver o frete" (with `freight:read`) | `freight_value`, `freight_id` |
| Pedido de compra | only when the purchase is the expense of a purchase request (slice 2 of `purchase-requests-and-quotes.md`): "Pedido 012/2026" as a link to `/comercial/compras/pedidos/{purchase_request_id}` (with `purchase_request:read`; plain text otherwise); "Pedido não encontrado" when `purchase_request_number` is `null` and the id is not | `purchase_request_id`, `purchase_request_number` |

### Itens

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | the name as a link to `/estoque/produtos/{product_id}` (with `product:read`); "Produto removido" when `product_name` is `null` | left | `items[].product_id`, `items[].product_name` |
| Quantidade | `Quantity` in the product's own unit (`items[].product_unit`: `kilogram`, `liter`, `unit`; the quantity is in the smallest unit, so grams, milliliters, or units); a product the stock no longer finds has no unit, and the quantity then reads as the raw integer with "(unidade desconhecida)". A seed whose quantity is a whole number of the packages it was bought with reads "800 kg (40 embalagens de 20 kg)", "25 kg (1 embalagem de 25 kg)": in the table, the packages on a second line; any other quantity reads only the kilos ("310 kg"). It is the package of the day it was bought: changing it later on the product changes nothing here | right, `tabular-nums` | `items[].quantity`, `items[].product_unit`, `items[].package_grams` |
| Custo total | `Money` | right | `items[].cost` |
| Custo por unidade | `Money` per unit ("R$ 6,00 / L"), the cost in the stock ÷ quantity, display only. With a freight it has the item's share, and under the table: "O custo por unidade já tem a parte do frete de cada item." | right | derived from `items[].stock_cost` |
| Frete (in the `tfoot`, above the total) | only when it is in the same nota | right | `freight_value` |
| Total (last row, the `tfoot`) | what the supplier is paid, from the API's total | right | `total` |

### Notas fiscais

The block `OperationInvoices` (`components/shared`, specified in `screens/fiscal/issue-invoice-dialog.md`), for `operation="input_purchase"`: the supplier's nota (XML, PDF, or both) attached to this purchase, and the button "Anexar nota" (owner or `invoice:create`), which opens `screens/fiscal/invoice-attach-form.md` with the purchase already set as the link. The purchase is usually typed from the supplier's nota, and this is where the nota itself is kept. It is drawn for a member who is an owner or holds `invoice:read` or `invoice:create`.

### Como corrigir

| The purchase | Text | Action |
|---|---|---|
| Registrada | "Se digitou errado, estorne a compra: as entradas dela saem do estoque juntas, o financeiro cancela a compra e a conta a pagar fica como Estornada. O estoque só estorna se ainda tiver tudo o que entrou. Para mudar as parcelas ou a categoria da conta, edite a conta." Who can't reverse and register again (with a carrier's freight, that includes `freight:create`): "Se digitou errado, peça a quem pode estornar a compra e registrar de novo: …" | "Estornar compra"; the link "Editar a conta" (owner or `title:update`) |
| Registrada, and the conta has a baixa | the text above and an `Alert` (warning): "A conta a pagar desta compra tem baixa. Estorne a baixa antes: com baixa, a compra não é desfeita." | the same action stays available |
| Cancelada | "Nada a corrigir: esta compra não vale." | none |
| Desfeita | "Estorne as baixas da conta a pagar." | the link "Ver a conta a pagar" |

## Estornar compra

Opens the `ReverseMovementDialog` (kind "input_purchase") of `screens/inventory/movement.md`, on any one of the purchase's entries (the page finds them with `GET /movements?origin=input_purchase&origin_id={id}`; the stock reverses all of them together). The dialog says that all the entries are reversed together and what the financeiro does. If the stock no longer has what entered (the diesel was already used), it refuses with `insufficient_stock`, and the dialog shows the line "O estoque já não tem tudo o que entrou nesta compra. Por exemplo, parte do insumo já foi usada." When the purchase is the expense of a purchase request and its conta has no baixa, the page adds one line to the dialog (the shared dialog takes an optional `extra` notice, 5.2): "O pedido 012/2026 volta para “Falta lançar”." (AC-24). While the conta has a baixa the estorno is refused (`title_has_settlements`), with the link to the conta. On success the page reloads: the badge becomes Cancelada (or Desfeita), and focus goes to the status block's heading. Call: `POST /movements/{id}/reverse` (inventory, reverse movement).

**With a reason (#107, part 8a; off until the server's parts 3a and 3b: `INPUT_PURCHASE_UNDO_ASKS_REASON` in `lib/records/movements.ts`).** The dialog says "Tudo o que esta compra trouxe sai do estoque, e a conta a pagar fica “Estornada”.", then, by case, the linked nota, "O frete é removido e a conta dele também fica “Estornada”." (a carrier's freight) and the pedido's line, and asks the required "Motivo do estorno" (line breaks are kept). It sends `{ reason, scope: "purchase" }`. When the purchase waits for its goods (`awaits_delivery`) and has no entry left in the stock, the dialog says "Nada desta compra entrou no estoque. A conta a pagar fica “Estornada”." and sends `POST /input-purchases/{id}/undo` with `{ version, reason }`; so the button shows on every Registrada that waits, for who has `movement:read`; on one that entered at its register, only once the entries exist. `conflict` shows "Esta compra mudou desde que você abriu. Atualize e tente de novo." with "Atualizar"; `period_closed`, `input_purchase_awaiting_stock` and `input_purchase_not_waiting` show the API's message; all of them keep the reason. "Como corrigir" reads: "Se digitou errado, estorne a compra: tudo o que ela trouxe sai do estoque, a compra fica cancelada e a conta a pagar fica “Estornada”. Depois registre de novo. Para mudar as parcelas ou a categoria da conta, edite a conta."

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the purchase with its items, supplier, category, and conta, and the movements of its entries | `GET /input-purchases/{id}` (`finance_input_purchase_get`) and `GET /movements?origin=input_purchase&origin_id={id}` |
| Estornar compra | the dialog above | `POST /movements/{id}/reverse` |
| Atualizar (after the wait ran out) | asks the purchase again | `GET /input-purchases/{id}` |
| Ver a conta a pagar; Ver os movimentos; Ver histórico; Editar a conta | navigate | none |
| Anexar nota; ver as notas da compra | the block "Notas fiscais" | `GET /invoices?operation=input_purchase&operation_id={id}&direction=received`; the attach form (fiscal) |

## What the response carries

As built (flat names; Q34 answered):

| Part | Fields |
|---|---|
| Purchase | `id`, `supplier_id`, `supplier_name`, `invoice_number`, `purchase_request_id`, `purchase_request_number`, `purchased_on`, `category_id`, `category_name`, `status` (`registered`, `canceled`, `reverted`), `total`, `items[]` (`product_id`, `product_name`, `product_category`, `product_subcategory`, `product_unit`, `quantity`, `cost`, `stock_cost`, `line`, `missing_quantity`), `freight_value`, `freight_id`, `created_at`, `delivery` (`awaiting`: nothing came yet; `null` for a purchase out of force) |
| Conta | `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, `title_has_settlements` |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then the skeleton of the status block, of a `dl`, and of the table |
| Loaded | as in the layout |
| Waiting for the stock | the block with the waiting line and the live refetch above |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para compras de insumos" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open | plain text instead of the link |
| Success | the toast of the estorno ("Compra de insumos estornada.") and the new state of the page |

## Responsive

360 px as above. The dialog is full width at the bottom, with rounded top corners and stacked footers. The menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` "Compra de insumos" (`<title>` "Compra de insumos · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`; the table has a hidden `caption` "Itens da compra" and the total row is the `tfoot`.
- The situation is a word with an icon in the block and in the header. Focus returns to the button that opened the dialog, or to the status block's heading when that button is gone.

## Acceptance criteria covered

None (no feature spec). Derived from `InputPurchase` and the stock: the purchase always has a payable to the supplier of the items' total; the entries are made by the stock after `InputPurchaseRegistered`; a mistake is undone by reversing the entries (all at once, and only while the stock still has them), which cancels the purchase and removes its payable, or keeps both marked Reverted when the payable has a baixa.

## Open points

- The embedded names and the conta (Q34) are answered by the API as built. A conta kept by an undone purchase (Q38) is open in `design-system.md`, 14.2; the module's docs add that an already paid purchase is undone by estornar the baixa first, which "Como corrigir" says.
- The nota's XML or PDF is attached in `fiscal` (#11): the block "Notas fiscais" above lists them and opens the attach form. The "Nota" row of "A compra" is still the number typed in the purchase (`invoice_number`).

**Troca por insumos (barter, #60 slice 1):** the line "Troca" (the contract that pays this purchase in sacas) is specified in `contract-barter.md`.

## Registered from a note (#184, slice 6)

`docs/product/features/note-to-stock-and-contracts.md`, AC-9, AC-15 and AC-19, as on the grain purchase (`purchase.md`, "Notas fiscais"). For who has `invoice:read`:

- **"Notas fiscais":** until the list brings the note, the block says "Ligando a nota 5120…" (`role="status"`), never that there is none. A canceled purchase doesn't say it.
- **"Nota"** in "A compra" is the number, as a link to the note's page, also while its link is on the way. Without `invoice:read`, or once the note was removed, the number as text.
- **"Estornar compra":** the dialog adds "A nota 5120 fica livre para outra compra ou conta." (**proposed**), only when the purchase will be canceled, since one left Desfeita keeps its note.
- **API field:** `fiscal_note` (`invoice_id`, `number`) of `GET /input-purchases/{id}`.
