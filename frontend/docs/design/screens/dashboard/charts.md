# Ready-made charts

**Not a route.** The body of a chart card on the grid (`card.md` has the frame, the states and "Ver tudo"). **Backlog:** #80 G8 (by month) and G9 (bars). Rules: `docs/product/features/custom-dashboard-grid.md` ("Models by size", AC-97, AC-98), `docs/product/features/custom-dashboard.md` (AC-30 to AC-48) and `docs/adr/0030-custom-dashboard.md` (D13).

The component takes the answer of `POST /dashboard/charts/preview` and the cells of the card.

## On the page

- `GET /dashboard/values` has no charts, so the numbers never wait for them. Each chart is one request, by the card's id.
- **The queue** (`lib/use-chart-queue.ts`): one at a time, the nearest to the screen first. A second one starts only when the first took more than 3 s and the numbers are not being read; never a third. Only charts on the screen, or at most one row away from it, are asked for. One that leaves before its turn is not asked for; one already asked keeps its answer.
- Busy: one more try after 2 s by itself, then the card's message and "Tentar de novo", which waits for its turn in the queue and keeps the message while it does.
- "Atualizar" asks again for the charts near the screen. The others are asked when they come near; until then they are dimmed and a screen reader reads their own "Atualizado às {hora}". The hour of the panel, shown and announced, is the oldest of the other answers.
- A request given up when the panel is organized is asked again on the way back.
- An answer of a newer version of the panel is not drawn: the panel is read again first.
- The menu has "Editar" and "Remover", as in a number.
- With the sizes of today a chart without a place is always "Resumido" or "Maiores". The larger models need a stored place.

## Models

| Model | From | Shows, in this order |
|---|---|---|
| Resumido (`chart_small`) | 4 × 3 | the account when the chart is of one, the month, the value of each series, small columns |
| Gráfico (`chart`) | 6 × 4; more than 8 columns need 8 of width | account and months, names of the series, columns with the scale and the months, notes |
| Gráfico e tabela (`chart_table`) | 8 × 6 | account and months, columns, table, notes; from 35rem inside the card the table goes beside the columns |

- The richest model that fits, or the member's choice while it fits. A name this version does not know is automatic. Below 1024 px the card keeps the model of its cells and grows.
- The month of "Resumido" is the one in progress; in a chart of what falls due, the first month; in "Contas vencidas por atraso", the first column ("Até 30 dias").
- "Sem os gastos com pessoal: você não tem permissão para ver." is above the columns in every model, never only in "Ver tudo".
- "Resumido" and "Gráfico" always offer "Ver tudo": columns, table and notes. "Gráfico e tabela" offers it only when something does not fit.

## Drawing

- Plain HTML and CSS, `aria-hidden`, no animation. The first series is solid (`--chart-1`), the second hatched with a border (`--chart-2`): color is never the only difference.
- The scale ends at a round number and always has zero. Negative values go down from the zero line and are written with the minus sign.
- **Zero** is a thin line on the zero line and "R$ 0,00" in the table. **A missing month** is "—" in the drawing, and "—" with its reason in the table.
- **A month too large to calculate** is the `TriangleAlert` icon in the drawing, and its sentence in the table.
- A value that is not zero always has a column of at least 6 px, on its side of the zero line, and a side with values has at least an eighth of the other.
- Where 12 names of months do not fit side by side, one in two or one in four shows, the last always. The table has them all.
- The month in progress has a muted background, a bold name and "(em andamento)" in the table.
- Every number written comes from the answer. Only the heights and the ends of the scale are calculated on the screen.

## Bars (G9)

By category, by account and by person. The answer has at most eight bars, already ranked, with "Outros" and the total summed by the server.

| Model | From | Shows, in this order |
|---|---|---|
| Maiores (`bars_top`) | 4 × 3 | period, the first three bars in words, "Mais {n}", the total |
| Barras (`bars`) | 6 × 5 | period, every bar with its value, "Outros ({n} categorias)", the total, notes |

- "Mais {n}" counts the bars not shown, those inside "Outros" included, and has no amount. A screen reader reads each of them there. "Maiores" always offers "Ver tudo".
- "Outros" is gray and its name says how many it adds.
- From 30rem inside the card, name, bar and value share a line, and every bar starts and ends at the same place. Below it, the bar goes under the name.
- A long name shows one line on the grid, and "Ver tudo" shows it whole. A screen reader always reads it whole. Equal names stay separate.
- A negative value goes to the other side of zero. Zero is a thin line; any other value has at least 6 px.
- **People's pay.** "Sem os gastos com pessoal…" is above the bars and the total is "Total sem pessoal". An answer that has a bar of pay together with that notice, or in any chart but "Despesas por categoria", is not drawn.
- **By person:** no name informed is "Sem fornecedor informado", or "Sem cliente informado" in "A receber por cliente". A partner that no longer exists is "Parceiro removido". The rest is "Outros ({n} nomes)".
- An answer with products left out is drawn only in the charts that say so (below).

## Grain and inputs

- **Unit:** sacas ("1.450,50 sc"), R$, or R$ per saca ("R$ 123,00/sc"), also on the scale ("2,5 mil sc"). An answer in another unit is not drawn.
- **Product and harvest** come first in the line under the title, from the answer: "Soja · Todas as safras · Últimos 6 meses", "Soja · Safra: Soja 2026/27 · …". "Resumido" names the harvest only when there is one. A name the member can't see is "Produto: nome oculto", "Safra: nome oculto".
- **Colheita por mês** takes a crop, always one, and a harvest of that crop or all of them. The line under the title says the crop from the card: the answer does not repeat it.
- **Retiradas por mês** counts the grain that left even when its charge was canceled, never a reversed exit (user, 2026-12-25).
- **Custo por hectare por talhão** ("R$ 2.700,00/ha") and **Produtividade por talhão** ("60,00 sc/ha"): one harvest, always chosen; the first is the newest in progress. Eight talhões at most, then "Mais {n} talhões fora do gráfico.", with no "Outros" and no total, because ratios are never added. A talhão without a colheita is not in the second one, and is not counted either.
- **In the list of "Editar"**, these three of the farm are in the group "Lavoura", and "Retiradas por mês" in "Estoque".
- **Estoque por produto:** eight products at most, then "Mais {n} produtos fora do gráfico.", with no "Outros" and no total, because sacas of two products are never added. "Maiores" counts them in "Mais {n}".
- **Estoque pela lousa:** "Sem lousa, fora do gráfico: {produtos}." is above the bars in "Maiores" and below the total in "Barras". With no priced product at all, it takes the place of the empty text.
- A sale without a buyer is "Sem comprador", stock without a harvest is "Sem safra".
- A product or harvest removed since: "Produto ou safra não encontrado.", with "Editar card". A chart that the company's kind does not have: "Este dado não está disponível agora."

## Accessibility

The table of values is always there for a screen reader, after one sentence about the chart. "Ver tudo" is reached by keyboard and returns the focus. At 360 px a wide value breaks after "R$", never inside the number. With larger text on a narrow screen (under 17rem inside the card), each month becomes a block with the name of the series beside its value, and the table keeps its roles.

## Texts that wait for approval

| Where | Text |
|---|---|
| Resumido, one series | {série} · {mês}, as in "Sobra · dez/26 (em andamento)" |
| Category whose kind cannot be read | Valor |
| Nothing in "Caixa previsto por mês" or in a category | Nada neste período. |
| Account or category gone | Este registro não existe mais. Edite o card. |
| Partner that no longer exists | Parceiro removido |
| Bars without a person | Sem fornecedor informado · Sem cliente informado |
| The rest of the people | Outros (1 nome) · Outros ({n} nomes) |
| Account whose name cannot be shown | Conta: nome oculto |
| Settled without money, category whose kind cannot be read | Inclui contas quitadas sem movimentar dinheiro, como na troca por grão. |
| Period of the bars | Este mês: {mês} · Mês passado: {mês} · Este ano: {ano} · Ano passado: {ano} |
| Names of the charts 26, 27, 29, 30 and 31 | Compras por produtor · Vendas por comprador · Movimento da balança por mês · Quebras de grão por mês · Compras de insumos por mês |
| Their series | Entrada · Saída · Perdas · Insumos |
| Series of the withdrawals and the harvest | Retiradas · Colheita |
| Talhões without a value | Nenhum custo nos talhões desta safra. · Nenhuma colheita nos talhões desta safra. |
| Talhões beyond eight | Mais 1 talhão fora do gráfico. · Mais {n} talhões fora do gráfico. |
| Choices of a chart | Cultura · Escolha a cultura. · Escolha a safra. |
| Group of the list of "Editar" | Lavoura |
| Series of stock and lousa | Estoque no fim do mês · Lousa no fim do mês |
| Product whose name cannot be shown | Produto: nome oculto |
| Sentence for the screen reader, bars | {título}, {período ou hoje}. Os valores estão na lista abaixo. |
