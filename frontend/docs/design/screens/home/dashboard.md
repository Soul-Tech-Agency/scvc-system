# Home dashboard (início): stock card, "Produtores devendo"

**Partial spec.** The full dashboard (#27, `docs/product/features/home-dashboard.md`) is not designed yet (design system 3.5 keeps `/` as a placeholder). This file holds only what feature #32 adds to the stock card, so the future full spec starts from it and the card's rules are not lost. Anything else about the dashboard (grid, other cards, customizing, charts) stays open until its own design task.

## Purpose, users, route

- **Purpose:** in the stock card, show how much grain each product holds and how much the producers owe ("Produtores devendo"), so grain owed doesn't hide inside a total (US-4).
- **Users:** the owner and the office clerk (desktop); the scale operator on a tablet.
- **Route:** `/` (Início). Card available with the owner role or `stock_balance:read`, both company kinds (home-dashboard AC-19).
- **API:** the stock summary read of `inventory` (`SummarizeStockUseCase`, route chosen by the backend): per grain product `total`, `own`, `partners` (net sums, grams) and `partners_owing` (grams, 0 or less). Totals only, no names (LGPD, home-dashboard decision 10). The frontend never pages through `GET /stock-balances` to compute these.

## Layout (card of one grain product)

```
+--------------------------------------------------+
| Soja                                  [Ver saldos]|
|   Total em estoque        2.450,0 sc             |
|   Próprio                 1.900,0 sc             |
|   De terceiros              550,0 sc             |
|   ----------------------------------------------|
|   Produtores devendo     -200,0 sc   [!] (red)   |
|   Ver quem deve                                  |
+--------------------------------------------------+
```

- **Rows:** "Total em estoque", "Próprio" (`owner_id` empty), "De terceiros" (every partner), each in sacas with one decimal (home-dashboard Q2, Q4), right-aligned, `tabular-nums`, unit always shown. They are **net sums**: a negative balance lowers them. Help under the total (`text-sm muted`, once per card): "Soma de tudo, descontando o que os produtores devem."
- **"Produtores devendo"** (new, AC-12): the sum of the partners' balances below 0, per product, in sacas with one decimal, with the minus sign, `text-destructive` and a `TrendingDown` icon (icon + sign + label: color is never the only signal). The `sr-only` reads "Produtores devendo: menos 200 sacas".
  - Shown **only when `partners_owing` is below 0**. When 0 the row is not drawn (no "0 sc" noise); the card then looks as before.
  - The link "Ver quem deve" opens `/estoque/saldos?product_id=&negativos=1` (the "Saldos negativos" filter of `balances.md`) only for the owner or `stock_balance:read` (already required by the card). Names and details live on that list, never in the card.
- One card per grain product when the user's layout shows several; the same rows in a compact "list" card (one line per product: product, total, and a `Badge` `destructive` "Devendo -200,0 sc" when owing).
- Only products of category Grãos are shown (home-dashboard AC-22: no metric for inputs). The own stock can also be negative; it is shown inside "Próprio" with the sign and `text-destructive`, with no separate row.

## Fields and data

| Row | Label | API field (summary) | Format |
|---|---|---|---|
| Total | Total em estoque | `total` | grams / 60.000, 1 decimal, `sc`; sign when negative |
| Own | Próprio | `own` | same |
| Third parties | De terceiros | `partners` | same |
| Owing | Produtores devendo | `partners_owing` (<= 0) | same, `text-destructive`; hidden when 0 |

## Actions

- "Ver saldos" (card header): `/estoque/saldos?product_id=`.
- "Ver quem deve": `/estoque/saldos?product_id=&negativos=1`.
- "Atualizar" and the 5-minute refresh are the dashboard's (home-dashboard decision 9), not this card's.

## States

| State | Text |
|---|---|
| Loading | `Skeleton` rows |
| No grain in stock | "Nenhum grão em estoque." (home-dashboard AC-21) |
| Error | `ErrorState` inside the card, "Tentar de novo" |
| No permission | the card is not offered (it is not an error state) |
| Nobody owes | the "Produtores devendo" row is absent |

## Responsive and accessibility

- 360 px: one card per row, full width; the numbers keep `tabular-nums` and right alignment; the links are 44 px targets.
- Contrast of `text-destructive` on the card background is at least 4.5:1 in light and dark; the minus sign and the label carry the meaning too.
- The card is a `region` with the product name as its label; the rows are a `<dl>`.

## Acceptance criteria covered

[negative-grain-balance](../../../../../docs/product/features/negative-grain-balance.md) AC-12 (net sums and `partners_owing`), N10; [home-dashboard](../../../../../docs/product/features/home-dashboard.md) AC-19, AC-21, AC-22. US-4.

## Questions

- Q-N4 (open until the full dashboard is designed): where does the "Produtores devendo" row sit when the user's saved layout shows only a list card? Proposed: the badge above. Confirm when the full dashboard is designed.
