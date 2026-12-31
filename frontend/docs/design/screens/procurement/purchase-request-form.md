# Novo pedido e editar pedido

**Routes:** `/comercial/compras/pedidos/novo` (register) and `/comercial/compras/pedidos/{id}/editar` (edit) · **Layout:** App · **Users:** whoever needs something bought: the farm manager on a phone in the field, the workshop, the office clerk; the buyer and the owner when they fix a request · **Permission to open:** owner or `purchase_request:create` (new), `purchase_request:update` (edit); the product picker needs `product:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/procurement/docs/requests-and-quotes.md` (PurchaseRequest, Value objects, PurchaseRequest usecases: register and update, Routes, Errors), `backend/crates/procurement/docs/choosing-and-buying.md` (Buying: `bought_on` and `bought_by`). Feature: `docs/product/features/purchase-requests-and-quotes.md`. Contract: `procurement_purchase_request_register`, `procurement_purchase_request_update`. Patterns: `design-system.md` 6.3, 6.12, 6.20 (why this form is not in steps), 7.5, 8, 9.

## Purpose

Ask for an item or a service in the fewest taps: what, how many, and who is asking. Nothing else is needed to start; the office quotes and buys later. The system gives the request its number (`012/2026`) and tells it back at once, because the person who asked usually has to tell it to someone.

One request is one item. A job with several items is several requests (the sheet had one line per item as well).

Editing is for fixing: the item, the quantity, or the unit while no store is chosen; who asked, the date, and the notes in any status but Cancelado; and, after the purchase, its date and who bought.

## Why this form is one page (6.20)

The count of 6.20 for the new record: "Item ou serviço" (1), "Quantidade" with its unit (1), "Produto do estoque" (1), "Solicitado por" (1), and the closed block "Mais detalhes (opcional)" with the date and the notes (1) make **5 questions**: a one-page form (6.3), the threshold being 6. The date and the notes sit in the closed block on purpose: the date is today in nearly every request and the notes are rare, so the farm manager meets four fields and one button on his phone. If a sixth question is added later, the form becomes two steps (formId `pedido`): 1 "O pedido" (item, quantity and unit, stock product) and 2 "Quem pediu" (solicitado por, date, notes), without a review (the last step already holds what it works out).

## Layout

New, desktop:

```
+------------------------------------------------------------------+
| Pedidos de compra / Novo pedido                                  |
|                                                                  |
| Novo pedido                                                      |
|                                                                  |
| Item ou serviço                                                  |
| [ Cimento CP-II 50 kg                                   ]        |
| Exemplo: Cimento CP-II 50 kg, ou Solda do eixo da carreta.       |
|                                                                  |
| Quantidade                                                       |
| [ 10_______ ] [ Saco v ]                                         |
|                                                                  |
| Produto do estoque (opcional)                                    |
| [ Escolha o produto                                         v ]  |
| Escolha se o item é um produto que a companhia guarda no         |
| estoque, como óleo ou peça. O financeiro sugere lançá-lo no      |
| estoque quando comprar.                                          |
|                                                                  |
| Solicitado por                                                   |
| [ Zé (oficina)                                          ]        |
|                                                                  |
| > Mais detalhes (opcional)                                       |
|   Data do pedido · Observações                                   |
|                                                                  |
|        [ Cancelar ] [ Registrar e pedir outro ] [ Registrar pedido ] |
+------------------------------------------------------------------+
```

`max-w-2xl`. "Quantidade" and its unit are one control: the number field with the unit `Select` as its suffix (the `QuantityInput` pattern of 7.2, in its decimal mode, with the 22 units below). "Mais detalhes (opcional)" is a `Collapsible` that starts closed (and opens by itself when it has an error), holding the date (`DateInput`, default today) and the notes (`Textarea`, 2 rows).

Edit, desktop (a request in Em cotação):

```
+------------------------------------------------------------------+
| Pedidos de compra / Pedido 012/2026 / Editar                     |
|                                                                  |
| Editar pedido 012/2026                                           |
|                                                                  |
| O pedido                                                         |
| Item ou serviço  [ Cimento CP-II 50 kg                      ]    |
| Quantidade       [ 10 ] [ Saco v ]                               |
| Produto do estoque (opcional)  [ Escolha o produto        v ]    |
| ----------------------------------------------------------------|
| Quem pediu                                                       |
| Solicitado por   [ Zé (oficina)                             ]    |
| Data do pedido   [ 12/10/2026 ] [cal]                            |
| Observações (opcional)  [                                   ]    |
|                                                                  |
|                                      [ Cancelar ] [ Salvar ]     |
+------------------------------------------------------------------+
```

The edit page is one page with sections (6.20 "Editing"): "O pedido", "Quem pediu", and, only for a bought request, "A compra" (the date of the purchase and who bought). No "Mais detalhes": everything that can change is in sight. The `h1` is "Editar pedido 012/2026".

Phone (360 px): one column, every field full width at 44 px; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; "Registrar e pedir outro" moves to an `outline` button under the title; the unit `Select` is full width under the number; the product picker opens as a bottom sheet (6.12).

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, `QuantityInput` (decimal mode, with the units), `ProductCombobox`, `NameInput`, `Collapsible`, `DateInput`, `Textarea`, `LabeledValue` (the locked parts), `Alert`, `FormActions`, `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Item ou serviço | `Input`, text, max 200 characters (trimmed, no control characters), `autocomplete="off"` | yes | empty; autofocus (new) | "Informe o item ou o serviço." · "Use no máximo 200 caracteres." | `item` |
| Quantidade | decimal field: decimal comma, up to 3 places, no minus sign, `inputMode="decimal"`; pasting "2.5" or "2,5" is read as 2,5. The form keeps the decimal string the API takes (`"2.5"`), built with string math, never a float | yes | empty | "Informe uma quantidade maior que zero." (empty or 0) · "Use no máximo 3 casas decimais." (a fourth is refused with its message, never cut) | `quantity` |
| Unidade (the suffix of "Quantidade") | `Select` of the 22 units, in this order (AC-4): Unidade, Peça, Par, Jogo, Caixa, Pacote, Fardo, Saco, Rolo, Barra, Lata, Galão, Balde, Metro, m², m³, Litro, Quilo, Tonelada, Hora, Diária, Serviço. Type-ahead works ("sa" finds Saco). Its accessible name is "Unidade". A plain list because the order is the user's own and the words are short | yes | empty (a conscious choice: a silent "Unidade" would hide a wrong request) | "Escolha a unidade." | `unit` (`unit`, `piece`, `pair`, `set`, `box`, `pack`, `bale`, `bag`, `roll`, `bar`, `can`, `gallon`, `bucket`, `meter`, `square_meter`, `cubic_meter`, `liter`, `kilogram`, `ton`, `hour`, `day`, `service`) |
| Produto do estoque (opcional) | `ProductCombobox` (6.12); a product of the grain category is shown disabled with "É grão: use a compra de grão."; the clear button "Limpar produto" | no | empty | from the API: `product_is_grain` | `product_id` (`null` clears it) |
| Solicitado por | `NameInput` (suggestions from `GET /purchase-requests/person-names?search=`, so the same person is typed the same way) | yes | the logged member's name (`GET /me`); editable | "Informe quem pediu." | `requested_by` |
| Data do pedido | `DateInput`, inside "Mais detalhes (opcional)" on the new form | no | today in Brasília time | "Data inválida. Use dd/mm/aaaa." · "A data do pedido não pode ser futura." | `requested_on` |
| Observações (opcional) | `Textarea`, 2 rows, no limit shown (10.000 at most) | no | empty | "Use no máximo 10.000 caracteres." | `notes` (`null` clears it) |

**Rules the screen follows (the API enforces them):**

- **The stock product fills the item.** When the person picks a product, "Item ou serviço" receives the product's name **if it is empty or still holds the name of the product chosen before**; text the person typed himself is kept. A polite status says "Item preenchido com o nome do produto." The item can be changed afterwards. Clearing the product changes nothing in the item.
- **What the product means.** A request with a stock product is **suggested** to the office as an input purchase when it records the expense (the stock and the average cost are updated); without a product the suggestion is a payable. Either kind stays valid for any request (`expense-from-request.md`), so the product is a hint, not a rule. The line under the field says so ("O financeiro sugere lançá-lo no estoque quando comprar.") and it is the only place the form talks about it. The unit of the request is how it was asked ("2 galões"); the stock keeps liters, and the clerk types the liters when the expense is recorded.
- **A grain product is never a request.** The picker disables it, and the API's `product_is_grain` (AC-3) shows its message under the field if it gets through.
- **The date sent.** `requested_on` goes in the request only when the person opened "Mais detalhes" and changed the date; otherwise the API uses today in Brasília (AC-1). In edit mode it is sent only when it changed.
- **The number is never typed** and cannot be changed: it is given by the system, one sequence per company and year.
- **"Solicitado por" is a typed name**, not a link to a member (Pending 1 of the module): the field is prefilled with the member's name because most people ask for themselves, and a clerk typing for the farm manager overwrites it.

**Edit mode:**

- **While a store is chosen** (Aguardando aprovação, Aprovado) or **after the purchase** (Comprado), "Item ou serviço", "Quantidade", the unit, and "Produto do estoque" are shown as `LabeledValue`s with the reason under them: "A loja já foi escolhida. Desfaça a escolha no pedido para mudar o item e a quantidade." / "O pedido já foi comprado. Desfaça a compra no pedido para mudar o item e a quantidade." (the API's `purchase_request_choice_made` and `purchase_request_bought`). The quotes' totals follow the quantity, so the form tells it in Em cotação: "Os totais das cotações acompanham a quantidade." under the field.
- **Always editable** in any status but Cancelado: "Solicitado por", "Data do pedido", "Observações".
- **"A compra"** (only when Comprado): "Data da compra" (`DateInput`, "A data da compra não pode ser futura.", `bought_on`) and "Quem comprou" (`NameInput`, "Informe quem comprou.", `bought_by`). The store, the value, and the reason are not here: a wrong store is fixed by undoing the purchase.
- **Cancelado:** the whole page is read-only: `LabeledValue`s, an `Alert` (info) "O pedido está cancelado e não pode mais mudar.", and only an `outline` "Voltar".
- **Without `purchase_request:update`** the page is the read-only mode of 6.3.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar pedido (submit; Enter, not inside the notes) | on 201: toast "Pedido 012/2026 registrado." (the number the API gave), goes to the request's page, where the buyer sees "Adicionar cotação" and the employee sees the number and the situation | `POST /purchase-requests` with `item`, `quantity` (a decimal string), `unit`, `requested_by`, and, when they have a value, `product_id`, `notes`, `requested_on` (`procurement_purchase_request_register`) |
| Registrar e pedir outro (new only) | registers, shows the toast, keeps "Solicitado por", clears the rest (the date goes back to today and "Mais detalhes" closes), and puts the focus on "Item ou serviço" | `POST /purchase-requests` |
| Salvar (edit) | sends only what changed, with the request's `version`; toast "Alterações salvas."; back to the request | `PATCH /purchase-requests/{id}` with only the changed fields among `item`, `product_id`, `quantity`, `unit`, `requested_by`, `requested_on`, `notes`, `bought_on`, `bought_by`, and `version` (`procurement_purchase_request_update`); nothing changed writes nothing, and the page just goes back |
| Cancelar | back to the list (new) or to the request (edit); with unsaved changes, asks "Descartar as alterações?" (6.3) | none |
| Open the edit page | loads the request; the product's name for the trigger | `GET /purchase-requests/{id}` (`procurement_purchase_request_get`), `GET /products/{id}` |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks shaped like the sections |
| Submitting | "Registrando…" or "Salvando…" with `Spinner` on the button; the form disabled (`fieldset`) |
| 422 `invalid` | the API's message under the field in `field` (`item`, `quantity`, `unit`, `requested_by`, `requested_on`, `notes`, `bought_on`, `bought_by`); a field not in the form goes to an `Alert` at the top |
| 422 `product_is_grain` | under "Produto do estoque": the API's message ("Um pedido de compra não leva grão: a compra de grão do produtor é registrada em Compras.") and the picker is read again |
| 404 `not_found` on register or update (the product was removed) | the API sends no `field`: an `Alert` destructive at the top with the API's message; the product picker is read again and clears the removed option |
| 422 `purchase_request_choice_made`, `purchase_request_bought`, `purchase_request_canceled`, `purchase_request_not_bought` (edit; the request changed while the page was open) | `Alert` destructive at the top with the API's message and the link "Ver o pedido"; the typed changes stay until the person leaves |
| 409 `conflict` (the request changed since `version`) | `Alert` destructive with the API's message and "Atualizar", which reads the request again; the sentence "Ao atualizar, o que você digitou se perde." follows the message |
| Not found (edit) | the not-found state (6.7), "Voltar para pedidos de compra" |
| Read-only (edit without `purchase_request:update`, or Cancelado) | as described above |
| A product picker without permission | the field is replaced by "Você não tem permissão para ver os produtos."; the form is still valid (the field is optional) |
| No permission | `ForbiddenState` |
| Lost answer on a register (no response, a timeout, a 5xx) | `Alert` destructive at the top of the form, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the form, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver pedidos de compra", in another tab (only with `purchase_request:read`), and the button "Registrar outro"; what was typed stays |
| Network failure (edit) | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/purchase-requests`.
- "Registrar outro" after "Registrar e pedir outro" clears the form for another; otherwise it goes to the request's page.
- After a lost answer or an earlier record the requests are read again.

## Responsive

360 px as described under Layout. The decimal field has `inputMode="decimal"`; "Mais detalhes" is 44 px high; the unit `Select` opens its list under the field (22 short options, it needs no search sheet; the list scrolls).

## Accessibility

- Every field has a visible label; the example under "Item ou serviço" and the line under "Produto do estoque" are tied by `aria-describedby`; "Mais detalhes (opcional)" is a button that announces whether it is expanded.
- The number field and the unit are one group: the unit's accessible name is "Unidade" and the group is named by the "Quantidade" label.
- When the product fills the item, focus stays where it is and the polite status says it.
- After "Registrar e pedir outro" focus lands on "Item ou serviço" and a polite status says "Pedido 013/2026 registrado. Formulário limpo."
- The locked fields of the edit page are `LabeledValue`s, not disabled inputs; the reason is plain text.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (the number, the date, Aguardando) | the toast and the redirect; the date default |
| AC-2 (the validation messages of the item, quantity, who asked, date, unit) | Fields |
| AC-3 (the stock product fills the item; grain is refused) | the fill rule; the disabled option; `product_is_grain` |
| AC-4 (the 22 units, in order) | the unit `Select` |
| AC-12 (who asked, the notes, the purchase date, and who bought can still be fixed; the item, quantity, and quotes cannot once a store is chosen) | Edit mode |
| AC-16 (the suggestions of who asked and who bought) | `NameInput` |
| AC-17 (a member with only `create` and `read` registers and sees requests without prices) | nothing on this page needs `quote:read` |

## Open points

- **Whether the item is filled when it already has text** is the screen's convenience, not a rule of the module: AC-3 says the item is filled with the product's name and can be changed. If the user wants the product to always replace the item, it is one condition less.
- The 22 units are in a `Select`, above the 7 options of 5.1, for the reasons in Fields. A combobox with search is the alternative if the list grows (a unit is only ever added).
