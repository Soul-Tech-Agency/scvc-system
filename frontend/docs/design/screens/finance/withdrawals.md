# Withdrawals (retiradas)

## Purpose, users, route

- **Purpose:** every exit of grain from a producer's balance is a withdrawal: the producer takes his own grain and pays the drying and cleaning fee per saca (a receivable). The clerk checks the fee, changes it for a single withdrawal (e.g., to leave out grain he bought to withdraw), or cancels the charge.
- **Users:** the office clerk; the owner sets the default fee (`settings.md`).
- **Route:** `/financeiro/retiradas`, detail `Sheet` `?retirada=<id>`. Assumed, A2. Menu: Financeiro > Retiradas, owner or `withdrawal:read`. Both company kinds. No create action: withdrawals come from the stock.
- **API:** `GET /withdrawals?page&per_page&producer_id&product_id&harvest_id&status&from&to` (`withdrawn_on`, dates inclusive), `GET /withdrawals/{id}`, `PATCH /withdrawals/{id}` (`fee_per_sack`), `POST /withdrawals/{id}/cancel`; `GET /finance/settings` (default fee).
- `WithdrawalData`: `id`, `movement_id`, `ticket_id`, `producer_id`, `product_id`, `quantity` (g), `withdrawn_on`, `harvest_id`, `fee_per_sack` (null until there is a fee), `value`, `status` (`pending`: no fee yet; `priced`, `canceled`, `reverted`), `created_at`.

## List

```
Retiradas
+-------------------------------------------------------------------------------------+
| [Produtor v] [Produto v] [Safra v] [Situação v] [De 01/11] [Até 21/11] [Limpar]     |
+-------------------------------------------------------------------------------------+
| Data        Produtor        Produto  Safra         Quantidade    Taxa (R$/sc)  Valor (R$)  Situação     [..]|
| 21/11/2026  João da Silva   Milho    Milho 2026    240,00 sc     1,50          360,00      [Com preço]      |
|                                                    14.400 kg                                               |
| 20/11/2026  Ana Pereira     Soja     Soja 2025/26  100,00 sc     –             –           [Pendente]       |
|                                                                 Sem taxa definida                          |
+-------------------------------------------------------------------------------------+
```

- **Banner** when the company has no default fee (`drying_cleaning_fee_per_sack` null) and the user is the owner: `Alert` warning "As retiradas ficam pendentes até você definir a taxa de secagem e limpeza." + button "Definir taxa" (`settings.md`). Non-owners: same text, without the button, ending "Peça ao dono da empresa para definir."
- **Columns:** Data (link), Produtor, Produto, Safra, Quantidade (sc, kg below), Taxa (R$/sc) (`fee_per_sack`; "Sem taxa definida" muted when null), Valor (R$) (`value`; "R$ 0,00 · sem cobrança" when 0, since no title is generated), Situação, row actions.
- **Filters** (URL): `producer_id`, `product_id` (grain), `harvest_id`, `status`, `from`/`to` (date mode; default **Este mês**, chip).
- **Row actions:** "Ver detalhes", "Alterar taxa" (`withdrawal:update`; not for canceled/reverted; hidden when the receivable has baixas, known from the title, else handled by `title_has_settlements`), "Ver conta a receber" (Q44), "Cancelar cobrança" (`withdrawal:update`, destructive; pending or priced).
- **`base`:** cards; **`md`:** Safra hidden.

## Change the fee (`ResponsiveDialog`, 24rem)

```
Alterar taxa da retirada
João da Silva · Milho · 240,00 sc em 21/11/2026
Taxa de secagem e limpeza  [ R$ 1,50 ]/sc     Padrão da empresa: R$ 1,50/sc
Valor                      R$ 360,00
                             [Cancelar]  [Salvar taxa]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Taxa de secagem e limpeza | `MoneyInput` "/sc", 0 allowed | yes | current `fee_per_sack`, else the company default | "Informe a taxa. Use 0 para não cobrar." | `fee_per_sack` |

- Help: "Por exemplo, para não cobrar a parte que o produtor comprou para retirar." (module doc). Live value (README rule).
- `PATCH /withdrawals/{id}`. Toast "Taxa salva. A conta a receber foi atualizada." (or "Taxa salva. Sem cobrança." when the value is 0).

## Cancel the charge

`ConfirmDialog` level 1: "Cancelar a cobrança desta retirada?" / "A retirada não será cobrada e a conta a receber é excluída. O grão continua fora do estoque." (**proposed copy**) / "Voltar", "Cancelar cobrança". `POST /withdrawals/{id}/cancel`. Toast "Cobrança cancelada."

## Detail (`Sheet`, 480 px)

`<dl>`: Produtor, Produto, Safra, Quantidade, Taxa, Valor, Conta a receber (Q44), Saída do estoque (movement link), Ticket (link), Código. Pending: `Alert` "Sem taxa de secagem e limpeza definida." + "Alterar taxa". Reverted: `Alert` "A saída foi desfeita, mas a conta a receber já tinha baixas e foi mantida." Undo line as in `sales.md`.

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` `fee_per_sack` | under the field |
| 422 `withdrawal_not_open` | top `Alert` in the dialog; detail refetches |
| 422 `title_has_settlements` | top `Alert`: "Estorne as baixas da conta a receber para mudar a taxa." + link to the title |
| 409 `conflict` | `Alert` "Recarregar" |
| 403, 404 | toast |

## States

| State | Text |
|---|---|
| Loading | table skeleton |
| Empty, never had | `Empty` icon `Truck`, "Nenhuma retirada ainda", "As retiradas aparecem aqui quando o produtor tira o grão dele do armazém (por ticket ou saída no estoque)." |
| Empty in the default period | "Nenhuma retirada neste mês" / "Ver todos os períodos" |
| Empty, filtered | "Nada encontrado" / "Limpar filtros" |
| Error | `ErrorState` |
| No permission | "Você não tem acesso a esta tela" |
| Not found | in the `Sheet`: "Não encontramos esta retirada." |

## Responsive and accessibility

- 360 px: cards, dialog as bottom `Drawer`, fee input 48 px decimal keyboard.
- "Sem taxa definida" is text, not only a dash.

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` Withdrawal and Settings: exits from a producer's balance; fee from the default; pending without a default; fee changed only without baixas and while not canceled or reverted; value 0 generates no title; cancel removes the receivable when it has no baixa.

## Questions

Q44, board question 40 (can the default fee go back to empty).
