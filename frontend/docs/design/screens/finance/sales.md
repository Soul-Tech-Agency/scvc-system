# Sales (vendas)

## Purpose, users, route

- **Purpose:** every exit of grain from the company's own stock becomes a sale here (a ticket's outbound weighing, a manual exit, or a transfer "Venda" to a producer who buys grain to withdraw). The clerk completes what is missing (the buyer, the price), so the receivable is generated, or cancels it when the exit wasn't a sale.
- **Users:** the office clerk (daily: "vendas pendentes"), the owner.
- **Route:** `/financeiro/vendas`, detail `Sheet` `?venda=<id>`. Assumed, A2. Menu: Financeiro > Vendas, owner or `sale:read`. Both company kinds. No create action: sales come from the stock (README).
- **API:** `GET /sales?page&per_page&buyer_id&product_id&harvest_id&status&from&to` (`sold_on`, dates inclusive), `GET /sales/{id}`, `PATCH /sales/{id}` (`buyer_id`, `price_per_sack`; only while `pending`), `POST /sales/{id}/cancel` (only `pending`).
- `SaleData`: `id`, `movement_id`, `ticket_id`, `buyer_id`, `product_id`, `quantity` (g), `sold_on`, `harvest_id`, `price_per_sack`, `contract_id` (null until #10), `items[]` (`quantity`, `price_per_sack`, `fixation_id`, `board_price_id`, `value`), `value`, `status`, `created_at`.

## List

```
Vendas
[ Pendentes (3) | Todas ]                                              (Tabs)
+---------------------------------------------------------------------------------+
| [Comprador v] [Produto v] [Safra v] [Situação v] [De ..] [Até ..] [Limpar]      |
+---------------------------------------------------------------------------------+
| Data        Comprador       Produto  Safra         Quantidade     Preço (R$/sc)  Valor (R$)  Origem   Situação    [..]|
| 21/11/2026  –               Soja     Soja 2025/26  500,00 sc      –              –           Ticket   [Pendente]      |
|                                                    30.000 kg                                                          |
| 19/11/2026  João da Silva   Milho    Milho 2026    40,00 sc       71,00          2.840,00    Movimento [Com preço]    |
|                                                                   lousa 61,00 + 10,00                                 |
+---------------------------------------------------------------------------------+
```

- **Tabs:** "Pendentes" (`status=pending`, the default, with the count from `meta.total`) and "Todas" (with the Situação filter).
- **Columns:** Data (`sold_on`; link), Comprador (`–` with a warning icon and `sr-only` "sem comprador" when null), Produto, Safra, Quantidade (sc, kg below), Preço (R$/sc) (item price, or "Vários" when several items; for a lousa-priced item, muted "lousa {preço} + {acréscimo}"), Valor (R$), Origem ("Ticket" link to `/balanca/tickets?ticket=` for a Cerealista with `ticket:read`; otherwise "Movimento" linking to `/estoque/movimentos?movimento={movement_id}`; telling a transfer · Venda to a producer apart needs the sale's `source`, not in the API, Q46), Situação, row actions.
- **What's missing**, for pending rows, as a muted line under Situação: "Falta o comprador", "Falta o preço", "Aguardando lousa" (a sale to a producer that waits for a lousa in effect at its moment). The last one can't be told apart from "Falta o preço" without the sale's `source` (Q46); until then a pending sale with a buyer and no price shows "Falta o preço ou a lousa".
- **Filters** (URL): `buyer_id`, `product_id` (grain), `harvest_id`, `status` (Todas tab), `from`/`to` (date mode; no default on Pendentes, Este mês on Todas).
- **Row actions:** "Completar venda" (pending, `sale:update`: opens the dialog below), "Ver detalhes", "Ver conta a receber" (priced; Q44), "Cancelar venda" (pending, `sale:update`, destructive).
- **`base`:** cards; pending cards show the missing piece as a warning line and a "Completar" button.

## Complete a sale (`ResponsiveDialog`, 28rem)

```
Completar venda
Soja · 500,00 sc (30.000 kg) · Soja 2025/26 · saiu em 21/11/2026 (ticket 12345)
Comprador       [ Coop. Vale                     v]
Preço por saca  [ R$ 120,00 ]/sc
Valor estimado  R$ 60.000,00
                         [Cancelar]  [Salvar]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Comprador | `EntityCombobox` partners (Cliente first) + "Cadastrar parceiro" | yes to price it | current `buyer_id` | "Escolha o comprador." | `buyer_id` |
| Preço por saca | `MoneyInput` "/sc" | yes to price it | current `price_per_sack` | "Informe um preço maior que zero." | `price_per_sack` |

- Sends only changed fields. Saving only one of the two is allowed (the sale stays pending): toast "Venda salva. Falta {o preço | o comprador}."; with both: "Venda completa. A conta a receber foi gerada." (the receivable is generated when it has a buyer and every item a price, `stock-and-pricing.md`).
- Clearing the buyer is not offered (board question 37).
- A sale to a producer priced by the lousa needs no typed price; once the API tells this kind of sale apart (Q46), the dialog says: "Preço pela lousa em vigor em {data hora} + acréscimo para retirada de R$ {markup}/sc." and, when no lousa was in effect: "Aguardando uma lousa em vigor nesse momento." + link "Cadastrar lousa".
- **#10 seam:** a "Contrato" choice will join "Preço por saca" here.

## Cancel a sale

`ConfirmDialog` level 1: "Cancelar esta venda?" / "Use quando a saída não foi uma venda (por exemplo, uso interno ou doação). O estoque não muda; nenhuma conta a receber é gerada." (**proposed copy**, from "a `Pending` sale that isn't a sale") / "Voltar", "Cancelar venda". `POST /sales/{id}/cancel`. Toast "Venda cancelada." Board question 38 may restrict this to exits only (not a producer's transfer).

## Detail (`Sheet`, 480 px)

- Header "Venda de {produto}" + status; buyer; date.
- `<dl>`: Produto, Safra, Quantidade, Itens (table when several: quantity, price, value, "lousa" mark), Valor, Conta a receber (link, Q44), Saída do estoque (movement link), Ticket (link), Código.
- Pending: `Alert` warning listing what is missing + "Completar venda".
- Reverted: `Alert` warning "A saída foi desfeita, mas a conta a receber já tinha baixas e foi mantida. Resolva-a em Contas a receber."
- Undo line: "Para desfazer, estorne a saída em Estoque > Movimentos (ou desfaça o lançamento do ticket na Balança)."

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` `buyer_id`, `price_per_sack` | under the field |
| 422 `sale_not_pending` | top `Alert` in the dialog; detail refetches |
| 404 `not_found` (buyer) | under Comprador |
| 409 `conflict` (board question 32 race, or a version change) | `Alert` "Recarregar" |
| 403 | toast |

## States

| State | Text |
|---|---|
| Loading | table skeleton |
| Empty, never had | `Empty` icon `HandCoins`, "Nenhuma venda ainda", "As vendas aparecem aqui quando o grão sai do estoque próprio: por ticket da balança ou por uma saída registrada no estoque.", link "Registrar saída" (`/estoque/movimentos/novo?tipo=exit`, `movement:create`) |
| Pendentes empty | "Nenhuma venda pendente" / "Todas as vendas têm comprador e preço." / "Ver todas" |
| Empty, filtered | "Nada encontrado" / "Limpar filtros" |
| Error | `ErrorState` |
| No permission | "Você não tem acesso a esta tela" |
| Not found | in the `Sheet`: "Não encontramos esta venda." |

## Responsive and accessibility

- 360 px: cards; dialog as bottom `Drawer`; the "Pendentes" tab count is in the tab label for screen readers ("Pendentes, 3").
- 768 px: Comprador, Produto, Quantidade, Situação; the rest in the detail.

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` Sale and `docs/stock-and-pricing.md`: sales follow exits from own stock and Venda transfers; never created or removed through the API; buyer and typed price set while pending; priced when buyer and every item have a price; receivable generated then; a sale to a producer priced at the lousa in effect at its moment plus the markup, or waiting; cancel only a pending sale that isn't a sale.

## Questions

Q44 (receivable of a sale), Q46 (sale source not in the API), board questions 32, 37, 38, 39.
