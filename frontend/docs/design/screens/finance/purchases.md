# Grain purchases (compras)

## Purpose, users, route

- **Purpose:** the company buys a producer's grain that is already in the warehouse, in one step: producer, product, harvest, quantity in sacas, date, and the price (the lousa of the day plus an adicional), optionally with the payable's installments. `inventory` then moves the grain from the producer to the company's own stock.
- **Users:** the office clerk and the owner, at the counter or on the phone with the producer ("fecha 360 sacas pela lousa de hoje"); speed and the right lousa matter.
- **Routes:** list `/financeiro/compras` (detail `Sheet` `?compra=<id>`); register `/financeiro/compras/nova` (a page). Assumed, A2. Menu: Financeiro > Compras, owner or `purchase:read`. Both company kinds.
- **API:** `GET /purchases?page&per_page&producer_id&product_id&harvest_id&status&from&to` (`purchased_on`, dates inclusive), `POST /purchases` (`producer_id`, `product_id`, `harvest_id`, `quantity`, `purchased_on`, `spot_price` {`board_price_id`?, `premium`}?, `installments`?), `GET /purchases/{id}`, `PATCH /purchases/{id}` (`spot_price`, only while `pending`). Helpers: `GET /board-prices?product_id&in_effect_at`, `GET /board-prices?product_id&from&to` (entries of the day), `GET /stock-balances?product_id&owner_id&harvest_id`, `GET /harvests?crop`.
- `PurchaseData`: `id`, `producer_id`, `product_id`, `harvest_id`, `quantity` (g), `purchased_on`, `spot_price` (`board_price_id`, `board_price`, `premium`), `contract_id` (always null until #10), `items[]` (`quantity`, `price_per_sack`, `board_price_id`, `value`), `value`, `status` (`pending`, `priced`, `canceled`, `reverted`), `created_at`.

## List

```
Compras                                                   [+ Registrar compra]
+---------------------------------------------------------------------------------+
| [Produtor v] [Produto v] [Safra v] [Situação v] [De 01/11] [Até 21/11] [Limpar] |
+---------------------------------------------------------------------------------+
| Data        Produtor        Produto  Safra         Quantidade        Preço (R$/sc)  Valor (R$)   Situação    [..]|
| 21/11/2026  João da Silva   Milho    Milho 2026    360,00 sc         61,00          21.960,00    [Com preço]     |
|                                                    21.600 kg         lousa 59,00 + 2,00                          |
| 20/11/2026  Ana Pereira     Soja     Soja 2025/26  200,00 sc         –              –            [Pendente]      |
+---------------------------------------------------------------------------------+
| Total da página (só com um produto): 560,00 sc · R$ 21.960,00                    |
+---------------------------------------------------------------------------------+
```

- **Columns:** Data (`purchased_on`; link to the detail), Produtor, Produto, Safra ("Sem safra" when null), Quantidade (sacas, kg muted below), Preço (R$/sc) (item price; muted second line "lousa {board_price} + {premium}"; `–` when pending), Valor (R$) (`value`; `–` when pending), Situação (badge), row actions.
- **Filters** (URL): `producer_id` (partners, type Produtor first), `product_id` (Grãos products only), `harvest_id`, `status` (Todas, Pendente, Com preço, Cancelada, Desfeita com baixa), `from`/`to` (date mode; default **Este mês**, chip).
- **Row actions:** "Ver detalhes", "Definir preço" (`pending` only, `purchase:update`), "Ver conta a pagar" (priced; Q44), "Estornar compra" (priced or pending and not canceled; links to the purchase's transfer in `/estoque/movimentos?origin=purchase&origin_id={id}`, where the estorno happens; `movement:create`).
- **`base`:** cards: producer, product · harvest, sacas `text-lg`, value, status.
- **`md`:** Safra and Preço hidden below `lg`.

## Register `/financeiro/compras/nova`

```
< Compras
Registrar compra

Produtor        [ João da Silva                         v]
Produto         [ Milho                                 v]   (Grãos only)
Safra           [ Milho 2026                            v]   Saldo do produtor: 600,00 sc (36.000 kg)
Quantidade      [ 360,00 ] sc      = 21.600 kg
Data            [21/11/2026]

Preço
(o) Lousa do dia     ( ) Definir depois
    Lousa       [ R$ 59,00/sc · desde 21/11/2026 08:00  v]   (entries in effect that day)
    Adicional   [ R$ 2,00 ]/sc  (opcional)
    Preço       R$ 61,00/sc
    Valor estimado  R$ 21.960,00

> Parcelas (opcional)                    Sem parcelas: vence em 21/11/2026, à vista.
    [generator + table as in titles.md]   Soma: R$ 21.960,00 de R$ 21.960,00

                                     [Cancelar]  [Registrar compra]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Produtor | `EntityCombobox` partners (Produtor first) + "Cadastrar parceiro" | yes | URL `producer_id` | "Escolha o produtor." | `producer_id` |
| Produto | `EntityCombobox` products with `category=grain` + "Cadastrar produto" | yes | URL `product_id` | "Escolha o produto." | `product_id` |
| Safra | `EntityCombobox` harvests of the product's crop + "Sem safra" | no (Sem safra) | suggested as in `movement-form.md` for an exit (most recent harvest where the producer has a balance) | none | `harvest_id` |
| Saldo do produtor | read-only, `GET /stock-balances?product_id&owner_id&harvest_id`; hidden without `stock_balance:read` | | | warning (not a block): "O produtor tem só {saldo} nesta safra." | |
| Quantidade | `QuantityInput unit="sc"` (2 decimals), kg live below | yes | empty | "Informe a quantidade." / "A quantidade deve ser maior que zero." | `quantity` (grams) |
| Data | `DateInput` | yes | today | "A data não pode ser futura." | `purchased_on` |
| Preço | `RadioGroup` "Lousa do dia" / "Definir depois" / "Contrato" (the third option, the delivery under a contract, and its detail lines: `purchase-to-be-fixed.md`, Delivery under the contract) | yes | Lousa do dia | | (`spot_price` or none) |
| Lousa | `Select` of the product's entries in effect on Data: for today, the one in effect now first; for a past date, the entries of that day plus the one in effect at its start, newest first, each "R$ 59,00/sc · desde dd/MM/yyyy HH:mm" | yes with Lousa | the one in effect at the end of Data (or now for today), as the API defaults | "Não há lousa de {produto} em vigor nesse dia." + link "Cadastrar lousa" (`board_price:create`) | `spot_price.board_price_id` (omitted when the default is kept) |
| Adicional | `MoneyInput` suffix "/sc", label "Adicional (opcional)" | no | 0 | "O adicional não pode ser negativo." | `spot_price.premium` |
| Preço / Valor estimado | read-only, live (README value rule) | | | | |
| Parcelas | `Collapsible` "Parcelas (opcional)", only with Lousa (a pending purchase can't have installments); same generator and table as `titles.md`, prefilled with Valor estimado | no | none: help "Sem parcelas: vence na data da compra." | "A soma das parcelas precisa ser igual ao valor da compra (R$ {valor})." | `installments[]` |

- Primary "Registrar compra". Success 201: toast "Compra registrada. O grão passa para o estoque próprio." and go to `/financeiro/compras?compra=<id>`. The status may change shortly after (the stock move is asynchronous): the detail refetches every 5 s while the purchase is `priced` and its transfer movement isn't found yet, for up to 1 minute, and shows "Movendo o grão no estoque..." meanwhile (pattern 5.6 asynchronous).
- If `inventory` refuses the move (`PurchaseRejected`), the purchase becomes `canceled` (or `reverted` with baixas): the detail shows `Alert` destructive "A compra foi cancelada: o produtor não tinha esse grão no estoque quando ela foi registrada." (**proposed copy**; the event's code is not in the API response, Q47).

## Detail (`Sheet`, 480 px)

- Header: "Compra de {produto}" + status badge; producer, date.
- `<dl>`: Produto, Safra, Quantidade (sc and kg), Preço (lousa entry with its moment, "+ adicional", = price), Valor, Conta a pagar (link, Q44), Movimento no estoque (link `/estoque/movimentos?origin=purchase&origin_id={id}`), Código (copy).
- **Pending:** `Alert` warning "Esta compra está sem preço." + button "Definir preço" (`purchase:update`).
- **Reverted:** `Alert` warning "A compra foi desfeita, mas a conta a pagar já tinha baixas e foi mantida. Resolva-a em Contas a pagar." + link.
- **Canceled:** `Alert` muted "Compra cancelada." with the reason when known.
- **Undo:** muted line "Para desfazer, estorne a transferência da compra em Estoque > Movimentos." + link (the API has no purchase cancel; inventory doc, Reversing a movement). If the payable has baixas: "Estorne as baixas primeiro."

### Set the price of a pending purchase (`ResponsiveDialog`)

Lousa + Adicional exactly as in the register form, plus "Remover preço" when a spot price exists and the purchase is still pending. `PATCH /purchases/{id}` with `spot_price` (or `null` to clear). Toast "Preço definido." / "Preço removido."

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` (`producer_id`, `product_id`, `harvest_id`, `quantity`, `purchased_on`, `spot_price.board_price_id`, `spot_price.premium`, `installments`, `installments.{i}.*`) | under the field |
| 422 `product_not_grain` | under Produto |
| 422 `harvest_crop_mismatch` | under Safra |
| 422 `insufficient_stock` | under Quantidade, with the balance refetched |
| 422 `board_price_missing` | under Lousa, with "Cadastrar lousa" |
| 422 `board_price_not_in_effect` | under Lousa; the entries list refetches |
| 422 `installments_total_mismatch` | under the installments sum |
| 422 `purchase_not_pending` (PATCH) | top `Alert` in the dialog; the detail refetches |
| 404 `not_found` (product removed, partner, harvest) | top `Alert` |
| 409 `conflict` | `Alert` "Recarregar" |
| 403 | toast / no-permission state |

## States

| State | Text |
|---|---|
| Loading | table skeleton; form prefill skeletons |
| Empty, never had | `Empty` icon `ShoppingCart`, "Nenhuma compra ainda", "Registre a compra do grão que o produtor guardou no armazém.", "Registrar compra" (`purchase:create`) |
| No grain product (form) | inside Produto: "Nenhum produto da categoria Grãos." + "Cadastrar produto" |
| Empty in the default period | "Nenhuma compra neste mês" / "Ver todos os períodos" |
| Empty, filtered | "Nada encontrado" / "Limpar filtros" |
| Error | `ErrorState` |
| No permission | "Você não tem acesso a esta tela" |
| Not found | in the `Sheet`: "Não encontramos esta compra." |

## Responsive and accessibility

- 360 px: one column; quantity `text-lg`, numeric keyboard; Preço as stacked radio cards; fixed bottom "Registrar compra".
- The live price and value are `aria-live="polite"`, announced after typing stops.
- The lousa options are read with the moment in words ("desde 21 de novembro, 8 horas").

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` and `docs/stock-and-pricing.md` Registering a purchase: grain only; harvest of the product's crop or sem safra; date not in the future; spot price = lousa in effect on the date (or a named entry of that date) + adicional; installments only when priced, total = value; without installments due on the purchase date; pending purchases priced later; producer's balance checked; refused move cancels the purchase or keeps it reverted.

## Questions

Q56 (the contract filter and fields of a delivery a fixar), Q44 (the purchase's payable), Q47 (rejection reason), Q4 (sacas primary here), board questions 31 (lousa at the same moment) and 39 (R$ 0,00).
