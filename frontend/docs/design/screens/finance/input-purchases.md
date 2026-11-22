# Input purchases (compras de insumo)

## Purpose, users, route

- **Purpose:** register a purchase of supplies (diesel, fertilizer, seeds, parts...) once, usually from the supplier's nota: supplier, items with quantity and total cost, category, and how it is paid (installments, or already paid from an account). It creates the payable and, in `inventory`, one entry per item with its cost (average cost).
- **Users:** the office clerk with the nota in hand (desktop, keyboard, many items); the farm manager rarely (a fuel purchase on the phone).
- **Routes:** list `/financeiro/compras-de-insumo`; register `/financeiro/compras-de-insumo/nova` (a page: items table); detail `/financeiro/compras-de-insumo/[id]`. Assumed, A2. Menu: Financeiro > Compras de insumo, owner or `input_purchase:read`. Both company kinds.
- **API:** `GET /input-purchases?page&per_page&supplier_id&product_id&status&from&to` (`purchased_on`, dates inclusive), `POST /input-purchases` (`supplier_id`, `invoice_number`?, `purchased_on`, `category_id`, `items[]` {`product_id`, `quantity`, `cost`}, exactly one of `installments[]` or `paid_from` {`account_id`, `settled_on`}), `GET /input-purchases/{id}`. No update or remove: a wrong purchase is reversed in Estoque > Movimentos; its payable's installments and category change in the title.
- `InputPurchaseData`: `id`, `supplier_id`, `invoice_number`, `purchased_on`, `category_id`, `items[]`, `total`, `status` (`registered`, `canceled`, `reverted`), `created_at`.

## List

```
Compras de insumo                                    [+ Registrar compra de insumo]
+---------------------------------------------------------------------------+
| [Fornecedor v] [Produto v] [Situação v] [De 01/11] [Até 21/11] [Limpar]   |
+---------------------------------------------------------------------------+
| Data        Fornecedor          Nota      Itens                         Total (R$)   Situação      [..]|
| 21/11/2026  Posto Rota Sul      NF 4521   Diesel S10 (2.000 L)          12.000,00    [Registrada]      |
| 18/11/2026  Agro Insumos Ltda   NF 998    Ureia 46%, Cloreto (+1)       33.600,00    [Registrada]      |
| 10/11/2026  Loja de Peças       –         Filtro de óleo (4 un)         280,00       [Cancelada]       |
+---------------------------------------------------------------------------+
```

- **Columns:** Data (link to the detail), Fornecedor, Nota ("NF {invoice_number}" or `–`), Itens (first two product names, "(+n)" with a tooltip; one item shows its quantity), Total (R$), Situação, row actions.
- **Filters** (URL): `supplier_id`, `product_id` (products outside grain), `status`, `from`/`to` (date mode; default **Este mês**, chip).
- **Row actions:** "Ver detalhes", "Ver conta a pagar" (Q44), "Estornar compra" (registered only, `movement:create`: links to `/estoque/movimentos?origin=input_purchase&origin_id={id}`, where any entry's estorno reverses them all, `movements.md`).
- **`base`:** cards; **`md`:** Itens hidden.

## Register `/financeiro/compras-de-insumo/nova`

```
< Compras de insumo
Registrar compra de insumo

Fornecedor      [ Posto Rota Sul                       v]
Nota fiscal     [ 4521        ] (opcional)     Data da compra [21/11/2026]
Categoria       [ Combustível                          v]   (despesas)

Itens
| Produto                 | Quantidade      | Custo total (R$) | Custo por unidade |     |
| [Diesel S10        v]   | [ 2.000 ] L     | [ 12.000,00 ]    | R$ 6,00/L         | [x] |
| [Arla 32           v]   | [   200 ] L     | [    700,00 ]    | R$ 3,50/L         | [x] |
[+ Adicionar item]                                       Total  R$ 12.700,00

Pagamento
(o) A prazo / parcelas       ( ) Já foi pago
    [generator + installments table, titles.md]       Soma R$ 12.700,00 de R$ 12.700,00
    -- or --
    Conta [ Banco do Brasil c/c  v]   Pago em [21/11/2026]

                                     [Cancelar]  [Registrar compra]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Fornecedor | `EntityCombobox` partners + "Cadastrar parceiro" | yes | none | "Escolha o fornecedor." | `supplier_id` |
| Nota fiscal | `Input`, label "Nota fiscal (opcional)", help "Número da nota do fornecedor." | no | empty | none | `invoice_number` |
| Data da compra | `DateInput` | yes | today | "A data não pode ser futura." | `purchased_on` |
| Categoria | `Select` of Despesa categories | yes | none | "Escolha a categoria." | `category_id` |
| Item: Produto | `EntityCombobox` products **outside Grãos** (filter client-side on `category != grain`) + "Cadastrar produto" | yes | none | "Escolha o produto." | `items[i].product_id` |
| Item: Quantidade | `QuantityInput` with the product's unit | yes | empty | "Informe a quantidade." / "A quantidade deve ser maior que zero." | `items[i].quantity` |
| Item: Custo total | `MoneyInput`, 0 allowed | yes | empty | "Informe o custo do item. Pode ser zero (bonificação)." | `items[i].cost` |
| Item: Custo por unidade | read-only, cost ÷ quantity per kg, L, or un | | | | |
| Total | read-only, Σ cost | | | "O total da compra precisa ser maior que zero." | |
| Pagamento | `RadioGroup` "A prazo / parcelas" / "Já foi pago" | yes | A prazo / parcelas | | |
| Parcelas | generator + table (`titles.md`), prefilled with one installment of the total due on Data | yes (A prazo) | 1 installment | "A soma das parcelas precisa ser igual ao total (R$ {total})." | `installments[]` |
| Conta / Pago em | `Select` accounts; `DateInput` | yes (Já foi pago) | none; Data da compra | "Escolha a conta." / "Informe a data do pagamento." | `paid_from.account_id`, `paid_from.settled_on` |

- At least one item ("Adicione pelo menos um item."). Enter in the last cost cell adds a new row (clerk typing a long nota).
- Primary "Registrar compra". 201: toast "Compra de insumo registrada. Os itens entraram no estoque." and go to its detail. The entries are asynchronous; the detail shows "Lançando no estoque..." until `GET /movements?origin=input_purchase&origin_id=` returns them (polling 5 s, up to 1 minute).
- Fiscal: "Anexar nota (XML ou PDF)" belongs to `fiscal` (#11); the detail reserves a "Nota fiscal" section for it, not shown until fiscal ships.

## Detail `/financeiro/compras-de-insumo/[id]`

- Header: "Compra de insumo de {fornecedor}" + status; date; "NF {número}".
- Items table: Produto, Quantidade, Custo total, Custo por unidade; footer Total.
- `<dl>`: Categoria, Conta a pagar (Q44; the description is "Compra de insumos (NF {n}) em {data}" per the module doc), Entradas no estoque (link to the movements filtered by origin), Código.
- Reverted: `Alert` warning "A compra foi desfeita, mas a conta a pagar já tinha baixas e foi mantida."; Canceled: `Alert` muted "Compra cancelada: as entradas foram estornadas no estoque."
- Undo line: "Para desfazer, estorne uma das entradas em Estoque > Movimentos: todas são estornadas juntas. Se a conta já foi paga, estorne a baixa primeiro."

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` (`supplier_id`, `invoice_number`, `purchased_on`, `category_id`, `items`, `items.{i}.product_id`, `items.{i}.quantity`, `items.{i}.cost`, `installments`, `installments.{i}.*`, `paid_from.account_id`, `paid_from.settled_on`) | under the field or the row |
| 422 `product_is_grain` | under the item's Produto |
| 422 `installments_total_mismatch` | under the installments sum |
| 422 `category_kind_mismatch` | under Categoria |
| 422 `transaction_before_opening` (paid_from) | under Pago em |
| 404 `not_found` (product removed, supplier, account) | top `Alert` |
| 403 | toast / no-permission |

## States

| State | Text |
|---|---|
| Loading | table skeleton; detail skeleton |
| Empty, never had | `Empty` icon `PackagePlus`, "Nenhuma compra de insumo ainda", "Registre a nota do fornecedor: os itens entram no estoque com o custo e a conta a pagar é criada.", "Registrar compra de insumo" (`input_purchase:create`) |
| Empty in the default period | "Nenhuma compra de insumo neste mês" / "Ver todos os períodos" |
| Empty, filtered | "Nada encontrado" / "Limpar filtros" |
| No accounts (Já foi pago) | inline `Alert` "Cadastre uma conta para registrar o pagamento." + link |
| Error | `ErrorState` |
| No permission | "Você não tem acesso a esta tela" |
| Not found | "Não encontramos esta compra de insumo" / "Voltar para a lista" |

## Responsive and accessibility

- 360 px: items as stacked cards (product, quantity, cost, unit cost, remove), "Adicionar item" below; payment as radio cards; fixed bottom bar.
- 768 px: items table with Produto, Quantidade, Custo total; unit cost under the cost.
- Items table: each input labelled "Produto do item {n}", "Quantidade do item {n}", "Custo do item {n}"; remove `aria-label` "Remover item {n}"; the total is a live region.
- More than 6 fields: error summary at the top (5.2).

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` InputPurchase and Input purchases: supplier, optional nota, date not in the future, an expense category, at least one item outside grain with quantity > 0 and cost ≥ 0, total > 0; installments summing to the total or `paid_from` (one installment settled that day); entries with cost in `inventory`; undone by reversing the entries, all together.

## Questions

Q44, board question 28 (an input purchase inventory can't register).
