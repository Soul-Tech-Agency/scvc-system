# Registrar compra de insumos

**Route:** `/financeiro/compras-de-insumos/nova` · **Layout:** App · **Users:** the office clerk, typing the supplier's nota fiscal; the owner · **Permission to open:** owner or `input_purchase:create`; the pickers need `partner:read`, `product:read`, `category:read`, and, for a purchase already paid, `account:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/input-purchases.md` (Input purchases, InputPurchase, InputPurchase usecases: register), `backend/crates/finance/docs/categories-and-report.md` (Category), `backend/crates/inventory/docs/tickets-and-purchases.md` (Input purchases), `backend/crates/inventory/docs/stock-balances.md` (Average cost). Contract: `src/infra/http/input_purchase.rs` (`finance_input_purchase_register`). Patterns: `design-system.md` 6.3, 6.12 (finance pickers), 6.14, 7.1, 7.2, 7.5, 8, 9.

## Purpose

Register what the supplier's nota says: who sold, on what date, the items with their quantities and the total cost of each, which category the spending goes to, and how it is paid. One step does three things: the items enter the company's own stock with their cost (which updates each item's average cost), a conta a pagar to the supplier is made, and the purchase is kept.

A clerk types many notas a day, so the form is a short header and a table of items that the keyboard crosses without the mouse. It is for products outside grain; a grain product is refused (`product_is_grain`), and the picker already says so.

## Layout

```
+------------------------------------------------------------------+
| Compras de insumos / Registrar compra                            |
|                                                                  |
| Registrar compra de insumos                                      |
|                                                                  |
| Fornecedor                           Data da compra              |
| [ Posto Boa Estrada        v ]       [ 14/10/2026 ] [cal]        |
| Nota (opcional)                      Categoria                   |
| [ 123456 ]                           [ Combustível           v ] |
|                                                                  |
| Itens                                                            |
| +--------------------------------------------------------------+ |
| | Produto                   Quantidade       Custo total       | |
| | [ Diesel S10 v ]          [ 2.000 ] L      [ R$ 12.000,00 ]  | |
| |                           R$ 6,00 / L                [ Remover ] | |
| +--------------------------------------------------------------+ |
| [ + Adicionar item ]                                             |
| Total da compra: R$ 12.000,00                                    |
|                                                                  |
| Como foi pago                                                    |
| (•) A pagar    ( ) Já foi pago                                   |
| Parcelas  (InstallmentsField)                                    |
| A conta a pagar será descrita como «Compra de insumos (NF        |
| 123456) em 14/10/2026».                                          |
|                                                                  |
|        [ Cancelar ] [ Registrar e adicionar outra ] [ Registrar compra de insumos ] |
+------------------------------------------------------------------+
```

`max-w-3xl`. The items are a table from 768 px (a row has the product, the quantity with its unit, the total cost, and, under the quantity, the cost per unit as text) and one block per item below it. "Já foi pago" replaces "Parcelas" with the account and the date of the payment:

```
| Como foi pago                                                    |
| ( ) A pagar    (•) Já foi pago                                   |
| Pago com a conta                    Data do pagamento            |
| [ Sicredi Principal        v ]      [ 14/10/2026 ] [cal]         |
| A conta a pagar nasce já paga: sai R$ 12.000,00 da conta         |
| Sicredi Principal em 14/10/2026.                                 |
```

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `PartnerCombobox`, `DateInput`, `Input`, `CategorySelect` (despesas), a table of rows with `ProductCombobox`, `QuantityInput`, and `MoneyInput`, `RadioGroup`, `InstallmentsField` (6.14), `AccountSelect`, `Button`, `Alert`, `FormActions`, `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Fornecedor | `PartnerCombobox` (every partner, Q31) | yes | empty; autofocus | "Escolha o fornecedor." | `supplier_id` |
| Data da compra | `DateInput` | yes | today | "Informe a data da compra." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." | `purchased_on` |
| Nota (opcional) | `Input`, text (a nota number can carry letters or a series), max 200 characters (the API's limit; trimmed, no control characters) | no | empty | — | `invoice_number` |
| Categoria | `CategorySelect` of despesas | yes | empty | "Escolha a categoria." · from the API: `category_kind_mismatch` | `category_id` |
| Produto (each item) | `ProductCombobox`; a grain product is shown disabled with "É grão: use a compra de grão." | yes | empty | "Escolha o produto." · from the API: `product_is_grain` | `items[].product_id` |
| Quantidade (each item) | `QuantityInput` in the product's own unit (kg, L, or un; 7.2); the suffix appears when the product is chosen | yes | empty | "Informe a quantidade." · "A quantidade deve ser maior que zero." · "Use até 3 casas decimais." · "Use um número inteiro." (un) | `items[].quantity` (smallest unit) |
| Custo total (each item) | `MoneyInput`, zero allowed | yes | empty | "Informe o custo. Use R$ 0,00 se não houver." | `items[].cost` (cents) |
| Como foi pago | `RadioGroup`: "A pagar", "Já foi pago" | yes | A pagar | — | `installments` or `paid_from` |
| Parcelas | `InstallmentsField` (6.14), expected total = the items' total | when "A pagar" | one parcela, due on the date of the purchase | the messages of 6.14 · from the API: `installments_total_mismatch` | `installments[]` |
| Pago com a conta | `AccountSelect` | when "Já foi pago" | the only account, when there is one | "Escolha a conta." | `paid_from.account_id` |
| Data do pagamento | `DateInput` | when "Já foi pago" | the date of the purchase | "Informe a data do pagamento." · "Data inválida. Use dd/mm/aaaa." | `paid_from.settled_on` |

**Rules the screen follows (the API enforces them):**

- **At least one item,** and **the total must be above zero** ("O total da compra precisa ser maior que zero."); an item's cost may be zero (a free sample), but not all of them.
- **The cost is the whole item's, not per unit.** The helper under "Custo total" says "O valor de toda a quantidade, não o preço de uma unidade." and the live line under the quantity shows "R$ 6,00 / L" (cost divided by quantity, display only, 7.1).
- **The description of the conta is told before it is made** (`backend/crates/finance/docs/input-purchases.md`, Input purchases): "A conta a pagar será descrita como «Compra de insumos em 14/10/2026»", or with a nota "«Compra de insumos (NF 123456) em 14/10/2026»". It updates with the date and the nota.
- **The items table:** a row is added with "Adicionar item" and focus moves to its product; "Remover" (a `ghost` `sm` button, "Remover o item 2") exists while there is more than one row. Tab crosses product, quantity, and cost, then the next row; Enter inside a field still submits the form (6.3).
- **Already paid:** with "Já foi pago" the purchase has one parcela, due and settled on the date of the payment, and the payment leaves the chosen account in the same step. The payment's date can not be before the account's opening (the API says so).
- **The total of the parcelas** must equal the items' total: while the items change, the `InstallmentsField` keeps its single parcela in step with the total (automatic mode).

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar compra de insumos (submit; Enter) | on 201: toast "Compra de insumos registrada.", goes to the purchase's page, where the page waits for the entries in the stock (6.13) | `POST /input-purchases` (`finance_input_purchase_register`) |
| Registrar e adicionar outra | registers, shows the toast, keeps the date and the category, clears the supplier, the nota, the items, and the payment; focus on "Fornecedor" | `POST /input-purchases` |
| Cancelar | back to `/financeiro/compras-de-insumos`; with unsaved changes, asks "Descartar as alterações?" | none |

The body is `supplier_id`, `invoice_number` (optional), `purchased_on` (`yyyy-MM-dd`), `category_id`, `items` (`product_id`, `quantity` in the smallest unit, `cost` in cents), and either `installments` (`[{ due_on, amount }]`, adding up to the items' total) or `paid_from` (`account_id`, `settled_on`). The answer (201) is the purchase with its conta.

## States and texts

| State | What the user sees |
|---|---|
| Submitting | "Registrando…" with `Spinner` on the button; the form disabled |
| 422 `product_is_grain` | under that item's product: the API's message and "Use a compra de grão."; the picker is refreshed |
| 422 `installments_total_mismatch` ("O total das parcelas deve ser igual ao total dos itens.") | under the sum line: the API's message |
| 422 `category_kind_mismatch` | under "Categoria": the API's message and "Escolha uma categoria de despesa." |
| 422 `invalid` | the API's message under the field in `field` (an item's field under its row); a field not in the form goes to an `Alert` at the top, and a form with more than 8 fields also shows "Corrija os campos marcados para continuar." |
| 404 `not_found` (supplier, product, category, or account removed) | the API answers with no `field`, so the screen does not guess: an `Alert` at the top with the API's message, and the pickers are refreshed (section 9) |
| 409 `conflict` (the category or the account was removed at the same time) | toast with the API's message; the pickers are refreshed |
| 403 `forbidden` | `Alert` destructive at the top with the API's message |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| A picker without permission | "Você não tem permissão para ver os parceiros." (or "os produtos", "as categorias", "as contas"); a required one keeps the button disabled, with an `Alert` info at the top |
| No permission | `ForbiddenState` |
| Success | the toast above |

## Responsive

360 px: one column, every field full width at 44 px; each item is a block (product, then quantity with its unit and the cost, the cost per unit as text, "Remover" at 44 px); "Adicionar item" is full width; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side, "Registrar e adicionar outra" as an `outline` button under the title. The product picker opens as a bottom sheet (6.12).

## Accessibility

- Every field has a visible label; in the items table each input has a hidden label that names its row ("Produto do item 2", "Quantidade do item 2", "Custo total do item 2").
- "Total da compra" and the cost per unit are plain text tied to their fields by `aria-describedby`; the total updates politely, at most once per second.
- After "Registrar e adicionar outra" focus lands on "Fornecedor" and a polite status says "Compra de insumos registrada. Formulário limpo."

## Acceptance criteria covered

None (no feature spec). Derived from `InputPurchase`: at least one item of a product outside grain (`product_is_grain`), a quantity above zero and a cost of zero or more each, a total above zero; an expense category; a date not in the future; either the parcelas of the payable (whose total equals the items') or `paid_from`; the entries are made by the stock afterwards.

## Open points

- The quantity unit of each product comes from the product picker (Q15); the purchase's own response carries each item's `product_unit`.
- Attaching the nota's XML or PDF belongs to `fiscal` (#11) and is not in this form: it is done from the purchase's page, in the block "Notas fiscais" (`input-purchase.md`), or from the notes list.
