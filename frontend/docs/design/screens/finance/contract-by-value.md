# Contrato por valor (#149, slices 3, 7, 8, 9)

**Company kinds:** both; a farm has sale contracts only and "Preço fixo" only · **Permissions:** those of each screen today.
Spec: `docs/product/features/contract-by-value.md`. Rules: `backend/crates/finance/docs/contracts.md` ("By value"). This file extends `contract-form.md`, `contract.md`, `contracts.md`, `contracts-totals.md`, `purchase-form.md`, `sale.md`, `contract-print.md`, and `harvest-position-farm.md`, and wins for a contract with `quantity: null`. A contract by quantity doesn't change (AC-2). The charge of the difference (slice 10) is not designed.

**Two rules everywhere:** money by value is never turned into an estimate of sacas; and a contract by value never shows "A fixar", "Fixações", "Ligações", coverage, or margin, also at the lousa.

Figures: `agreed_value`, `delivered_value`, `missing_value` (cents); `delivered`, `unpriced_delivered` (grams). Over = `delivered_value − agreed_value` when positive. A contract is by value when `agreed_value` isn't `null` (`quantity`, `missing`, and `uncovered` are `null` then).

**The switch:** on since slice 9. The API has no field that says contracts by value are open, only the 422 `contract_by_value_unavailable`, so the screens use the constant `CONTRACTS_BY_VALUE_OFFERED` (`src/features/finance/lib/contracts-by-value.ts`), `true`, changed with the backend's `CONTRACTS_BY_VALUE_OPEN`. With `false`, the form doesn't draw "O contrato é por", and a contract by value opens for reading only. The page, the list, and the figures always follow the contract.

## 1. Form (`/comercial/contratos/novo`, `/{id}/editar`)

In the step "Quantidade e preço" (and in the same place of the one-page edit):

```
| O contrato é por                                  |
| (•) Quantidade de sacas   ( ) Valor em reais      |
| Valor do contrato                                 |
| [ R$ 100.000,00 ]                                 |
| Preço de cada carga                               |
| ( ) Lousa do dia   O preço da lousa no dia da     |
|                    carga.                         |
| ( ) Preço fixo     O mesmo preço em todas.        |
| Adicional por saca            (with Lousa do dia) |
| [ R$ 0,00 ] por saca                              |
| Preço por saca                (with Preço fixo)   |
| [ R$ 118,00 ] por saca                            |
```

| Label | Type | Required | Default | Message | API |
|---|---|---|---|---|---|
| O contrato é por | `RadioGroup`: "Quantidade de sacas", "Valor em reais" | yes | Quantidade de sacas | — | which of `quantity`, `agreed_value` is sent |
| Valor do contrato | `MoneyInput` | by value | empty | "Informe o valor do contrato." · "Informe um valor maior que zero." · `contract_quantity_below_used`: "O valor não pode ficar abaixo do que já foi entregue." | `agreed_value` |
| Preço de cada carga | `RadioGroup` | by value | none | "Escolha o preço de cada carga." | "Preço fixo": `pricing=fixed`; "Lousa do dia": `to_be_fixed` (compra), `board_price` (venda) |
| Adicional por saca | `MoneyInput`, zero allowed | lousa | R$ 0,00 | "Informe o adicional. Use R$ 0,00 se não houver." | `premium` |
| Preço por saca | `MoneyInput` | fixo | empty | as today | `price_per_sack` |

- By value, "Preço" ("Preço fixo / A fixar") and "Quantidade" are not drawn. Switching keeps what was typed and sends only the visible fields.
- **Farm:** no radio for the price: the line "Preço de cada carga: preço fixo." and "Preço por saca". "O contrato é por" stays.
- "Por fixação" is not drawn by value (AC-7); one already chosen is cleared, with the notice of `contract-form.md`. "Troca por insumos" is not drawn by value (a chosen troca is cleared, with the polite notice "A troca precisa de contrato por quantidade."). "Outros compradores" needs "Preço fixo", as today; at the lousa: "Contrato pela lousa do dia ainda não aceita mais de um comprador."
- Polite notices of the fields that appear: "Campos do contrato por valor mostrados", "Campos do contrato por quantidade mostrados", "Campo do preço por saca mostrado", and "Campo do adicional mostrado".
- Commission "Por saca" and "Percentual" as today; "Valor fixo" as today.
- **Sentence of the payment** (lousa; "mais {a} por saca" left out when zero): "Cada compra usa a lousa do dia mais {a} por saca e é paga {prazo}." / "Cada venda usa a lousa do dia mais {a} por saca e é cobrada {prazo}." Fixed price: the sentences of today.
- **Locked after the first load** (`contract_in_use`): "O contrato é por", the price, the adicional: "Já há cargas neste contrato." The value stays editable, with the helper "Pelo menos R$ {entregue}: é o que já foi entregue."
- 422 `contract_by_value_unavailable` (switch off): `Alert` at the top with the API's message.

## 2. The contract's page

Header description: "{produto} · {safra} · R$ 100.000,00". "O contrato": "O contrato é por: Valor em reais", "Valor do contrato", "Preço de cada carga" ("Preço fixo: R$ 118,00 por saca" or "Lousa do dia" plus " + R$ 2,00 por saca").

```
| Andamento                                         |
|   Entregue         R$ 36.000,00 (300,00 sc) [bar] |
|   Falta entregar   R$ 64.000,00                   |
|   150,00 sc sem preço                             |
```

| Line | When |
|---|---|
| "Entregue" `R$ … (… sc)`, `Progress` to 100% at most | always; the sacas are `delivered − unpriced_delivered` |
| "Falta entregar" `missing_value` | open and not over |
| "Acima do contrato: R$ 2.000,00" (badge `warning`, `TriangleAlert`) | over |
| "{x} sc sem preço" and "Entra no valor quando tiver preço." | `unpriced_delivered` above 0 |
| "Faltaram R$ 64.000,00" | closed with `missing_value` above 0 |

- Primary button, open: purchase "Registrar compra" (both price modes); sale: none of its own (sales follow the stock). Never "Registrar fixação" or "Ligar a contrato".
- Sections "Fixações", "Ligações" and "Coberto" are not drawn. "Entregas" has the columns of today with "Valor".
- **Encerrar:** the confirmation of `contract.md`, adding before the buttons "Faltam R$ 64.000,00. O contrato fecha sem cobrar essa diferença." (only when something is missing). "Cancelar" has the initial focus.
- A broker's fixed commission shows "por saca: —".

## 3. List and pickers

- "Preço": "R$ 118,00 / sc" or "Lousa do dia" ("+ R$ 2,00 / sc").
- "Entregue": "R$ 36.000,00 de R$ 100.000,00", `Progress`, then "150,00 sc sem preço" or "Acima do contrato" when they apply. Phone: the same lines, labeled "Entregue".
- "Cobertura" and "Margem bruta": "—", hidden text "não se aplica a contrato por valor".
- `ContractSelect` (compra, venda, sale split): second line "Por valor · falta R$ 64.000,00 · Lousa do dia" (or the fixed price); over: "Por valor · acima do contrato". Never blocked for being over.
- The link dialog does not offer contracts by value. The fixation dialog is never reached.

## 4. Compra and venda

- **Compra** (`/comercial/compras/nova`) with such a contract: under "Contrato", "Falta entregar R$ 64.000,00" (over: "Acima do contrato: R$ 2.000,00") and "Preço do contrato: Lousa do dia + R$ 2,00 / sc.". With quantity and price known: "Esta carga: R$ 37.500,00. Depois dela, falta R$ 26.500,00." or "Esta carga passa R$ 2.000,00 do contrato. Ela entra inteira." Not a confirmation. Without a lousa, the message and the "Definir depois" path of today.
- **Venda** (page and allocations): the price column shows the price used, with "Lousa do dia" under it, and "De onde vem o preço" says "adicional do contrato". The contract reads "(por valor, lousa do dia)" or "(por valor, R$ 118,00 / sc)". "Definir comprador e preço" with such a contract: "Preço do contrato: Lousa do dia + R$ 2,00 / sc." Waiting for a lousa: "Sem preço: falta a lousa do dia da saída, ou o mês da saída ou do vencimento está fechado. O preço entra sozinho quando a lousa for cadastrada ou o mês for reaberto.", and in "De onde vem o preço": "Sem preço: falta a lousa do dia da saída ou o mês está fechado" (the API doesn't say which one holds the load). `contract_pricing = board_price` is never written as "A fixar". The "over contract" badge stays.

## 5. Totals panel (slice 8)

Contracts by value add 0 to every saca figure; what is left of contracts by value is in no saca figure. Under each side's figures, when above zero: "Mais R$ 64.000,00 em 1 contrato por valor" ("… em {n} contratos por valor"), from the side's `by_value` (`contracts`, `value`), beside what is left to deliver or receive. It counts only open contracts with something left. A safra with only such contracts shows that line with the sacas at zero, never "Nenhum contrato aberto.". The situation adds "Sem contar contratos por valor." when there is any.

## 6. Farm's position (slice 8)

`harvest-position-farm.md` keeps its six cards. The figures come from each contract's `agreed_value`, `missing_value`, `delivered`, and `unpriced_delivered`; the count under "Vendido em contrato" is of every sale contract, in either mode.

| Card | With contracts by value |
|---|---|
| Vendido em contrato | sum of `quantity` plus, for each contract by value, its `delivered`; under the note, "Mais R$ 64.000,00 em 1 contrato por valor" (open ones, `missing_value`) |
| A vender | as today over that sum; note adds "A vender desconta só o que já foi entregue nos contratos por valor." while there is an open one |
| Entregue | includes their `delivered` |
| A entregar | contracts by value are left out |
| Fixado | their `delivered` priced (`delivered − unpriced_delivered`) |

Table: "Quantidade" shows the value "R$ 100.000,00" with "por valor" under it; "A entregar" shows "R$ 64.000,00"; "Fixado" shows the badge "Fixo". "Encerrado sem entregar" counts only contracts by quantity; a closed one by value adds "Encerrado sem entregar em contratos por valor: R$ 64.000,00".

### 6.1 Harvest closing of a grain merchant (AC-8)

"Fechar safra" (`harvest-closing-form.md`), in the coverage of each grain: under "A entregar em contratos de venda" and "A receber em contratos de compra", the line of section 5, "Mais R$ 64.000,00 em 1 contrato por valor", from `to_deliver_by_value` and `to_receive_by_value`; with any of the two, "Sem contar contratos por valor." after the coverage. A kept closing doesn't have these figures: under the coverage it always says "Contratos por valor não entram nestas sacas. O que falta neles hoje está em Contratos."

An answer of `GET /harvest-closings/preview` without the two fields draws no line.

## 7. Printing (slice 3)

In the issue of a contract by value, when the template uses a quantity: `Alert` `warning` above "Emitir": "Este contrato é por valor. A quantidade de sacas vai sair como «—»." Issuing stays allowed. It is a page, not a dialog, so the focus starts as in `../printable_forms/document-issue.md`, which has the details.

## States and accessibility

Loading, empty, error, no permission, and 409 are those of each screen (`contract.md`, "conflict" with "Atualizar"). `Progress` has the text "Entregue R$ 36.000,00 de R$ 100.000,00". The radios are real, in `fieldset`s with legends; fields that appear are announced politely; over and sem preço are words, never color alone. 360 px: one column, nothing cut.

## Acceptance criteria

AC-1, AC-3, AC-3a, AC-7, AC-7a, AC-11, AC-19 section 1 · AC-4, AC-5, AC-6, AC-17 sections 2, 3 · AC-3c section 4 · AC-8 sections 5, 6, 6.1 · AC-10 sections 2, 3 · AC-12 section 2 · AC-16 section 7.

## Gaps and choices

| # | Point | Designed with |
|---|---|---|
| 1 | Solved in slice 6: the contract's answers carry `agreed_value`, `delivered_value`, `missing_value` | the bodies of `POST` and `PATCH` take `agreed_value`, in the OpenAPI spec since the switch is on |
| 2 | Solved in slice 6: `by_value` (`contracts`, `value`) in each open side of the totals; `to_deliver_by_value` and `to_receive_by_value` in the harvest position | an open contract by value already complete is in neither |
| 3 | Solved in slice 6: `uses_quantity` in the print templates | section 7 |
| 4 | Farm: how delivered sacas of a contract by value count in "Vendido em contrato" (AC-8 says they count) | section 6; confirm "Fixado" counts the priced ones |
| 5 | A closed contract by value in the farm's closed rest | a second line in reais |
