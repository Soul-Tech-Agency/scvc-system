# A month with more than one guide, and a guide that decreased (#155, part 7)

**Routes (existing):** `/financeiro/impostos-retidos`, `/financeiro/contas-a-pagar`, `/financeiro/contas-a-pagar/{id}` · **Users:** clerk, owner · **Company:** grain merchant (a farm keeps "not available"); "Estornos" is on every conta of any company · **Builds on:** `missing-notes.md`, `withholdings.md`, `title.md`, `titles.md`

Rules: `docs/product/features/withholding-guides-history.md` (AC-34 to AC-39), `backend/crates/finance/docs/withholdings.md` (The guides of a month). The screen computes no money. The server writes a reversal on a guide, or a second guide, only behind two switches that are off: until then a month has one guide, and what changes for a person is the block of section 1, the mark "a mais" and the "Estornos" of the contas already undone.

## 1. Impostos retidos: block "Guias do período"

Between the filter bar and the totals (the block "Compras à espera de nota" stays above the filters).

```
| Guias do período                                                                |
| Guia                              Valor original Estornado   Pago  A pagar  Situação |
| Funrural retido em 11/2026            489,00        0,00   489,00     0,00  [Paga] [R$ 163,00 a mais] |
| Funrural retido em 11/2026 (guia 2)   163,00      163,00     0,00     0,00  [Estornada] |
| Funrural retido em 11/2026 (guia 3)   293,40       97,80     0,00   195,60  [Em aberto] |
| Em vigor no mês: R$ 684,60                                 489,00   195,60  3 guias, 1 estornada |
```

- Values are `Money`, right, tabular. The guide's name links to its conta. Order: the API's (month, tax, number). Footer: "Em vigor no mês" when the period is inside one month, "Em vigor no período" otherwise; "1 guia"; no "estornada" part when zero.
- Follows the period and the tax. With a producer or a situation chosen, under it: "As guias somam todas as compras do mês, mesmo com a lista filtrada."
- Not drawn, nor asked for, with "Período por: Data da compra" or without `title:read`; not drawn with no guide in the period.
- `GET /purchase-withholdings/guides?from=&to=&tax_id=` (`finance_guide_list`) → `data[]`: `title_id, description, tax_name, competence, number, due_on, original, reversed, paid, open, difference, status, overdue`; `meta`: `in_force, paid, open, count, reversed_count`.

## 2. Situation of a guide, the same words everywhere

| Situation | Badge | When |
|---|---|---|
| Em aberto | as any conta; plus "Vencida" after its date | nothing paid, even after an estorno. Never "Parcial" |
| Parcial / Paga | as any conta | there is a payment |
| Estornada | `secondary`, `Undo2` | estornos took everything. Never "Vencida" or "Paga" |
| mark "R$ 163,00 a mais" | `outline`, `TriangleAlert`, beside the badge | `difference` above 0 |

## 3. The list of withheld amounts (AC-37)

One row per amount, with its own guide's data: "Competência 11/2026 · guia 2 · vence 18/12/2026" (`title_number`; no "guia" for the first) and that conta's badge and mark (`title_difference`) under it. Count and totals don't change.

**A tax split over two guides** (FIN-P7) is two rows with the same purchase and tax, so the row's key has the guide (`title_id`). Both rows then name their guide, the first one too ("Competência 11/2026 · guia 1 · vence 18/12/2026"), and the name of each row's menu ends with ", guia {n}". When the page break falls between the two, the first one reads as an ordinary row.

### The purchase's page

Under the table of "Impostos retidos" (and under the month's notice, when there is one), an `Alert` (`info`, `role="status"`), only when the tax is on more than one guide:

- "Imposto em mais de uma guia": "Uma guia que já tem pagamento, ou que foi estornada, não muda. Por isso, quando o imposto desta compra aumentou, só a diferença foi para outra guia do mês."
- One line per guide: "Funrural, guia 1" (link to the conta with `title:read`), the amount on it, "vence {dd/mm/aaaa}", and the conta's badges.
- While it waits to change month because of a payment (`held_leaving_settled`, `emptying_settled_month`) there is one notice, not two: the month's, "Mantida no mês já pago", with the reason and the lines above inside it. Its sentence names only the guides that have a payment, whichever tax they are of: "O imposto desta compra continua em {mm/aaaa}, porque a guia 1 de Funrural já tinha pagamento. O imposto muda de mês inteiro, nunca só uma parte. Pela nota, o mês seria {mm/aaaa}." When none has a payment any more, the month's own sentence stands.

A purchase doesn't say its guides, so they are read from `GET /purchase-withholdings` with the purchase's date (`period=purchased_on`) and producer, once the purchase has a price and a tax that isn't Cancelado. While it loads, or if it fails, nothing is drawn: the table above already has the whole amount.

## 4. Contas a pagar and Contas a receber, the row (AC-35)

- Under "Total", muted: "Estornado R$ 163,00" when `reversed_amount` is above 0; below 1440 px it goes under "Em aberto", after "de {total}". "Em aberto" already comes reduced.
- The mark "R$ 163,00 a mais" (`difference_amount`) beside the situation. "Estornada" rows show only under "Estornadas" and "Todas". On a phone, the same two are lines of the block.
- An "Estornada" guide has no "Dar baixa" and no "Editar" in its menu.

## 5. The conta (AC-35, AC-36)

```
| Funrural retido em 11/2026                                   [Em aberto]  |
| (i) Esta é a guia do mês: ela soma o imposto retido nas compras do mês.   |
| A conta                                                                   |
|   Valor original R$ 489,00   Estornado R$ 163,00                          |
|   Pago R$ 0,00               A pagar R$ 326,00                            |
| Parcelas   (column "Estornado" when any is above 0)                       |
| Baixas     Nenhuma baixa nesta conta.                                     |
| Estornos                                                                  |
| Data        Valor      Motivo                                  Quem  Compra               |
| 10/12/2026  R$ 163,00  Retenção saiu do mês: compra desfeita   Maria Soja, 05/11/2026     |
```

- **"A conta" of a guide** with an estorno or a difference: "Total" and "Em aberto" become the four pairs above (`amount`, `reversed_amount`, `settled_amount`, `open_amount`); with a difference, a last row "A mais" (`difference_amount`). A guide with neither keeps "Total", "Pago" and "Em aberto". Any other conta with an estorno keeps its rows plus "Estornado", after "Total".
- **"Estornos"** (every conta with one; after "Baixas"; not drawn otherwise), from `reversals[]` (`on, amount, reason, by_name, purchase_id, product_name, purchased_on`), oldest first: date, amount, the reason as the API gives it, who ("Sistema" when `by_name` is `null`), and on a guide the purchase as "{produto}, {data}" ("Produto removido" without a name), a link with `purchase:read`, never the producer's name. No action on any row. An estorno that took from several parcelas is one row.
- **"Baixas" doesn't list an estorno** (a row with `reversal`): it has no account and can't be estornado or corrected.
- **An "Estornada" guide** has no "Dar baixa" and no "Editar" (so no date to change).

**Notices of a guide** (`Alert`, `role="status"`), in this order:

1. The general one (`info`), which follows what is switched on (`guide_reversal_active` and `second_guide_active` of `GET /titles/{id}`), with "Ver os impostos retidos" for `purchase:read`:

| Guide | Text |
|---|---|
| both off | "Esta é a guia do mês: ela soma o imposto retido nas compras do mês. Cresce a cada compra e diminui se uma compra for desfeita antes de o mês ser pago. Se ela já foi paga e cresceu, o que falta é o que ainda se deve." and "O vencimento pode ser mudado à mão enquanto não houver baixa." |
| estorno on, second guide off | "Esta é a guia do mês: ela soma o imposto retido nas compras do mês. Cresce a cada compra. Se uma compra sai do mês antes de qualquer pagamento, o valor sai por estorno. Se ela já foi paga e cresceu, o que falta é o que ainda se deve." and "O vencimento pode ser mudado à mão enquanto nada foi pago." |
| both on | "Esta é a guia do mês: ela soma o imposto retido nas compras do mês. Enquanto nada foi pago, cresce a cada compra e, se uma compra sai do mês, o valor sai por estorno. Depois de qualquer pagamento ela não muda mais: uma compra nova do mês abre outra guia." and "O vencimento pode ser mudado à mão enquanto nada foi pago." |
| "Estornada", in place of the ones above | "Todas as compras desta guia saíram dela. Uma compra nova do mês abre outra guia." |

2. The waiting-for-note notice of `missing-notes.md`.
3. The difference (`warning`): "R$ 163,00 desta guia são de compras desfeitas ou que deixaram de reter o imposto depois do pagamento. O sistema não cria crédito nem desconta de outra guia: confira com o contador." With the second guide on and a payment in force, "Esta guia já tem pagamento e não muda mais." comes first; a guide whose payment was undone keeps the difference (AC-24) without that sentence.

## Totals (AC-39)

Dashboard, forecast, contas a pagar, and the category report come reduced from the API; the report's "Estornado" uses its existing column.

## States

| State | What the user sees |
|---|---|
| Loading | `Skeleton`: the heading and 3 rows; again, `opacity-60` and `aria-busy`. The conta keeps its own |
| Block failed | the API's message with "Tentar de novo", in the block; the list still works |
| Empty | block not drawn; the page's empty state stands |
| Forbidden, or a route the API doesn't have | no block; the rows without the conta's link (`withholdings.md`) |
| An API that doesn't send `reversals` | the estornos stay in "Baixas", as `title.md` describes |

## Phone and accessibility

- Below 1024 px each guide is a card: name (link, 44 px), badges, then the four figures as pairs, two per line on a phone and in one line from 640 px; the footer is a last card. Below 768 px "Estornos" rows are blocks: "Estorno de 10/12/2026" (`h3`), pairs below, purchase link 44 px. No horizontal scroll.
- `h2` "Guias do período" and "Estornos"; hidden captions "Guias do período" and "Estornos da conta"; the guide's name is the row header; the footer is a `tfoot`. Situation and mark are words with icons.

## Choices

- The block sits under the filters because it follows them.
- The four figures appear only when something left the guide, so ordinary contas don't change.
- "Estornos" has no actions and comes after "Baixas".
- The notice follows the switches, and the one of an "Estornada" guide replaces it, so no text promises what is off or no longer happens.
