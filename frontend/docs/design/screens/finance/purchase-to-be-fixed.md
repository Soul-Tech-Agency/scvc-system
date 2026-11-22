# Purchase contracts a fixar (contratos de compra a fixar)

## Purpose, users, route

- **Purpose:** a grain merchant buys from a producer under a contract a fixar: each delivery is registered without a price and the grain becomes the company's at once; the producer fixes the price of part of the delivered grain at a time, each fixation at the lousa of the moment plus the contract's adicional, with its own payable. The screens show what each contract has delivered, fixed, and still to fix, list the contracts past their fixation deadline, register and undo fixations, register a delivery, and close a contract.
- **Users:** the grain buyer and the owner (fixations, price exposure), the office clerk (deliveries), the financial clerk (the payables). Desktop first; every screen works at 360 px.
- **Feature:** `docs/product/features/purchase-to-be-fixed.md` (#29), decisions F1–F15 and G1–G4 (`docs/delivery/decisions.md`, 2026-11-22). Rules: `backend/crates/finance/CLAUDE.md` (Contract, Fixation, Purchase, usecases) and `docs/stock-and-pricing.md` (Registering a purchase, Items, Later, Titles, Examples).
- **Scope:** only what #29 adds. The contract register and edit form, sale contracts, fixations of sale contracts, and contract links (#10) have no screen spec yet (Q54): this spec defines the purchase-contract columns, figures, and actions so the #10 screens take them as they are.
- **Company kinds:** `Farm` and `GrainMerchant`.
- **Routes** (assumed, A2): list `/financeiro/contratos` (`?tipo=compra`; overdue view `?prazo_vencido=1`), detail `/financeiro/contratos/[id]`, fixation dialog on the detail (`?fixar=1` opens it, so a link from the overdue list lands on it). Menu: Financeiro > Contratos, owner or `contract:read`.
- **API:** none of the contract or fixation endpoints is in `openapi.json` yet (Q55). Assumed, from the finance doc:
  - `GET /contracts?kind=purchase&partner_id&product_id&harvest_id&payment_modality&closed&fixation_overdue&page&per_page`; `GET /contracts/{id}`; `POST /contracts/{id}/close`.
  - `ContractData` for a purchase contract: `id`, `kind`, `partner_id`, `product_id`, `harvest_id`, `quantity` (g), `pricing` (`to_be_fixed`), `purchase_fixation_rule` (`partial_fixations` / `per_purchase`), `premium` (cents/sc), `payment_modality`, `payment_term_days`, `payment_due_on`, `delivery_from`, `delivery_until`, `fixation_deadline`, `establishment_id` (#28), `notes`, `closed_at`, and the computed `delivered`, `fixed`, `to_fix` (g), `average_fixed_price` (cents/sc, null with no fixation), `fixation_overdue`.
  - `GET /fixations?contract_id`; `POST /fixations { contract_id, quantity, fixed_on, board_price_id?, installments?, establishment_id? }`; `DELETE /fixations/{id}`.
  - `FixationData`: `id`, `contract_id`, `quantity`, `fixed_on`, `board_price_id`, `board_price`, `premium`, `price_per_sack`, `value`, `establishment_id`, and its payable's `title_id` and whether it has a settlement (Q56).
  - Deliveries: `GET /purchases?contract_id` (filter missing, Q56), `POST /purchases` with `contract_id` (missing from `RegisterPurchaseBody`, Q56); `PurchaseItemData.fixation_id` (missing, Q56).
  - Helpers: `GET /board-prices?product_id&in_effect_at`, `GET /board-prices?product_id&from&to`, `GET /partners/{id}` establishments (#28).

## Labels (add to `lib/finance-labels.ts`)

| Value | Label | Badge | Icon |
|---|---|---|---|
| contract kind `purchase` / `sale` | Compra / Venda | outline | `ArrowDownLeft` / `ArrowUpRight` |
| pricing `to_be_fixed` / `fixed` | A fixar / Preço fixo | text | |
| rule `partial_fixations` | (no label: the normal case) | | |
| rule `per_purchase` | Fixação por compra (contrato antigo) | outline | `History` |
| open / `closed_at` set | Aberto / Encerrado | secondary / muted | `CircleDot` / `Lock` |
| `fixation_overdue: true` | Prazo vencido | destructive | `AlertTriangle` |
| payment modality `term` / `on_fixation` / `on_delivery` | A prazo / Por fixação / Sobre rodas | text | |
| purchase `pending` with `contract_id` (a delivery a fixar) | A fixar (replaces "Pendente") | warning | `Hourglass` |

A `pending` purchase with a contract is always a delivery of a `partial_fixations` contract: under any other contract a purchase is priced when registered. The badge "A fixar" says why it has no price.

## The contract's figures

One component, `ContractFigures`, used in the detail header and (compact) in the list and the fixation dialog. All quantities in sacas first, kg muted below (finance README).

| Figure | Label (provisional) | Source | Notes |
|---|---|---|---|
| quantity | Contratado | `quantity` | |
| delivered | Entregue | `delivered` | help: "Entregas registradas no contrato, sem as canceladas." |
| fixed | Fixado | `fixed` | |
| to fix | A fixar | `to_fix` | the main number: `text-2xl`, `warning` text tone when above 0 and the deadline passed |
| to deliver | Falta entregar | `quantity` − `delivered`, display only; hidden when 0 or negative | |
| average price | Preço médio fixado | `average_fixed_price` | "R$ 121,00/sc"; `–` with "Nenhuma fixação ainda" when null; help: "Média dos preços das fixações, pela quantidade." |
| fixed value | Valor fixado | sum of the fixations' `value` (all of them, from `GET /fixations?contract_id`, never paged) | |
| deadline | Prazo para fixar | `fixation_deadline` | `dd/MM/yyyy`; with `fixation_overdue`, the badge "Prazo vencido" next to it |
| adicional | Adicional | `premium` | "R$ 1,00/sc" |

```
Contrato de compra · Ana Pereira                          [Aberto] [Prazo vencido]
Soja · Soja 2025/26 · Por fixação, no dia · Prazo para fixar 31/03/2026
+--------------+--------------+--------------+------------------+-------------------+
| Contratado   | Entregue     | Fixado       | A fixar          | Preço médio fixado|
| 500,00 sc    | 400,00 sc    | 350,00 sc    | 50,00 sc         | R$ 121,00/sc      |
| 30.000 kg    | 24.000 kg    | 21.000 kg    | 3.000 kg         | Valor R$ 42.350,00|
+--------------+--------------+--------------+------------------+-------------------+
Falta entregar 100,00 sc · Adicional R$ 1,00/sc
```

Under the figures, when `fixation_overdue`: `Alert` warning (icon `AlertTriangle`): "O prazo para fixar terminou em {dd/MM/yyyy} e ainda há {a_fixar} a fixar. Fixe o restante pela lousa do dia." with the button "Registrar fixação" (prefilled with the whole `to_fix`).

## List `/financeiro/contratos?tipo=compra`

```
Contratos                                                     [+ Registrar contrato]
[Compra | Venda]
(!) 3 contratos de compra passaram do prazo para fixar.            [Ver contratos]
+-----------------------------------------------------------------------------------------+
| [Produtor v] [Produto v] [Safra v] [Situação: Abertos v] [ ] Só com prazo vencido [Limpar] |
+-----------------------------------------------------------------------------------------+
| Produtor      Produto · Safra       Contratado  Entregue   A fixar    Preço médio  Prazo        Situação     [..]|
| Ana Pereira   Soja · Soja 2025/26   500,00 sc   400,00 sc  50,00 sc   R$ 121,00/sc 31/03/2026   [Prazo vencido]  |
| João da Silva Milho · Milho 2026    1.000,00 sc 0 sc       0 sc       –            30/06/2026   [Aberto]         |
+-----------------------------------------------------------------------------------------+
```

- **Kind switch:** `Tabs` "Compra" / "Venda" bound to `kind` in the URL. Venda shows its own columns (#10, Q54).
- **Columns (purchase):** Produtor (link to the detail), Produto · Safra, Contratado, Entregue, A fixar (sacas, kg muted below; bold when above 0), Preço médio (`average_fixed_price`, `–` when null), Prazo (`fixation_deadline`; `–` for fixed-price and `per_purchase` contracts), Situação (badges: Aberto / Encerrado, plus "Prazo vencido"; a `per_purchase` contract adds its outline badge), row actions. Fixed-price purchase contracts show "Preço fixo R$ {preço}/sc" in Preço médio and `–` in A fixar.
- **Filters (URL):** `partner_id` (Produtor), `product_id`, `harvest_id`, `closed` ("Abertos" default, chip; "Encerrados"; "Todos"), `fixation_overdue` (`Switch` "Só com prazo vencido"; URL `prazo_vencido=1`).
- **Row actions:** "Ver contrato", "Registrar fixação" (open, `partial_fixations`, `to_fix` above 0, `fixation:create`), "Registrar entrega" (open, `purchase:create`; goes to the purchase form with the contract chosen), "Encerrar contrato" (open, `contract:update`).
- **`base`:** cards: producer, product · harvest, "A fixar {qtd}" `text-lg`, deadline, badges.
- **`md`:** Entregue and Preço médio hidden below `lg`.

### Overdue contracts (F5, AC-4)

- **Banner on the list:** shown when `GET /contracts?kind=purchase&fixation_overdue=true&per_page=1` has `meta.total` above 0 and the switch is off: `Alert` warning, "{n} contrato de compra passou do prazo para fixar." / "{n} contratos de compra passaram do prazo para fixar." with "Ver contratos" (turns the switch on). Hidden without `contract:read`.
- **The overdue view** (`prazo_vencido=1`): same table; the order is the API's; each row offers "Registrar fixação" as a visible `ghost` button (the one action that solves it), which opens the detail with the fixation dialog prefilled with the whole `to_fix`.
- Empty with the switch on: `Empty` icon `CheckCircle2`, "Nenhum contrato com prazo vencido", "Todos os contratos de compra a fixar estão dentro do prazo ou já foram fixados.", action "Ver todos os contratos" (turns it off).
- No job fixes anything: the screen never says the system will fix it.

## Detail `/financeiro/contratos/[id]`

Header (5.7): "Contrato de compra · {produtor}" + badges; second line product · harvest · payment modality in words ("Por fixação, no dia" for 0 days, "Por fixação, {n} dias depois", "A prazo, vence em {dd/MM/yyyy}", "A prazo, {n} dias depois de cada fixação", "Sobre rodas") · "Prazo para fixar {dd/MM/yyyy}". Actions: primary "Registrar fixação"; secondary "Registrar entrega"; "Mais ações": "Encerrar contrato", "Editar contrato" (#10).

Body: `ContractFigures`, then `Tabs` "Fixações", "Entregas", "Dados".

### Tab Fixações

| Data | Quantidade | Lousa | Adicional | Preço | Valor | CNPJ/CPF da nota | Conta a pagar | [..] |
|---|---|---|---|---|---|---|---|---|
| 10/03/2026 | 350,00 sc / 21.000 kg | R$ 120,00/sc · desde 10/03 08:00 | R$ 1,00/sc | R$ 121,00/sc | R$ 42.350,00 | 12.345.678/0001-90 | link + installment status | Desfazer fixação |

- Ordered by `fixed_on`, newest first. Footer "Total": quantity and value (all fixations of the contract, not paged).
- "CNPJ/CPF da nota" ships with #28; until then the column is hidden.
- Conta a pagar: link to the title (`/financeiro/titulos/{title_id}`), with its installments' status (Em aberto / Parcial / Paga / Vencida, 15.5).
- Empty: "Nenhuma fixação ainda" / "Quando o produtor fixar o preço de parte do grão entregue, registre aqui." / "Registrar fixação" (only with `to_fix` above 0).

### Tab Entregas

The contract's purchases (`GET /purchases?contract_id`, Q56), oldest first (the order fixations price them):

| Data | Quantidade | Fixado | A fixar | Valor | Situação |
|---|---|---|---|---|---|
| 02/03/2026 | 300,00 sc | 300,00 sc | 0 sc | R$ 36.300,00 | Com preço |
| 05/03/2026 | 100,00 sc | 50,00 sc | 50,00 sc | R$ 6.050,00 (parcial) | A fixar |

- Fixado and A fixar come from the purchase's items (priced and unpriced); Valor is the priced items' sum, "(parcial)" while an item has no price.
- Each row links to the purchase detail (`/financeiro/compras?compra=<id>`).
- Empty: "Nenhuma entrega ainda" / "Registre cada entrega do produtor como uma compra no contrato. O grão passa para o estoque da empresa sem preço." / "Registrar entrega".

### Tab Dados

`<dl>`: Produtor, CNPJ/CPF da nota do contrato (#28), Produto, Safra, Contratado, Preço ("A fixar: lousa do momento + adicional de R$ {premium}/sc"), Pagamento (modality in words), Período de entrega, Prazo para fixar, Observações, Encerrado em, Código (copy).

### `per_purchase` contracts (F11, AC-2)

A contract a fixar from before #29 shows the outline badge "Fixação por compra (contrato antigo)" and, instead of the Fixações tab and the figures A fixar and Prazo, an `Alert` info: "Este contrato é de antes das fixações parciais. Cada fixação é registrada como uma compra pela lousa do dia." with "Registrar compra no contrato". No "Registrar fixação" anywhere.

## Fixation dialog ("Registrar fixação")

`Dialog` `lg` on desktop, bottom `Drawer` on `base`; opened from the detail (and `?fixar=1`). Up to 8 fields plus the optional installments in a `Collapsible`.

```
Registrar fixação
Ana Pereira · Soja · Soja 2025/26 · A fixar: 50,00 sc (3.000 kg)

Data da fixação   [10/03/2026]
Quantidade        [ 50,00 ] sc   = 3.000 kg            [Fixar tudo: 50,00 sc]

Preço
  Lousa           R$ 120,00/sc · desde 10/03/2026 08:00    (lock)
                  Usar outra lousa deste dia
  Adicional       R$ 1,00/sc · do contrato                 (lock)
  Preço           R$ 121,00/sc
  Valor estimado  R$ 6.050,00
  O preço é a lousa mais o adicional do contrato. Não pode ser digitado.

CNPJ/CPF da nota  [ 12.345.678/0001-90 · Fazenda Sol (principal) v]

> Parcelas (opcional)          Sem parcelas: vence em 10/03/2026 (por fixação, no dia).

Esta fixação dá preço a: entrega de 05/03/2026 (50,00 sc).

                                      [Cancelar]  [Registrar fixação]
```

| Label | Component | Required | Default | Validation message (provisional) | API field |
|---|---|---|---|---|---|
| Data da fixação | `DateInput` | yes | today | "A data não pode ser futura." | `fixed_on` |
| Quantidade | `QuantityInput unit="sc"`, kg live below; a `link` button "Fixar tudo: {a_fixar}" fills `to_fix` exactly (in grams, no rounding) | yes | empty; the whole `to_fix` when opened from an overdue contract or the overdue alert | "Informe a quantidade." / "A quantidade deve ser maior que zero." / "A quantidade passa do que foi entregue e ainda não foi fixado ({a_fixar})." | `quantity` (grams) |
| Lousa | read-only text with lock icon: the entry in effect (`GET /board-prices?product_id&in_effect_at`: now for today, the end of the day for a past date), "R$ {preço}/sc · desde {dd/MM/yyyy HH:mm}". A `link` "Usar outra lousa deste dia" appears only when the date has more than one entry, and turns it into a `Select` of that day's entries plus the one in effect at its start (as in `purchases.md`) | yes (from the API) | the entry in effect | "Não há lousa de {produto} em vigor nesse dia." + "Cadastrar lousa" (`board_price:create`) | `board_price_id` (omitted when the default is kept) |
| Adicional | read-only text with lock icon, "R$ {premium}/sc · do contrato" | | `premium` | | none |
| Preço / Valor estimado | read-only, live: lousa + adicional; value = grams × price / 60.000, half up (15.3) | | | | none |
| CNPJ/CPF da nota | `Select` of the producer's establishments, "{documento} · {razão social}" with "(principal)"; read-only text when he has only one. Ships with #28 | yes | the contract's, else the main one | "Escolha o CNPJ/CPF da nota." | `establishment_id` |
| Parcelas | `Collapsible` "Parcelas (opcional)", the shared installments editor (15.2) prefilled with Valor estimado | no | none | "A soma das parcelas precisa ser igual ao valor da fixação (R$ {valor})." | `installments[]` |

- **Due date without installments** (help next to "Parcelas", F10), from the contract: `on_fixation` "Sem parcelas: vence em {fixed_on + dias} (por fixação, {no dia \| n dias depois})."; `term` with `payment_due_on` "Sem parcelas: vence em {max(payment_due_on, fixed_on)} (a prazo)."; `term` with days "Sem parcelas: vence em {fixed_on + dias} (a prazo, {n} dias depois da fixação)."; `on_delivery` "Sem parcelas: vence em {fixed_on} (sobre rodas)."
- **What it prices** (preview, `aria-live="polite"`): from the Entregas tab data, the unpriced quantities oldest first: "Esta fixação dá preço a: entrega de {dd/MM/yyyy} ({qtd}) e {qtd} da entrega de {dd/MM/yyyy}." Shown only when the deliveries are loaded (Q56); never blocks the submit.
- **Past the deadline** (G4): an `Alert` info at the top: "O prazo para fixar terminou em {dd/MM/yyyy}. A fixação usa a lousa do dia mais o adicional do contrato, como as outras." No other difference.
- The price fields never accept typing (F2): no `MoneyInput` for the price anywhere.
- The client checks quantity ≤ `to_fix` with the same text as the API, so the error appears before the request; the API's `fixation_exceeds_delivered` wins (another user may have fixed meanwhile: the contract refetches).
- Primary "Registrar fixação". Success 201: toast "Fixação registrada. A conta a pagar foi gerada." The contract, its fixations, its deliveries, and the titles list are invalidated; the new row is highlighted (6.7).

## Undo a fixation (F6, AC-15)

Row action "Desfazer fixação" (`fixation:delete`). Shown only when its payable has no settlement; otherwise hidden, and the row's menu shows the muted line "Esta fixação tem baixas. Estorne as baixas da conta a pagar para desfazê-la." with a link to the title.

`ConfirmDialog` (level 1; the API deletes it, but nothing outside the fixation is lost and it can be registered again):

| Element | Text (provisional) |
|---|---|
| Title | Desfazer a fixação de {qtd} de {dd/MM/yyyy}? |
| Description | A conta a pagar desta fixação é apagada, e as entregas que ela precificou voltam a ficar sem preço. O contrato volta a ter {a_fixar_depois} a fixar. |
| Buttons | Cancelar (default focus) · Desfazer fixação (`destructive`) |
| Toast | Fixação desfeita. |

`DELETE /fixations/{id}`. A 422 `title_has_settlements` (a baixa landed meanwhile): toast with the API's text and the list refetches.

## Close the contract (F7, AC-5)

"Encerrar contrato" (`contract:update`).

- With `to_fix` 0: `ConfirmDialog` "Encerrar o contrato de {produtor}?" / "O contrato não recebe mais entregas nem fixações. Os números ficam como histórico." / "Cancelar" · "Encerrar contrato". `POST /contracts/{id}/close`. Toast "Contrato encerrado."
- With `to_fix` above 0: the same dialog shows, instead of the description, an `Alert` destructive with the text of `contract_has_unfixed_grain` and the action is disabled; two links: "Registrar fixação" (prefilled with the whole `to_fix`) and "Ver entregas" (the Entregas tab, where each delivery's estorno starts). This is the 5.6 "chain" pattern.
- A 422 `contract_has_unfixed_grain` (a delivery landed meanwhile): the same `Alert` in the dialog; the contract refetches.

## Delivery under the contract (F1, F8, F14; changes `purchases.md`)

The register form of `purchases.md` gets its #10 seam: a third price option "Contrato".

```
Preço
( ) Lousa do dia   ( ) Definir depois   (o) Contrato
    Contrato   [ Soja 2025/26 · 500,00 sc a fixar · prazo 31/03/2026      v]
    (i) Entrega a fixar: o grão passa para o estoque da empresa agora.
        O preço vem das fixações do contrato.
```

| Label | Component | Required | Default | Validation message (provisional) | API field |
|---|---|---|---|---|---|
| Preço | `RadioGroup` "Lousa do dia" / "Definir depois" / "Contrato"; "Contrato" shown only when the producer has an open purchase contract for the product (`GET /contracts?kind=purchase&partner_id&product_id&closed=false`) | yes | "Contrato" when opened from a contract (`?contrato=<id>`), else "Lousa do dia" | | (`contract_id` or `spot_price` or none) |
| Contrato | `Select` of those contracts: "{safra} · {contratado} · {A fixar \| Preço fixo R$ x/sc} · prazo {dd/MM/yyyy}" | yes with Contrato | the one from the URL; the only one when there is one | "Escolha o contrato." | `contract_id` |

- Choosing a contract sets **Safra** to the contract's harvest (only deliveries of the contract's harvest count, F14). If the user then picks another harvest, the hint under Safra says "Só entram no contrato entregas da safra {safra}." and the API's `contract_harvest_mismatch` goes under Safra.
- With a `partial_fixations` contract: no lousa, no price, no Valor estimado, no installments (the payables come from the fixations); the info `Alert` above. With a fixed-price contract: the contract's price and Valor estimado (as #10 defines). A `per_purchase` contract is priced at the lousa plus its adicional, as before (#10).
- Submit "Registrar entrega" (label changes with the contract option). Success: toast "Entrega registrada. O grão passa para o estoque da empresa." and back to the contract's Entregas tab when opened from it; the 5 s follow-up of `purchases.md` (the stock move) holds.
- The producer's balance check stays: `insufficient_stock` under Quantidade.

### Purchase detail, for a delivery a fixar (changes `purchases.md`)

- Badge "A fixar" while any item has no price; "Com preço" once all are fixed.
- An "Itens" block replaces the single price line: one row per item, "{qtd} · R$ {preço}/sc · R$ {valor} · Fixação de {dd/MM/yyyy}" (link to the contract's Fixações tab), and the unpriced rest "{qtd} a fixar".
- Instead of "Conta a pagar": "O valor desta entrega está nas contas a pagar das fixações do contrato." with a link to the contract.
- "Definir preço" is not offered for a delivery under a contract (G2: one with a fixed item can't change; one without a fixed item leaves the contract only through #10's purchase edit, not designed: Q54).
- Undo: the 15.4 line stays ("Para desfazer, estorne a transferência da compra em Estoque > Movimentos."), plus, when an item is fixed: "Esta entrega já tem preço de uma fixação. Se você estornar, a compra fica desfeita e a fixação continua: desfaça a fixação no contrato e registre-a de novo." (G1).
- **Reverted with a fixation** (G1): `Alert` warning "A entrega foi desfeita, mas já tinha preço de uma fixação. Desfaça a fixação de {dd/MM/yyyy} no contrato e registre-a de novo com o que foi entregue." with "Ver contrato".
- The company can sell grain of a delivery a fixar like any of its own (F8): nothing in the stock screens changes.

## Fields #29 adds to the contract form (#10, Q54)

For the #10 form, when kind is Compra and pricing is A fixar (G3):

| Label | Component | Required | Default | Validation message (provisional) | API field |
|---|---|---|---|---|---|
| Adicional | `MoneyInput` suffix "/sc" | yes | 0 | "O adicional não pode ser negativo." | `premium` |
| Prazo para fixar | `DateInput`; help "Até quando o produtor pode fixar o preço. Depois disso, o restante é fixado pela lousa do dia." | yes | empty | "Informe o prazo para fixar." / "O prazo para fixar não pode ser antes do início das entregas." | `fixation_deadline` |

The fixation rule is never a field: every new contract a fixar has fixations (F1, F11), and it never changes. "Prazo para fixar" is editable later in the contract's edit form (G3).

## Error mapping

| Status / code | Text (approved / provisional) | Placement |
|---|---|---|
| 422 `fixation_exceeds_delivered` | **provisional:** "A quantidade passa do que foi entregue e ainda não foi fixado." | under Quantidade (fixation); the contract refetches |
| 422 `contract_has_unfixed_grain` | **provisional:** "O contrato ainda tem grão entregue a fixar. Fixe o restante ou estorne as entregas antes de encerrar." | `Alert` in the close dialog |
| 422 `fixation_not_allowed` | (finance doc, no text yet; proposed: "Este contrato é de antes das fixações parciais: registre a fixação como uma compra.") | top `Alert` of the dialog (only reachable by a race; the UI never offers it) |
| 422 closed or removed contract (code not named, AC-14; Q56) | API's text | top `Alert`; the contract refetches |
| 422 `contract_harvest_mismatch` | finance doc: "A safra da compra ou da venda não é a safra do contrato." | under Safra (delivery) |
| 422 `board_price_missing` | approved: "Não há lousa de {produto} em vigor nesse momento." | under Lousa, with "Cadastrar lousa" |
| 422 `board_price_not_in_effect` | approved | under Lousa; entries refetch |
| 422 `installments_total_mismatch` | approved | under the installments sum |
| 422 `title_has_settlements` (undo) | approved | toast; fixations refetch |
| 422 `insufficient_stock` (delivery) | | under Quantidade |
| 422 `invalid` + field (`quantity`, `fixed_on`, `board_price_id`, `establishment_id`, `installments.{i}.*`, `contract_id`) | API's text | under the field |
| 403 / 404 / 409 | | 7.2 |

## States

| State | Text (provisional) |
|---|---|
| Loading | table skeleton; detail: figures as 5 skeleton tiles, then tab skeletons; dialog: lousa line skeleton while `in_effect_at` loads |
| Empty, never had | `Empty` icon `FileSignature`, "Nenhum contrato de compra ainda", "Registre os contratos com os produtores para acompanhar o que foi entregue e o que falta fixar.", "Registrar contrato" (`contract:create`) |
| Empty, filtered | "Nada encontrado" / "Limpar filtros" |
| Empty, overdue view | above |
| Error | `ErrorState` |
| No permission | 6.6 |
| Not found | "Não encontramos este contrato." / "Voltar para a lista" |
| Closed contract | header badge "Encerrado"; fixation and delivery actions hidden; muted line "Contrato encerrado em {dd/MM/yyyy}." |
| Contract with nothing to fix | "Registrar fixação" disabled with the tooltip and help "Não há grão entregue a fixar." |

## Responsive and accessibility

- 360 px: the figures become a 2-column grid with "A fixar" first and full width; tabs scroll horizontally; the fixation dialog is a bottom drawer with the primary fixed at the bottom; quantity `text-lg`, numeric keyboard.
- Read-only price parts are text with a lock icon and "Não pode ser digitado" in the help, not disabled inputs (5.2), so screen readers read them.
- The live price, value, and "dá preço a" lines are `aria-live="polite"`, announced after typing stops.
- "Prazo vencido" is icon + text; the overdue banner is `role="status"`, not an alert (it is not an error of the user).
- "Fixar tudo" has `aria-label="Fixar tudo: {qtd} sacas"`.

## Acceptance criteria covered (feature #29)

AC-1 (the deadline field and the rule shown), AC-2 (`per_purchase` contracts: badge, no fixations), AC-3 (figures), AC-4 (overdue list and banner), AC-5 (close), AC-6 (delivery a fixar), AC-7 (harvest mismatch), AC-8 (selling unfixed grain: no change; the return only by estorno), AC-9 (price from the lousa plus the adicional, read-only; the lousa entry chosen as for a purchase date), AC-10 (exceeds), AC-11 (installments and due dates), AC-12 (the payable, through the title link), AC-13 (`board_price_missing`), AC-14 (closed or `per_purchase`: no action), AC-15 (undo), AC-16 (CNPJ/CPF da nota, with #28), AC-17 (past the deadline). AC-18 (margin), AC-19, AC-20 are not screens of this spec.

## Texts to approve (P-1 to P-10)

P-1 the figure labels and helps (Contratado, Entregue, Fixado, A fixar, Falta entregar, Preço médio fixado, Valor fixado, Prazo para fixar, Adicional); P-2 the badges ("A fixar", "Prazo vencido", "Encerrado", "Fixação por compra (contrato antigo)"); P-3 the overdue alert on the contract, the list banner, and the overdue empty state; P-4 the fixation dialog (help of the price, due date lines, "dá preço a", past-deadline alert, toast); P-5 `fixation_exceeds_delivered`; P-6 `contract_has_unfixed_grain`; P-7 the undo dialog and toast; P-8 the close dialog and toast; P-9 the delivery texts (option "Contrato", info alert, harvest hint, toast, purchase-detail lines, G1 alert); P-10 the contract form field "Prazo para fixar" and its messages, and the proposed `fixation_not_allowed`.

## Questions

Q54 (contract screens of #10), Q55 (contract and fixation endpoints), Q56 (the fields and filters this spec needs), Q57 (other lousa of the day in a fixation).
