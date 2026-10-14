# Uma compra de insumos

**Route:** `/financeiro/compras-de-insumos/{id}` · **Layout:** App · **Users:** the office clerk (checks what was typed, undoes a mistake), the owner or manager · **Permission to open:** owner or `input_purchase:read`; the estorno needs `movement:create` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/CLAUDE.md` (Input purchases, InputPurchase, InputPurchase usecases, Events), `backend/crates/inventory/CLAUDE.md` (Input purchases, Average cost, Reversing a movement). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (finance), 6.13, 6.15 (operations that follow the stock), 7.1, 7.2, 8, 9.

## Purpose

Show one purchase of supplies as it was typed and say where it stands: whether the stock already has its entries, and what conta it made. It is never edited or removed. What the page offers is the way to undo a mistake: reverse the entries in the stock, which cancels the purchase and removes its conta.

It follows the anatomy of 6.15.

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
|   juntas, e o financeiro cancela a compra e remove a conta a pagar. O        |
|   estoque só estorna se ainda tiver tudo o que entrou.   [ Estornar compra ] |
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
| Cancelada | "Esta compra foi cancelada e não gera conta a pagar. As entradas dela foram estornadas no estoque." | none |
| Desfeita | `warning`: "O estoque estornou as entradas desta compra, mas a conta a pagar já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la." and the link "Ver a conta a pagar" | none |

**Waiting for the stock** (6.13): while the purchase is Registrada and its entries do not exist (the movements of origin `input_purchase` are none), the page asks for the purchase and the movements every 3 seconds, up to 40 times, paused while the tab is hidden; when the entries appear a polite status says "O estoque registrou as entradas." After 2 minutes: "O estoque ainda não respondeu. Isso pode levar alguns minutos." and the `outline` `sm` button "Atualizar".

## Content below the block

### A compra

| Label | Content | API field |
|---|---|---|
| Fornecedor | the name as a link to `/parceiros/{id}` (with `partner:read`) | `supplier` |
| Data | `purchased_on` | `purchased_on` |
| Nota | the number; "—" when none | `invoice_number` |
| Categoria | the category's name | `category` |

### Itens

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | the name as a link to `/estoque/produtos/{id}` (with `product:read`) | left | `items[].product` |
| Quantidade | `Quantity` in the product's own unit | right, `tabular-nums` | `items[].quantity` |
| Custo total | `Money` | right | `items[].cost` |
| Custo por unidade | `Money` per unit ("R$ 6,00 / L"), cost ÷ quantity, display only | right | derived |
| Total (last row, the `tfoot`) | the sum of the costs, from the API's total | right | `total` |

### Notas fiscais

The block `OperationInvoices` (`components/shared`, specified in `screens/fiscal/issue-invoice-dialog.md`), for `operation="input_purchase"`: the supplier's nota (XML, PDF, or both) attached to this purchase, and the button "Anexar nota" (owner or `invoice:create`), which opens `screens/fiscal/invoice-attach-form.md` with the purchase already set as the link. The purchase is usually typed from the supplier's nota, and this is where the nota itself is kept. It is drawn for a member who is an owner or holds `invoice:read` or `invoice:create`.

### Como corrigir

| The purchase | Text | Action |
|---|---|---|
| Registrada | "Se digitou errado, estorne a compra: as entradas dela saem do estoque juntas, e o financeiro cancela a compra e remove a conta a pagar. O estoque só estorna se ainda tiver tudo o que entrou. Para mudar as parcelas ou a categoria da conta, edite a conta." | "Estornar compra"; the link "Editar a conta" (owner or `title:update`) |
| Registrada, and the conta has a baixa | the text above and an `Alert` (warning): "A conta a pagar desta compra tem baixa. Estorne a baixa antes, para a conta sair junto: senão a compra fica como «Desfeita» e a conta é mantida." | the same action stays available |
| Cancelada | "Nada a corrigir: esta compra não vale." | none |
| Desfeita | "Estorne as baixas da conta a pagar." | the link "Ver a conta a pagar" |

## Estornar compra

Opens the `ReverseMovementDialog` (kind "input_purchase") of `screens/inventory/movement.md`, on any one of the purchase's entries (the page finds them with `GET /movements?origin=input_purchase&origin_id={id}`; the stock reverses all of them together). The dialog says that all the entries are reversed together and what the financeiro does. If the stock no longer has what entered (the diesel was already used), it refuses with `insufficient_stock`, and the dialog shows the line "O estoque já não tem tudo o que entrou nesta compra. Por exemplo, parte do insumo já foi usada." On success the page reloads: the badge becomes Cancelada (or Desfeita), and focus goes to the status block's heading. Call: `POST /movements/{id}/reverse` (inventory, reverse movement).

## Actions

Routes follow the API's standard and are assumed until `openapi.json` has them.

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the purchase with its items, supplier, category, and conta, and the movements of its entries | `GET /input-purchases/{id}` (finance, input purchase get) and `GET /movements?origin=input_purchase&origin_id={id}` |
| Estornar compra | the dialog above | `POST /movements/{id}/reverse` |
| Atualizar (after the wait ran out) | asks the purchase again | `GET /input-purchases/{id}` |
| Ver a conta a pagar; Ver os movimentos; Ver histórico; Editar a conta | navigate | none |
| Anexar nota; ver as notas da compra | the block "Notas fiscais" | `GET /invoices?operation=input_purchase&operation_id={id}&direction=received`; the attach form (fiscal) |

## What the response must carry

Designed with the recommended option of Q34.

| Part | Needed |
|---|---|
| Purchase | `supplier: { id, name }`, `purchased_on`, `invoice_number`, `category: { id, name }`, `status`, `total`, `items[]` (`product: { id, name, category, subcategory, unit }`, `quantity`, `cost`) |
| Conta | `title: { id, description, status, next_due_on, installments_count, has_settlements }` |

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

360 px as above. The dialog is full width with 16 px margins and stacked footers. The menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` "Compra de insumos" (`<title>` "Compra de insumos · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`; the table has a hidden `caption` "Itens da compra" and the total row is the `tfoot`.
- The situation is a word with an icon in the block and in the header. Focus returns to the button that opened the dialog, or to the status block's heading when that button is gone.

## Acceptance criteria covered

None (no feature spec). Derived from `InputPurchase` and the stock: the purchase always has a payable to the supplier of the items' total; the entries are made by the stock after `InputPurchaseRegistered`; a mistake is undone by reversing the entries (all at once, and only while the stock still has them), which cancels the purchase and removes its payable, or keeps both marked Reverted when the payable has a baixa.

## Open points

- The embedded names and the conta (Q34) and a conta kept by an undone purchase (Q38) are in `design-system.md`, 14.2.
- The nota's XML or PDF is attached in `fiscal` (#11): the block "Notas fiscais" above lists them and opens the attach form. The "Nota" row of "A compra" is still the number typed in the purchase (`invoice_number`).
