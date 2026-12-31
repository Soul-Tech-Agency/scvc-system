# Barra de cobertura do contrato (coluna "Cobertura" da lista)

**Route:** none of its own: the cell "Cobertura" of `/comercial/contratos` (`contracts.md`) · **Layout:** App · **Users:** the grain buyer and the clerk (what is still without a purchase or a destination), the owner or manager · **Permission:** the list's (`contract:read`); no action of its own · **Company kinds:** grain merchant only (a farm has no "Cobertura" column, `contracts.md`) · **Backlog:** #63, slice 1 (AC-1 to AC-6, decision D1: bar plus short text)

Rules: `docs/product/features/contract-and-partner-improvements.md` (AC-1 to AC-6, D1), `backend/crates/finance/docs/contracts.md` (ContractLink: `covered`, `uncovered`; "links together never exceed the contract's quantity, on either side"), `docs/product/discovery/contracts-partners-2026-11.md` (a). Patterns: `design-system.md` 6.9, 7.2, 10; the delivery bar of the same row (`contracts.md`, "Entregue").

## Purpose

Today the cell reads "Coberto 0,00 sc de 1.000,00 sc": the eye compares two numbers and a zero looks broken. The cell now answers at a glance **how much of this contract is tied to contracts on the other side**: a bar filled to `covered ÷ quantity`, and under it the short text. It is the same figure as before in the same unit (sacas), drawn better. It writes nothing. It is **not** the "Situação" of the totals block (#70: "Mais venda / Mais compra", all contracts together) and not the delivery bar ("Entregue").

## Anatomy

One block, in this order, aligned to the right like the other numeric columns of the table:

```
[=====-----------]      <- bar, 6 px, track bg-muted, fill see "Colors"
250,00 de 1.000,00 sc · 25%      <- text, text-sm, tabular-nums
```

- **Bar:** `span` 6 px high (`h-1.5`, as "Entregue"), `rounded-full`, full width of the cell up to `max-w-48` (12 rem), track `bg-muted` with `ring-1 ring-inset ring-border` (so the empty track is visible against the row and in forced colors), fill inside it. The same feature-local component serves both bars; the coverage one takes its own fill color.
- **Text:** `text-sm tabular-nums`, one line when it fits, otherwise it wraps by line (never by digit). The unit follows the number ("sc", with "sacas" in the accessible label). The kilos stay where they are today: the `title` of the text (7.2); the title is never the only carrier.
- **Fill width:** the whole percent rounded **down** (AC-4), so the bar is never full while something is uncovered; a covered quantity under 1% still draws a minimum visible fill of 4 px. The fill does not animate (no motion to disable).
- **Component:** `ContractCoverage` (feature-local, `features/finance`), props `covered`, `quantity`, `kind` (the words depend on it), and `unit` (see Q1). It reuses `Quantity`. Nothing goes to `components/shared/` until Q2 is answered.

## States and texts

Words per kind (the glossary vocabulary, AC-6): sale contract "Coberto" and "Descoberto"; purchase contract "Com destino" and "Sem destino". The percentage is `floor(covered × 100 ÷ quantity)`.

| State | Condition | Bar | Text under it |
|---|---|---|---|
| Empty (AC-2) | `covered` = 0 | track only, no fill | sale **"Nenhuma cobertura"**; purchase **"Sem destino"** (never "0,00 sc de …") |
| Partial (AC-1) | 0 < `covered` < `quantity` | fill to the floored percent (min 4 px) | **"250,00 de 1.000,00 sc · 25%"**; under 1%: "5,00 de 1.000,00 sc · menos de 1%" |
| Full (AC-3) | `covered` = `quantity` (`uncovered` = 0) | full, fill in the "done" color | sale **"Coberto · 1.000,00 sc"**; purchase **"Com destino · 1.000,00 sc"** (no percentage: 100% is the word) |
| Above the contract | `covered` > `quantity` (the API never allows it: links together cannot pass the quantity; drawn only if old or inconsistent data arrives) | full, fill in `warning` | **"Ligado acima do contrato"** with `TriangleAlert`, then "{covered} de {quantity} sc"; no percentage |
| No quantity | `quantity` missing or 0 (not expected: the API requires > 0) | no bar | an em dash "—" (`text-muted-foreground`) |
| Closed contract | `status` closed | same as above, same colors | same text; the figure is the coverage the contract ended with |

The partial state carries no status word in the visible line: "250,00 de 1.000,00 sc" says what is covered, and the empty and full states carry the words. The accessible label (below) always carries the word for the kind.

## Colors (tokens, light and dark)

| Part | Token | Why |
|---|---|---|
| Track | `bg-muted` + `ring-border` | same family as the delivery bar |
| Fill, empty to partial | `bg-info` | blue, so that two bars side by side in one row ("Entregue" in `bg-primary` green, "Cobertura" in blue) are never read as one measure; `info` is the "has destination" family of the totals (6.9) |
| Fill, full | `bg-success` | the contract is done on this axis |
| Fill, above | `bg-warning` | an anomaly |

All four exist as tokens with a dark value (`--info`, `--success`, `--warning` in `globals.css`); no hex and no new token. Non-text contrast: the fill against the track is at least 3:1 in both schemes (info 0.46 on 0.96 in light; 0.78 on the dark track), and **nothing depends on it**: the text under the bar says the same (1.4.1, 1.4.11). Forced colors: the fill sets `forced-colors:bg-[Highlight]` and the ring keeps the outline.

## Accessibility

- The bar is `role="img"` with `aria-label` "Cobertura: 250,00 de 1.000,00 sacas, 25%" (sale: "Coberto"; purchase: "Com destino"). Examples: "Nenhuma cobertura, 0,00 de 1.000,00 sacas" · "Coberto: 1.000,00 de 1.000,00 sacas, 100%" · "Ligado acima do contrato: 1.200,00 de 1.000,00 sacas". The visible line under it is `aria-hidden="true"` so a screen reader does not read the same figures twice; sighted users read the line, and the label is the same sentence in words (AC-5). `meter` and `progressbar` are not used: this is a share, not a task's progress.
- Meaning never depends on color: the words, the figures and the percentage are text; the "above" state also has an icon.
- The row's name is its first column (the link), so the label is read in context: row, then "Cobertura: …".
- Text at 200% and 400% zoom wraps; nothing is clipped; no `title`-only information.
- Reduced motion: nothing moves.

## Responsive

- **From 1280 px:** the column "Cobertura" as in `contracts.md`; bar at most 12 rem, text under it, right-aligned.
- **768 to 1279 px:** "Cobertura" and "Margem bruta" share one cell: the coverage block on top, then the label "Margem bruta" and the margin; the bar takes the cell width up to 12 rem.
- **360 px** (the list item), the line "Cobertura" replaces "Coberto 500,00 sc": the label "Cobertura" in `text-muted-foreground`, the bar at the full width of the item, the text under it, left-aligned. No horizontal scroll.

```
+--------------------------------+
| 004/2026 · Empresa B        [..]|
| [Venda] [Aberto]                |
| Soja · Soja 2025/26             |
| 10.000,00 sc · R$ 65,00 / sc    |
| A prazo · 30 dias               |
| Entregue 0,00 de 10.000,00 sc   |
| Cobertura                       |
| [==-----------------------]     |
| 500,00 de 10.000,00 sc · 5%     |
| Margem bruta R$ 5,00 / sc       |
| [Parcial]                       |
+--------------------------------+
```

## Open questions for the user (not decided here; the design fits either answer)

- **Q1, unit: sacas (as designed, it is today's `covered`/`quantity`) or R$?** The component takes the unit as a prop. In R$ the text would read "R$ 12.500,00 de R$ 65.000,00 · 25%" (with the "parcial" rule of `contracts-totals.md` if a contract is not fully priced) and the label would say "reais"; the bar, the states, the words and the colors do not change. A bar in R$ needs a covered **value** the API does not give today (the backend reads `covered` in grams), so it is a different feature; with R$ the percent could differ from the sacas percent when prices differ, which the text must make clear. Marked as Q1; the spec above is in sacas.
- **Q2, where else?** The component is written for the list. If the answer is yes for the **contract page** (`contract.md`: a wider bar, `max-w-md`, the same text, in the block that already shows the links) and for the **position of the harvest** ("Cobertura das vendas", `harvest-position.md`: there the figure is per product and sums contracts, so it would be a different rule, `uncovered` of the product), each is a short follow-up delta with its own wording; nothing in this spec blocks it.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (bar to `covered ÷ quantity`, figures and percentage) | Anatomy; partial |
| AC-2 (empty: "Nenhuma cobertura" / "Sem destino") | the empty row |
| AC-3 (full: "Coberto" / "Com destino") | the full row |
| AC-4 (percent rounded down, 100% only when `uncovered` = 0) | Anatomy, fill width; partial under 1% |
| AC-5 (role and label "X de Y sacas, Z%", not color alone, kilos in the tooltip) | Accessibility; text `title` |
| AC-6 (phone, vocabulary) | Responsive; the words per kind |

**To QA:** the six states in both kinds, 99,6% reading 99% with a bar short of full, a covered quantity under 1%, the accessible label of each state, 360 px without a sideways scroll, dark mode and forced colors.
