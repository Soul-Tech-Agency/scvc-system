# Registrar compra de insumos

**Route:** `/financeiro/compras-de-insumos/nova` · **Layout:** App · **Users:** the office clerk, typing the supplier's nota fiscal; the owner · **Permission to open:** owner or `input_purchase:create`; the pickers need `partner:read`, `product:read`, `category:read`, and, for a purchase already paid, `account:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/input-purchases.md` (Input purchases, InputPurchase, InputPurchase usecases: register), `backend/crates/finance/docs/categories-and-report.md` (Category), `backend/crates/inventory/docs/tickets-and-purchases.md` (Input purchases), `backend/crates/inventory/docs/stock-balances.md` (Average cost). Contract: `src/infra/http/input_purchase.rs` (`finance_input_purchase_register`). Patterns: `design-system.md` 6.3, 6.12 (finance pickers), 6.14, 7.1, 7.2, 7.5, 8, 9. The expense of a purchase request (slice 2 of `docs/product/features/purchase-requests-and-quotes.md`): `screens/procurement/expense-from-request.md`. A seed typed by the package: `docs/product/features/farm-input-receipt.md` (AC-43 to AC-45).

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
| Frete                                                            |
| (•) Sem frete   ( ) Na mesma nota   ( ) De uma transportadora    |
|                                                                  |
| Como foi pago                                                    |
| (•) A pagar    ( ) Já foi pago                                   |
| Parcelas  (InstallmentsField)                                    |
| A conta a pagar será descrita como “Compra de insumos (NF        |
| 123456) em 14/10/2026”.                                          |
|                                                                  |
|        [ Cancelar ] [ Registrar e adicionar outra ] [ Registrar compra de insumos ] |
+------------------------------------------------------------------+
```

The quantity of a seed whose product has the weight of the package ("Semente por embalagem", below):

```
desktop (the "Quantidade" cell)          phone (the item's block)
| Quantidade                    |        | Quantidade     [     800 ] kg    |
| [              800 ] kg       |        | Embalagens de 20 kg (opcional)   |
| Embalagens de 20 kg (opcional)|        | [                  40 ]          |
| [               40 ]          |        | R$ 5,50 / kg                     |
| R$ 5,50 / kg                  |        | R$ 110,00 por embalagem          |
| R$ 110,00 por embalagem       |        | Custo total    [ R$ 4.400,00 ]   |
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
| Embalagens de {20 kg} (opcional), only for a product with `package_grams` | whole number, `inputMode="numeric"`, right-aligned | no | worked out from the kilos | "Use um número inteiro." (a comma or a point); any other error shows under the kilos, with the messages above | none; it fills `items[].quantity` |
| Custo total (each item) | `MoneyInput`, zero allowed | yes | empty | "Informe o custo. Use R$ 0,00 se não houver." | `items[].cost` (cents) |
| Frete | `RadioGroup`: "Sem frete", "Na mesma nota", "De uma transportadora" (only with `freight:create`) | yes | Sem frete | — | `freight` |
| Valor do frete | `MoneyInput` | with a freight | empty | "Informe o valor do frete." · "O valor do frete deve ser maior que zero." | `freight.value` |
| Vencimento do frete | `DateInput` | when "De uma transportadora" | the date of the purchase | "Informe o vencimento do frete." · "Data inválida. Use dd/mm/aaaa." | `freight.due_on` |
| Transportadora | `PartnerCombobox` | when "De uma transportadora" | empty | "Escolha a transportadora." | `freight.carrier_id` |
| Como foi pago | `RadioGroup`: "A pagar", "Já foi pago" | yes | A pagar | — | `installments` or `paid_from` |
| Parcelas | `InstallmentsField` (6.14), expected total = the items' total plus the freight of the same nota | when "A pagar" | one parcela, due on the date of the purchase | the messages of 6.14 · from the API: `installments_total_mismatch` | `installments[]` |
| Pago com a conta (with cards: Pago com) | `AccountSelect` with the cards (`cards.md`, "Where an account already paid"); with a credit card, "Parcelas no cartão", its bills, and "A conta a pagar nasce já paga com o cartão {nome}: {valor} entram na fatura, e nenhuma conta bancária muda agora." | when "Já foi pago" | the only account, when there is one | "Escolha a conta." | `paid_from.account_id` |
| Data do pagamento | `DateInput` | when "Já foi pago" | the date of the purchase | "Informe a data do pagamento." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser depois de hoje." | `paid_from.settled_on` |

**Rules the screen follows (the API enforces them):**

- **At least one item,** and **the total must be above zero** ("O total da compra precisa ser maior que zero."); an item's cost may be zero (a free sample), but not all of them.
- **The cost is the whole item's, not per unit.** The helper under "Custo total" says "O valor de toda a quantidade, não o preço de uma unidade." and the live line under the quantity shows "R$ 6,00 / L" (cost divided by quantity, display only, 7.1).
- **The description of the conta is told before it is made** (`backend/crates/finance/docs/input-purchases.md`, Input purchases): "A conta a pagar será descrita como “Compra de insumos em 14/10/2026”", or with a nota "“Compra de insumos (NF 123456) em 14/10/2026”". It updates with the date and the nota.
- **The items table:** a row is added with "Adicionar item" and focus moves to its product; "Remover" (a `ghost` `sm` button, "Remover o item 2") exists while there is more than one row. Tab crosses product, quantity, and cost, then the next row; Enter inside a field still submits the form (6.3).
- **Semente por embalagem** (AC-43 to AC-45). The quantity is always the kilos, and only the kilos are sent. "Embalagens de 20 kg" is a second way to fill the same number, with no mode or unit to choose, and only an item whose product has the weight of its package has it; every other item, a seed without the weight included, has nothing new.
  - Typing packages fills the kilos (40 gives 800 kg), and clearing them clears the kilos. Typing kilos shows the packages when they are whole; otherwise the field is empty, with no warning (310 kg is a valid quantity).
  - A text with a comma or a point ("2,5" typed, "40,0" pasted) stays in the field with "Use um número inteiro.", and the kilos stay empty until it is corrected or the kilos are typed: it is never read as 25 or 400 packages.
  - Under them, to check against the nota: the price per kilo of every item and, only with whole packages, "R$ 110,00 por embalagem" (the total divided by the packages, rounded to the cent, never sent).
  - Another product: the kilos that came from packages are cleared when the new product has another package, or none, so that 40 packages of 20 kg don't become 32 of 25 kg. Under the kilos: "Quantidade apagada. Digite de novo." Kilos typed as kilos stay, and so does a quantity whose package is the same.
  - The kilos that a purchase request fills, also when it changes with the form open, show their packages too and count as typed kilos. The package is the product's when it was chosen: changing it later on the product changes nothing on the open form.
- **Already paid:** with "Já foi pago" the purchase has one parcela, due and settled on the date of the payment, and the payment leaves the chosen account in the same step. The payment's date can not be before the account's opening (the API says so).
- **The freight** (2026-12-29) enters the cost of the products, divided by the value of each one. Under "Frete": "O frete entra no custo dos produtos, dividido pelo valor de cada um. Depois de registrada a compra, ele não muda." Without `freight:create` it adds "Para frete de transportadora, peça a um dono “Fretes: Criar”." With "Na mesma nota" it adds to what the supplier is paid, and the form says "A pagar ao fornecedor, com o frete: R$ 13.000,00." With "De uma transportadora", under the picker: "A transportadora ganha uma conta a pagar própria, separada da conta do fornecedor."
- **The total of the parcelas** must equal the items' total, plus the freight of the same nota: while the items change, the `InstallmentsField` keeps its single parcela in step with the total (automatic mode).

## From a purchase request (procurement, slice 2)

The route `/financeiro/compras-de-insumos/nova?pedido={id}` registers the expense of a bought purchase request as an input purchase (the items enter the stock). Either kind of expense is valid for any request; the input purchase is the one **suggested** when the request names a stock product, and when it names none the form opens with an info `Alert` that says when it fits and a button to the plain payable (`expense-from-request.md`, "Entry points"). What the form reads, checks, fills, shows, and does afterwards is specified once in `screens/procurement/expense-from-request.md`. This form keeps all of its own rules and changes only this:

- **Filled from the request:** "Data da compra" = the purchase date; the first item's "Produto" = the request's product (empty when the request names none), its "Custo total" = the value bought, the chosen quote's total or the value typed without a quote (editable), and its "Quantidade" empty in the product's unit, with the line under it "O pedido foi de 2 galões. Digite a quantidade na unidade do estoque: litros." (AC-21; when the request's unit is the product's own, the quantity is prefilled and editable); "Como foi pago" = "A pagar" with one parcela due on the purchase date. "Fornecedor", "Nota", and "Categoria" stay empty (the category is required).
- **"Fornecedor"** is the `PartnerCombobox` with `typeFirst="supplier"` and `initialSearch` set to the store's name, with the line under it "Na compra, a loja foi “Loja B”. Procure o fornecedor com esse nome ou cadastre um novo."
- **Coming back from the partner form.** The form reads `parceiro={id}` (as the payable form does) and, when it comes with `pedido`, chooses that supplier in "Fornecedor": the clerk who registered the supplier (`/parceiros/novo?tipo=supplier&nome=…&retorno=…`) returns with him chosen.
- **The notice** "Despesa do pedido 012/2026" (an `Alert` info) is under the page header on every step. The review (`Conferir`) adds the line "Pedido de compra: 012/2026" to "A compra" and ends its consequence sentence with " O pedido 012/2026 passa a mostrar esta despesa."
- **The body** of `POST /input-purchases` carries `purchase_request_id`, besides the fields above.
- **Not offered:** "Registrar e adicionar outra" (one expense per request). `Cancelar` goes to the request.
- **Errors:** 422 `purchase_request_changed` as in `screens/procurement/expense-from-request.md`; 422 `purchase_request_not_bought` and `purchase_request_has_expense` show as an `Alert` destructive at the top of the last step with the API's message and the button "Ver o pedido".
- **After 201:** the usual toast "Compra de insumos registrada.", then the request's page with `despesa=lancada` (not the purchase's page, whose wait for the stock keeps working when the clerk opens it from the request's "Ver a compra de insumos").
- **In steps (6.20):** `formId` `compra-de-insumos:pedido:{id}`; the form opens on the first step with a required question empty ("A compra").

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar compra de insumos (submit; Enter) | on 201: toast "Compra de insumos registrada.", goes to the purchase's page, where the page waits for the entries in the stock (6.13) | `POST /input-purchases` (`finance_input_purchase_register`) |
| Registrar e adicionar outra | registers, shows the toast, keeps the date and the category, clears the supplier, the nota, the items, and the payment; focus on "Fornecedor" | `POST /input-purchases` |
| Cancelar | back to `/financeiro/compras-de-insumos`; with unsaved changes, asks "Descartar as alterações?"; a new one without `input_purchase:read` goes to `/`, and the list in the breadcrumb is not a link | none |

The body is `supplier_id`, `invoice_number` (optional), `purchased_on` (`yyyy-MM-dd`), `category_id`, `items` (`product_id`, `quantity` in the smallest unit, `cost` in cents), `freight` (optional: `value`, and for a carrier `carrier_id` and `due_on`), and either `installments` (`[{ due_on, amount }]`, adding up to the items' total plus the freight of the same nota) or `paid_from` (`account_id`, `settled_on`). The answer (201) is the purchase with its conta.

## States and texts

| State | What the user sees |
|---|---|
| Submitting | "Registrando…" with `Spinner` on the button; the form disabled |
| 422 `product_is_grain` | under that item's product: the API's message and "Use a compra de grão."; the picker is refreshed |
| 422 `installments_total_mismatch` ("O total das parcelas deve ser igual ao total dos itens.") | under the sum line: the API's message (with a freight in the nota, "… ao total dos itens com o frete.") |
| 422 `category_kind_mismatch` | under "Categoria": the API's message and "Escolha uma categoria de despesa." |
| 422 `invalid` | the API's message under the field in `field` (an item's field under its row); a field not in the form goes to an `Alert` at the top, and a form with more than 8 fields also shows "Corrija os campos marcados para continuar." |
| 404 `not_found` (supplier, product, category, or account removed) | the API answers with no `field`, so the screen does not guess: an `Alert` at the top with the API's message, and the pickers are refreshed (section 9) |
| 409 `conflict` (the category or the account was removed at the same time) | toast with the API's message; the pickers are refreshed |
| 403 `forbidden` | `Alert` destructive at the top with the API's message |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver compras de insumos", in another tab (only with `input_purchase:read`), and the button "Registrar outro"; what was typed stays |
| A picker without permission | "Você não tem permissão para ver os parceiros." (or "os produtos", "as categorias", "as contas"); a required one keeps the button disabled, with an `Alert` info at the top |
| No permission | `ForbiddenState` |
| Success | the toast above; a member without `input_purchase:read` goes to `/`, which opens the first page he can read |

## Sending again

The same rules as in `title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/input-purchases`.
- After a lost answer or an earlier record the purchases, the contas a pagar, the extrato, the balances and the stock movements are read again.
- The dates suggested are of the day the form was opened, also after midnight. A form opened again on another day suggests that day, and the API answers `idempotency_key_reused`.

## Responsive

360 px: one column, every field full width at 44 px; each item is a block (product, then quantity with its unit and the cost, the cost per unit as text, "Remover" at 44 px); "Adicionar item" is full width; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side, "Registrar e adicionar outra" as an `outline` button under the title. The product picker opens as a bottom sheet (6.12).

## Accessibility

- Every field has a visible label; in the items table each input has a hidden label that names its row ("Produto do item 2", "Quantidade do item 2", "Custo total do item 2"). The packages keep a visible label also in the table, because the column's header names only the quantity ("Embalagens de 20 kg do item 2 (opcional)").
- "Total da compra" and the cost per unit are plain text tied to their fields by `aria-describedby`; the total updates politely, at most once per second.
- Tab goes from the product to the kilos, to the packages when there are any, and to the cost. Going from empty kilos to the packages, or back, marks nothing as wrong; leaving the two does. Typing packages announces the kilos politely, with the item ("Item 2: 800 kg"), and so is "Item 2: Quantidade apagada. Digite de novo."
- After "Registrar e adicionar outra" focus lands on "Fornecedor" and a polite status says "Compra de insumos registrada. Formulário limpo."
- After a lost answer or an earlier record found, focus lands on the `Alert`; the next stops are the link and "Registrar outro", when they are shown.

## Acceptance criteria covered

AC-43 (typing), AC-44 (typing) and AC-45 of `docs/product/features/farm-input-receipt.md`: a seed typed by the package. How a saved purchase reads ("800 kg (40 embalagens de 20 kg)") is in `input-purchase.md`, "Itens". The rest has no feature spec. Derived from `InputPurchase`: at least one item of a product outside grain (`product_is_grain`), a quantity above zero and a cost of zero or more each, a total above zero; an expense category; a date not in the future; either the parcelas of the payable (whose total equals the items') or `paid_from`; the entries are made by the stock afterwards.

## Open points

- The quantity unit of each product comes from the product picker (Q15); the purchase's own response carries each item's `product_unit`.
- Attaching the nota's XML or PDF belongs to `fiscal` (#11) and is not in this form: it is done from the purchase's page, in the block "Notas fiscais" (`input-purchase.md`), or from the notes list.

## "O insumo já chegou?" (hidden until the server's `input_receipts_active`)

Only while `input_receipts_active` of `GET /finance/settings` is `true`; with it `false` or missing (an older server), the form and its body are the ones above.

While the settings are being read, a submit waits for them; if the question appears, the focus goes to it with "Informe se o insumo já chegou." When their read fails, nothing is registered: "Não foi possível conferir se a compra pode ser registrada antes de o insumo chegar.", with "Tentar de novo", and the buttons that register are off until it is read.

- `RadioField` after "Categoria", required, **nothing marked** on a new form, after "Registrar e adicionar outra" and from a pedido: "Informe se o insumo já chegou." Sent as `awaits_delivery`.
  - "Já chegou": "Tudo o que está na compra entra no estoque agora, com a data da compra. Se chegou em outro dia, em partes ou com diferença, escolha “Ainda não chegou” e use “Receber”."
  - "Ainda não chegou": "A conta a pagar é criada agora. O estoque só aumenta quando a chegada for registrada em “Receber”."
- 422 `input_receipt_unavailable` (turned off meanwhile): the API's message in the alert; nothing is saved, what was typed stays, and the settings are read again. The question stays while "Ainda não chegou" is marked, so nobody enters the stock without choosing it.
- "Ainda não chegou" and an answer without `awaits_delivery: true` (an older server): no success text, no other page, nothing cleared, and the buttons that register are off, so it isn't registered twice. A `warning` alert takes the focus: "Esta compra entrou no estoque agora. Se o insumo ainda não chegou, estorne a compra e registre de novo depois.", with "Ver compra". Who already left reads the same text in a notice.
