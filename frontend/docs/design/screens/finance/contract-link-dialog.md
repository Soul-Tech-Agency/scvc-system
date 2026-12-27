# Ligar contratos

**Route:** none of its own: a `Dialog` opened from the contract's page (`contract.md`, header, "Ligações", and the row menu of a link) and from the contracts list (`contracts.md`, row menu), to create a link or to change the quantity of one · **Layout:** App · **Users:** the grain buyer, the owner or manager · **Permission:** owner or `contract_link:create` (create), `contract_link:update` (change the quantity); choosing the other contract needs `contract:read` · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/contracts.md` (ContractLink, Contract, Fixation, and ContractLink usecases), `docs/product/features/contract-payment-modalities.md` (AC-12 to AC-16). Contract: `src/infra/http/contract_link.rs` (`finance_contract_link_register`, `finance_contract_link_update`, `finance_contract_link_remove`). Patterns: `design-system.md` 6.4, 6.5, 6.12 (`ContractSelect`), 7.1, 7.2, 9.

## Purpose

Say which purchase contract covers which sale contract, and for how much: "os 500 sacas do Produtor A são para a venda à Empresa B". The link is for planning and for the margin only. It never moves stock, never allocates a purchase or a sale, and never makes or changes a conta (AC-16), and the dialog says so before the person confirms.

A sale contract can be linked to several purchase contracts, and a purchase contract to several sale contracts, each link with its own quantity. The dialog opens from either side: from a sale contract it offers purchase contracts, and the other way around.

## Layout

Create, opened from a sale contract:

```
+--------------------------------------------------------------+
| Ligar a contrato de compra                              [x]  |
| Contrato de venda 004/2026 com Empresa B · Soja 2025/26      |
| Livre neste contrato: 9.500,00 sc de 10.000,00 sc.           |
|                                                              |
| Contrato de compra                                           |
| [ 011/2026 · Produtor A · Soja 2025/26 · R$ 60,00 / sc   v ] |
| Livre no contrato de compra: 500,00 sc.                      |
|                                                              |
| Quantidade ligada                                            |
| [ 500,00 ] [ sc v ]                          Usar o máximo   |
|                                                              |
| (i) Margem bruta prevista: R$ 5,00 por saca, R$ 2.500,00    |
|     no total.                                                |
|     Diferença entre o preço de venda e o preço médio de      |
|     compra. Não desconta frete, secagem, impostos,           |
|     comissões nem o custo do prazo de pagamento.             |
|     A ligação é só de planejamento: não muda estoque,        |
|     compras, vendas nem contas.                              |
|                                                              |
|                         [ Cancelar ] [ Ligar contratos ]     |
+--------------------------------------------------------------+
```

Change the quantity (opened from a link's menu): the title is "Alterar a quantidade da ligação"; the contract field is replaced by two `LabeledValue`s ("Contrato de venda: 004/2026 · Empresa B", "Contrato de compra: 011/2026 · Produtor A"; without a number, the partner's name alone, `contract.md`, "How a contract is named"); the button is "Salvar".

`sm:max-w-lg`. Below 640 px it is full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4).

## Components

`Dialog`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `ContractSelect`, `QuantityInput`, `LabeledValue`, `Button` (`link`: "Usar o máximo"), `Alert`, `Spinner`.

The dialog takes the contract it was opened from (its id, `kind`, `number`, `partner_name`, `product_name`, `harvest_name`, `quantity`, `uncovered`, `pricing`, and `price_per_sack`) and, in edit mode, the link (its id, `quantity`, and the other contract's `partner_name`, `uncovered`, and `price_per_sack`, all in the link's response). The candidates come from `GET /contracts?kind=&product_id=&harvest_id=&status=open`, whose items carry `uncovered`, `pricing`, and `price_per_sack`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Contrato de compra (from a sale contract) or Contrato de venda (from a purchase contract) | `ContractSelect` (6.12) of the **other** kind: open contracts of the same product and the same harvest, with something still free (`uncovered` above zero), leaving out those already linked to this one. The list is short, so the combobox filters on the screen by the partner's name or by the contract's number | yes (create) | the only candidate, when there is one; else empty | "Escolha o contrato." · from the API: `contracts_not_linkable` ("Só é possível ligar contratos abertos do mesmo produto e da mesma safra.") | `purchase_contract_id` or `sale_contract_id` |
| Quantidade ligada | `QuantityInput`, `sc` by default (7.2) | yes | the smaller of what is free here and what is free in the other contract | "Informe a quantidade." · "A quantidade deve ser maior que zero." · "Use até 2 casas decimais." · "Passa do que este contrato ainda tem livre: {x} sc." · "Passa do que o outro contrato ainda tem livre: {x} sc." · from the API: `link_exceeds_contract` ("A quantidade ligada passa do que o contrato ainda tem livre.") | `quantity` (grams) |

- **What is free** is `uncovered` of each contract; in edit mode the limit includes the link's own current quantity (changing 500 to 700 needs 200 free, not 700).
- **Under the contract field,** once one is chosen: "Livre no contrato de compra: 500,00 sc."
- **"Usar o máximo"** fills the quantity with the smaller limit. Autofocus: the contract field, or the quantity when the contract came with the dialog or there is one candidate. The filled quantity is selected, on the first click or tap too, so what is typed replaces it.
- **The margin line** (an `Alert`, info, `role="status"`): when both contracts have a **fixed price**, "Margem bruta prevista: {venda − compra} por saca, {valor} no total." with the total computed as `valueOf(quantity, difference)` (7.1; a negative result shows the minus sign and `text-destructive`). While the quantity is empty or zero the line has no total: "Margem bruta prevista: R$ 5,00 por saca." With a price a fixar on either side: "A margem aparece quando os dois lados tiverem preço." The line is a preview; the contract's page shows the API's margin (AC-12, AC-15).
- **The help** under the margin line, always shown: "Diferença entre o preço de venda e o preço médio de compra. Não desconta frete, secagem, impostos, comissões nem o custo do prazo de pagamento."
- **The reminder** that follows is always shown: "A ligação é só de planejamento: não muda estoque, compras, vendas nem contas." (AC-16).
- **No candidate:** the field shows "Nenhum contrato aberto de {produto} na safra {safra} com quantidade livre." (when the product's or the safra's name is not known, "deste produto" or "nesta safra" takes its place: "Nenhum contrato aberto deste produto na safra Soja 2025/26 com quantidade livre.") with, for a member who may create contracts, the link "Cadastrar contrato" (opens `/comercial/contratos/novo?tipo=…&produto=…&safra=…` in the same tab, as the pickers do), and the confirm button stays disabled.

## Actions

| Action | What it does | Call |
|---|---|---|
| Ligar contratos (submit) | on 201 the dialog closes, a toast says "Contratos ligados.", and the contract's figures (covered, uncovered, margin) and its links are read again | `POST /contract-links` with `sale_contract_id`, `purchase_contract_id`, `quantity` (grams) (`finance_contract_link_register`) |
| Salvar (edit) | on 200 the dialog closes, toast "Alterações salvas.", the figures are read again | `PATCH /contract-links/{id}` with `quantity` only; any other field is a 400 (`finance_contract_link_update`) |
| Cancelar, `X`, Esc | closes with no question | none |
| Remover a ligação | the confirmation in `contract.md` | `DELETE /contract-links/{id}` (`finance_contract_link_remove`; the answer is the link without names) |

## States and texts

| State | What the user sees |
|---|---|
| Loading the candidates | the field shows 3 skeleton options |
| Ready | as in the layout |
| Submitting | "Ligando…" (or "Salvando…") with `Spinner`; the fields and both buttons disabled; the dialog does not close until the API answers |
| 422 `link_exceeds_contract` | under "Quantidade ligada": the API's message and "Livre: {x} sc."; the candidates are fetched again |
| 422 `contracts_not_linkable` | `Alert` destructive in the dialog: the API's message ("Só é possível ligar contratos abertos do mesmo produto e da mesma safra.") and the button "Atualizar", which fetches the candidates again |
| 409 `contract_link_exists` (the pair is already linked) | `Alert` destructive: the API's message ("Esses contratos já estão ligados. Altere a quantidade da ligação.") with the button "Ver ligações", which closes the dialog and scrolls to the table |
| 409 `conflict` (a contract changed at the same time) | `Alert` destructive: the API's message and "Atualizar", which fetches the candidates again; the typed values stay |
| 422 `invalid` | the API's message under the field in `field` |
| 404 `not_found` | the contract was removed: `Alert` destructive with the API's message and "Atualizar" |
| A picker without permission | the field says "Você não tem permissão para ver os contratos."; the button stays disabled |
| Network failure | `Alert` destructive "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the dialog closes and the toast of the action |

## Responsive

360 px: a full-width dialog; fields at 44 px; the contract picker opens as a bottom sheet (6.12); the footer stacked with the confirm on top.

## Accessibility

- `role="dialog"` with the title as its name and the contract's line as its description; the margin line is `role="status"`.
- "Livre…" lines are tied to their field by `aria-describedby`; "Usar o máximo" is named "Usar o máximo: 500,00 sc".
- Focus returns to the button or menu item that opened the dialog.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-12 (a link of 500 sacas gives covered 500, uncovered 9.500, margin R$ 5,00 per saca and R$ 2.500,00; the purchase contract has nothing left without destination) | the preview line here and the figures in `contract.md` after the toast |
| AC-13 (another link of 1 saca on a fully linked purchase contract is `link_exceeds_contract`) | the limits of "Quantidade ligada", and the API's refusal under it |
| AC-14 (contracts of different products or harvests are `contracts_not_linkable`) | the candidates are only the same product and harvest; the refusal as an `Alert` |
| AC-15 (a margin with a side a fixar is partial or absent) | the preview line says the margin waits for the price |
| AC-16 (a link changes no stock, purchase, sale, or conta) | the reminder in the dialog |

Story: "As an owner, I want to link purchase contracts to sale contracts, so that I see how much of each sale is covered, what is still uncovered, and the margin per saca and in total."

## Open points

- The candidates' free quantity is the contract's `uncovered`. `effective_price` (Q42) is now in the response, but the preview still shows a margin only when both prices are fixed: the API's margin has partial-price rules the screen does not repeat, and the contract's page shows the API's figure.
- A closed contract takes no new link (`contract_closed`, 422), so the dialog is never offered on one.
