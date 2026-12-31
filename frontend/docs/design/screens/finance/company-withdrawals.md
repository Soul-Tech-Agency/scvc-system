# Retiradas da companhia (#156)

**Route:** `/comercial/vendas/retiradas`, the second tab of "Vendas" · **Layout:** App · **Users:** the office clerk (says why the grain left), the owner or manager (what left without a sale, and what it cost) · **Permission to open:** owner or `sale:read`; the cost needs `finance_report:read`; to answer or correct, `sale:update` · **Company kinds:** farm and grain merchant

Rules: `docs/product/features/company-withdrawals.md` (AC-14, AC-15, AC-17 to AC-19, AC-26). Contract: `finance_company_withdrawal_*` and `finance_sale_cancel`. Built: slice 2 (this tab, the answer when a pending sale is canceled, the correction). In the words of the screen it is always "retirada da companhia", never just "Retiradas", which is the producer's.

**On a farm** every text that says "da companhia" says "da fazenda" ("Retiradas da fazenda", "Ver retirada da fazenda"), and there is no cost anywhere, with any permission: a farm buys no grain.

## The tab

`SectionNav` "Vendas" with "Vendas · Retiradas da companhia", on both lists. No menu entry of its own; the producer's "Retiradas" has the link "Ver retiradas da companhia" (with `sale:read`).

```
| Retiradas da companhia                                                                  |
| 2 retiradas                                                                             |
| O grão da companhia que saiu sem venda. Ele não gera conta a receber. O custo é o preço |
| médio que a companhia pagou por este produto na safra. É só para consulta: não entra no |
| resultado.                                                                              |
| Vendas   Retiradas da companhia                                                         |
| [ Período ] [ Situação: Todas ] [ Mais filtros: Produto, Safra ]                        |
| Total: 52,00 sc · R$ 4.720,00 (12,00 sc sem compras com preço)                          |
| As desfeitas e as que viraram venda não entram no total.                                |
| Dia         Produto · Safra     Quantidade  Para quê     Motivo               Custo  [..]|
| 05/10/2026  Milho · Milho 2026  40,00 sc    Doação       Festa da comunidade  R$ 4.720,00|
|                                 (2.400 kg)               Quem recebeu: Maria            |
|                                                          Respondida por Ana em 06/10/2026|
| 07/10/2026  Milho · Milho 2026  12,00 sc    (!) Sem motivo [ Responder ]      sem compras com preço |
```

| Piece | Rule |
|---|---|
| Situação | "Sem motivo" (`waiting`, `warning`, `TriangleAlert`), "Virou venda" (`sold`, `outline`, `BadgeDollarSign`), "Desfeita" (`undone`). "Com motivo" (`answered`) has no badge in the row: the purpose is there |
| Filters | period (`periodo`, `de`, `ate`; it is the day of the exit, and opens with "Últimos 30 dias"), situation (`situacao`: `waiting`, `answered`, `sold`, `undone`), product (`produto`), harvest (`safra`), and the links by `ticket` and `movimento`, which open with any day. Choosing "Sem motivo" changes the period to "Todo o período", unless another one is chosen with it: what waits is usually old. A situation of the sales (`pending`) in the address is ignored |
| Total | of the whole filter, as the API sends it. The second line shows only with no situation chosen, when the API leaves out the undone ones and the ones that became sales |
| Cost | the column, the total's amount and its sentence in the header only with `finance_report:read`; a line without `cost` reads "sem compras com preço"; "Virou venda" and "Desfeita" have none ("—"), nor has the total when one of the two is chosen |
| Motivo | the reason, who received it (a link with `partner:read`; "Parceiro removido"), and who answered ("Respondida em {data}" when the API gives no name). Without a reason: "Responder" with `sale:update`, "—" for the others |
| Row menu | "Corrigir resposta" (`sale:update`, only `answered`), "Ver ticket" (`ticket:read`), "Ver movimento" (`movement:read`), "Ver histórico" (`change_record:read`); with none of them there is no menu |

From 768 to 1023 px product, harvest and cost go under the day and the quantity. Phone: a card with the day, the product, the quantity, the cost, the purpose or the badge, the reason, and "Responder" full width.

| State | What the user sees |
|---|---|
| Empty | `PackageOpen`, "Nenhuma retirada da companhia", "Aqui aparece o grão da companhia que saiu sem venda: uso próprio, doação ou amostra. Escolha um período maior para ver mais.", button "Mudar o período" |
| Empty, filtered | "Nenhuma retirada da companhia corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Empty, "Sem motivo" | the filtered one, with "Nenhuma retirada da companhia está sem motivo no período e nos filtros escolhidos." |
| Loading, error, no permission | as in `sales.md` |

## The answer

The same fields in three places: "Cancelar venda" (`sale.md`), "Responder", and "Corrigir resposta".

| Field | Component | Rule | API |
|---|---|---|---|
| Para quê | radios, none marked: Uso próprio, Doação, Amostra, Outro | "Escolha para que o grão saiu." | `purpose`: `own_use`, `donation`, `sample`, `other` |
| Motivo | text area with the counter, 200 characters | "Informe o motivo."; "O motivo deve ter no máximo 200 caracteres." | `reason` |
| Quem recebeu (opcional) | `PartnerCombobox`, with "Limpar quem recebeu" | the buyer of the canceled sale is never put here by itself | `recipient_id` |

- "Responder" and "Corrigir resposta" open a dialog with that title and "40,00 sc de Milho, saída de 05/10/2026."; buttons "Cancelar" and "Salvar" ("Salvando…"); toast "Resposta salva." The focus starts on the first purpose (or the marked one).
- **Errors:** `conflict` ("Outra pessoa já respondeu. Atualize a página."), `company_withdrawal_ended` ("Esta retirada já virou venda ou foi desfeita."), and, when canceling, `sale_not_pending` and `title_has_settlements`: the API's sentence at the top of the dialog with "Atualizar", which closes it and reads the list again; what was typed stays until then. A partner that is gone (404): the field is emptied and says "Este parceiro não foi encontrado. Escolha outro ou deixe em branco." A withdrawal that is gone: the dialog closes and the list is read again.

## Later

- Slice 4: "Foi venda", the notice of the ones without a reason above the list of sales, and "Ver venda" on the ones that became a sale.
- Slice 6: the question in the exit form, and the hint about a donation that stays stored for whoever received it.
