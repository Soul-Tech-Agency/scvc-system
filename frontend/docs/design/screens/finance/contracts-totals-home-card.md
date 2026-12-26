# Card "Contratos: compra e venda" (Resumo)

**Replaced on 2026-12-26 by the user:** the home shows only the cards of the dashboard, so this card is not drawn; the same figures are in the list of contracts. The rest of this file is the record of the card as it was. See `screens/dashboard/home.md`.

**Route:** `/` ("Resumo", the page defined in `contract-signed-copies.md`, "The counter on the home") · **Layout:** App · **Users:** the owner or manager (what do I still have to deliver and receive?) · **Permission:** owner or `contract:read`; without it, no card and the page keeps its behavior (AC-11, AC-12) · **Company kinds:** grain merchant (situation of each product); farm (sale only) · **Backlog:** #70, slice 2 · **Panel of the list:** `contracts-totals.md` (same figures and words)

Rules: `docs/product/features/contracts-totals.md` (AC-4, AC-11, AC-12, AC-14, AC-16). Patterns: `design-system.md` 6.6, 6.7, 6.9, 7.2, 8, 10; page and sibling card: `contract-signed-copies.md`.

## Purpose

One look at the home tells the owner, per safra and product, whether there is still more to deliver than to receive or the opposite, with a way into the list already narrowed to that safra. It answers **only the second base** of the panel (what is still to deliver or receive, AC-4), in sacas; the contracted quantity and the R$ are one click away in the list. Reading writes nothing (AC-16).

## Layout

The card goes in the grid of the "Avisos" section next to "Contratos sem via assinada" (`md:col-span-2` on a wide grid: it carries rows; the counter card stays one column). Heading `h2`-level inside the card is an `h3` "Contratos: compra e venda" (the page's `h1` is "Resumo", the section's `h2` "Avisos"; the card is a `section` with `aria-labelledby`).

Desktop (grain merchant), up to 6 rows, newest safra first, then product name:

```
+---------------------------------------------------------------------------------------+
| Contratos: compra e venda                                                             |
| O que ainda falta entregar e receber nos contratos abertos.                           |
|                                                                                       |
| Soja · Soja 2025/26     A entregar 3.000,00 sc   A receber 2.500,00 sc                |
|                         [Mais venda do que compra]  faltam 500,00 sc    Ver contratos |
|-------------------------------------------------------------------------------------- |
| Milho · Milho 2025/26   A entregar 0,00 sc       A receber 1.200,00 sc                |
|                         [Mais compra do que venda] 1.200,00 sc sem venda  Ver contratos|
|                                                                                       |
| Ver todos os contratos                                                                |
+---------------------------------------------------------------------------------------+
```

- **A row = one safra and one product** (the situation is per product, AC-7). First line: the product and safra ("Soja · Soja 2025/26", `font-medium`), then "A entregar {x} sc" and "A receber {y} sc" (`tabular-nums`, the unit after the number; kilos in the `title`, 7.2). Second line: the situation badge and sentence of **the same base as AC-4** and the same table of cases as `contracts-totals.md` (`Mais venda do que compra` `warning` + "faltam {n} sc"; `Mais compra do que venda` `info` + "{n} sc sem venda"; `Equilibrado` `success`). The row's link **"Ver contratos"** (`Button` `link`, name "Ver contratos de Soja 2025/26") goes to `/comercial/contratos?safra={harvest_id}&produto={product_id}` (the list opens with its default **Abertos**, so the list the link opens agrees with the numbers; the filter chips show both filters). The whole row is not a link (as the counter card).
- **Limit and order (the designer's call, AC-11):** at most **6 rows** (safra × product), ordered by safra newest first, then product name; the same order as the panel (P-4). The footer link always reads **"Ver todos os contratos"** (`/comercial/contratos`) and, when rows were cut, a line before it says "Mostrando as 6 safras e produtos mais recentes." Six fits a phone screen, and a typical cerealista has one to three safras open.
- **A product with no open contract does not appear**: the read keeps a group that has only closed contracts (open figures at zero, `has_closed = true`, ADR 0011 amendment 1), so the card **skips every product whose `open.sale.contracted` and `open.purchase.contracted` are both zero** (a farm: sale only) and a safra left with no product. The rest of this bullet follows:
- **A safra with no open contract does not appear** (the card speaks of open contracts only; AC-11). Closed contracts are not here.
- **A removed safra or product** (empty name in the answer): the title reads "Produto removido · Soja 2025/26" or "… · Safra removida" and the row has **no "Ver contratos" link** (the list drops a removed id and would open unfiltered); the rule is in `contracts-totals.md`, "A safra or a product removed from the catalog".
- No R$ and no "Parcial" in the card: R$ is partial by rule, and a partial number on a summary is easy to misread; the list carries it with its note.

### Farm (AC-14)

Only sale: heading "Contratos de venda", one row per safra and product with "A entregar nas vendas {x} sc" and the link "Ver contratos"; **no "A receber", no situation badge, no purchase wording**. The row's link opens `/comercial/contratos?safra={id}&produto={id}` (the list on a farm shows only sale).

### Phone (360 px)

One column, the card full width; each row is a block (no columns):

```
+--------------------------------+
| Contratos: compra e venda      |
| O que ainda falta entregar e   |
| receber nos contratos abertos. |
|                                |
| Soja · Soja 2025/26            |
| A entregar   3.000,00 sc       |
| A receber    2.500,00 sc       |
| [Mais venda do que compra]     |
| faltam 500,00 sc               |
| [ Ver contratos ]  (44 px)     |
| ------------------------------ |
| Milho · Milho 2025/26 ...      |
| Ver todos os contratos         |
+--------------------------------+
```

Targets 44 px; text wraps, no horizontal scroll; the badge and its sentence stay together.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the card with its real heading and **two** `Skeleton` rows (the row's shape: a title line, two figures, a badge); no layout shift |
| Success | the rows above |
| No open contract (AC-11, **the designer's call: show**) | the card stays, with the icon `FileSignature` and "Nenhum contrato aberto." and the link "Ver contratos" (the list with closed ones is one click away). Why shown and not hidden: the page always carries the sibling counter for the same permission, so the owner reads "none" as an answer, not as a missing feature; and the card does not appear and disappear as the contracts are closed |
| Error | `Alert` `destructive` inside the card, "Não foi possível carregar os contratos." with "Tentar de novo" (retries only this card); **the page and the other cards never block** (as the counter). Focus stays on the button |
| No permission | no card, no heading, no gap in the grid; a member whose page has no card keeps today's redirect (`contract-signed-copies.md`). A 403 on the read after the permission was revoked removes the card on the next load |
| Another company's data | never counted; the read is scoped to the active company (AC-12) |
| Reload | the card reads again when the page gets focus, as the counter; old rows at `opacity-60`, `aria-busy="true"` while it runs |

Read only: nothing to submit, cancel, or confirm.

## Accessibility

- The card is a `section` with `aria-labelledby`; rows are an unordered list (`ul`/`li`), each `li` read as "Soja, safra Soja 2025/26: a entregar 3.000,00 sc, a receber 2.500,00 sc, mais venda do que compra, faltam 500,00 sc" through the visible words (no hidden duplicate).
- The link names carry the safra and product ("Ver contratos de Soja 2025/26"), so a list of links is not "Ver contratos" repeated.
- The badge is words plus icon; the card never uses color alone. Contrast of tokens (2.1).
- A reload from focus is silent; the card is not a live region. An error uses `role="alert"` inside the card.
- Reflow at 320 px and 400 % zoom: one column.

## Components

`Card` (`CardHeader`, `CardContent`), `Badge` (6.9), `Button` `link` and `ghost`, `Alert`, `Skeleton`, `Empty`-style line (icon + text, not the full `Empty`), `Quantity`, icons `FileSignature`, `TriangleAlert`, `Info`, `CheckCircle2`. Reuses `ContractsTotalsSituation` from `contracts-totals.md`. Feature-local: **`ContractsTotalsCard`** in `features/finance`, mounted by the Resumo page only for `contract:read`.

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open the home; get focus | reads the card | `GET /finance/reports/contracts-totals?status=open` (ADR 0011, the same read as the panel; the card uses `open.*.to_move`, `situation.to_move`, and `harvest_id`/`product_id` for the link) |
| Ver contratos (row) | goes to the list filtered | `/comercial/contratos?safra={id}&produto={id}` |
| Ver todos os contratos | goes to the list | `/comercial/contratos` |
| Tentar de novo | reloads the card | same call |

**From the answer (ADR 0011):** one read for the panel and the card, so "a entregar" and "a receber" are the position's AC-6 figures. The row's sentence comes from `situation.to_move`: `sale_over` → "Mais venda do que compra" with "faltam {difference} sc"; `purchase_over` → "Mais compra do que venda" with "{difference} sc sem venda"; `balanced` → "Equilibrado". If every product is skipped, or `groups` is empty, the card shows "Nenhum contrato aberto." A farm gets `situation: null` (`farm`) and the row shows only "A entregar nas vendas". No group (`groups: []`) is "Nenhum contrato aberto." The 6-row limit is applied by the screen to the answer's order (safra newest first, product by name).

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-11 (card per safra with open contracts, per product, situation on to deliver/receive in sacas, way to the filtered list; "Nenhum contrato aberto"; no card without permission; limit and order) | the rows, the link, the empty row, the limit |
| AC-12 (no permission, no card; another company never counts) | States |
| AC-14 (farm: sale only, no situation) | "Farm" |
| AC-4 (the wording of the situation on to deliver/receive) | the row's second line |
| AC-16 (reading writes nothing) | read only |

## Open points

- The card hides the R$ on purpose (partial by rule). If the PO wants the R$ on the home, it is one more line per row with the "parcial" mark and its line "{x} sc sem preço".
- The "6 rows" cap is a proposal; the PO or the user may prefer a different number.
