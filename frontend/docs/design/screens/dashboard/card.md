# A card of the dashboard

**Not a route.** The unit of the grid in `home.md`, also shown as the **preview** in `card-editor.md` (the same component, so what the member sees while building is what the home shows). **Users:** any member. **Backlog:** #80 S1 (AC-4 to AC-8b, AC-11, AC-12, AC-14, AC-16).

Data: `GET /dashboard` (the stored card: title, width, format, formula) and `GET /dashboard/values` (`state`, `value`, `unit`, `warnings`, `harvests`, `lines`). The catalog (`GET /dashboard/catalog`) gives the names of products, accounts, and harvests that the card's filters mention in words.

## Anatomy

```
+------------------------------------------+
| Estoque · Soja                         ⋯ |   title (h3, the member's own words) and the menu
|                                          |
| 3.000,00 sc                              |   the value: large, tabular, unit after the number
| Safra atual: Soja 2026/27                |   the filters, in words (muted)
| Do estoque da companhia                  |
| [!] Atenção: este card combina ...       |   only when there is a warning
+------------------------------------------+
```

- `Card` with `CardHeader` (the title, `h3`, `text-sm font-medium`, whole below 1024 px and up to two lines on the grid, and the ⋯ `DropdownMenu`) and `CardContent`. No card inside a card, no shadow, a border (`design-system.md` 1).
- **The value** is `text-3xl font-semibold tabular-nums`, left-aligned in the card (as the counter card of "Avisos"), unit written after the number (7.2) or before it for R$ (7.1). A long value shrinks to the width of its card, on one line, down to 12 px, at once: the size of the number has no transition, also under reduced motion. Below that it is shortened with one decimal place ("R$ 1,2 tri", "9,9 bi", "3 mi", "182,3 mil"); the whole number stays for screen readers and in "Ver tudo". With larger text (200%) the short number goes on shrinking down to 12 px, and when not even that fits "…" takes its place, with "Ver tudo": a number is never cut. A line of a harvest does the same when its value is wider than the card.
- **The filters in words** (`text-sm text-muted-foreground`, one to three short lines, from the stored formula and the catalog's names), the member's reminder of what the number is:

| Filter | Words |
|---|---|
| account all / one | "Todas as contas" / "Conta: Banco do Brasil" |
| `due_until` | "Vencimento até 31/12/2026" / none: "Sem data limite" |
| product, harvest current + type | "Safra atual: Soja 2026/27" (the harvest the answer's `harvests` names) |
| harvest current, no type, with lines | no line of words; the lines name the harvests |
| harvest fixed | "Safra: Soja 2025/26" |
| `owner` | "Do estoque da companhia" / "Estoque de terceiros" |
| `unit` kg or t | "Em quilos" / "Em toneladas" (sc is the default and says nothing) |
| capacity with a product | "Capacidade de Soja, em sacas" / without: "Total em reais" |
| formula (two or more terms) | the readout of the formula, e.g. "Saldo das contas + A receber em aberto − A pagar em aberto" (`formula-bar.md`), as many lines as the size gives (below) |

- **Safra atual says which harvest it used (AC-8):** the single line "Safra atual: Soja 2026/27". A formula that used several lists every harvest: "Safras usadas: Soja 2026/27 · Milho safrinha 2027".

## Models by size

From 1024 px the card has the cells of its place (`home.md`, "The grid") and shows what fits, in this order: title, value, units warning, filters in words. Below 1024 px, and in the editor's preview, it shows everything.

| Element | Size | Shows |
|---|---|---|
| Número | from 3 × 2 | title, value, then the warning or the first line of the filters |
| Número e explicação | from 4 × 2 | title, value, the warning, and the filters or the calculation in words; one line each with 2 rows, 3 more for each row beyond |
| Safras | from 4 × 3 | one line per harvest, more as it grows |
| A state (no permission, failed…) | any | the sentence, then its help; "Tentar de novo" always. With 3 columns, "Editar card" stays only in the ⋯ menu and in "Ver tudo". In a card narrower than 7rem inside (3 columns with the text at 200%) the title has a row of its own, the icon leaves, the sentence takes two lines with "…", and "Tentar de novo" moves to "Ver tudo" |
| A card this version does not know | the size it has | its title and its sentence |

- **Nothing is cut in silence.** A line appears whole or not at all. When something doesn't fit, or a text is cut by its number of lines, the card shows "Ver tudo" (`Button` `link`, 24 px high, name "Ver tudo: {título}"), which opens a `Dialog` with the title and the whole content; focus returns to the button. If everything came to fit meanwhile, the button is gone and focus goes to the card's title. A screen reader reads the whole content in the card itself.
- The model is the richest that fits, or the member's choice (`model`) while it fits. The page of the card has the choice, "Modelo", when more than one fits its place.

### Past months (G10)

Only for a card whose every figure is the accounts' balance, the own stock or the lousa, never as a percentage, when the catalog's `reads` has `month_end` for each. A stock that shows one line per harvest has none, and neither has the stock of third parties. Every value is written in the unit of the card. The number comes from `GET /dashboard/values` and never waits for the rest, which is the answer of `POST /dashboard/charts/preview`.

| Element | Size | Shows, after the filters |
|---|---|---|
| Número e comparação (`number_comparison`) | from 4 × 3 | the value at the end of last month and the difference, in words |
| Número e gráfico (`number_chart`) | from 6 × 4 | "Últimos 6 meses" and the columns; "Ver tudo" always, with the table |

- The arrow beside the difference is gray: up or down is in the words, with no color and no judgement. There is no percentage.
- **Another number of today** in that answer (`value`) than the one on the card: the difference is left out, and the chart leaves out the month in progress ("Últimos 5 meses"). Both would contradict the number. The page asks for the history again once for each reading of the numbers, never in a loop. It compares today's number of the two answers, never the point of the current month, so money dated ahead does not make it ask again nor leave the month out.
- The note about money dated ahead comes before the difference, so it is not the line that hides behind "Ver tudo". It also shows when no month has a value yet.
- "Ver tudo" ends with "Os meses passados já contam as correções feitas até hoje." The card itself does not say it: it has no room for one more line.
- The value may have no unit (a balance divided by a balance): it is written with the card's format. A month with a division by zero says "Divisão por zero.", never "Sem valor".
- The request goes through the queue of the charts (`charts.md`), after the numbers.
- The figures are followed through functions and through the cards used. One without past months, or a card used that is gone, means none for the card.
- A wide amount shrinks to its line, down to 0.75rem.

| Past months | Text |
|---|---|
| Last month without an account or without a lousa, the first month included | Sem valor no mês passado. |
| Last month was zero | Fim de {mês}: R$ 0,00, and the difference |
| Last month too large to calculate | Fim de {mês}: Valor grande demais para mostrar. |
| Loading | a skeleton, under the number |
| Failed, or not known to this version | Não foi possível calcular os meses passados. · Tentar de novo |
| Without `transaction:read`, for a balance | the model is not offered; if it was lost meanwhile, "Sem permissão para ver os meses passados." |
| `money_dated_ahead` | O valor de hoje inclui lançamento ou abertura de conta com data depois deste mês. |

**Texts that wait for approval:** "Fim de {mês}: {valor}", "Não foi possível calcular os meses passados.", "Sem permissão para ver os meses passados.", "O valor de hoje inclui…", "Valor no fim do mês" (the column of the table), "Últimos 5 meses" (when the month in progress is left out), and "Sem valor nos meses passados." (in place of the columns when it is left out and no other month has a value, as with an account opened this month).

## Value formats (AC-7, ADR 0030 D5)

The API sends the value as a decimal string already rounded by the unit; the screen never rounds again and never uses a float (the digits are shifted and grouped as text).

| `unit` | Shown as | Example |
|---|---|---|
| `brl` | `Money`: "R$ 1.234.567,89"; negative "−R$ 1.234,56" with `text-destructive` | R$ 182.340,55 |
| `sc` | "3.000,00 sc" | 3.000,00 sc |
| `kg` | no decimals: "12.000 kg" | 12.000 kg |
| `t` | two decimals: "12,50 t" | 12,50 t |
| `product_unit` | two decimals and the product's `unit_label`: "480,00 L" | 480,00 L |
| `count` | no decimals, **no unit, no color**: "12" | 12 |
| `brl_per_sc` / `brl_per_kg` / `brl_per_t` | "R$ 128,50/sc" | R$ 128,50/sc |
| `none` (a ratio, or a mix of units) | the API's decimals, comma: "0,2534" | 0,2534 |

Card `format`: `auto` is the table above; `number` shows the number with the grouping and no unit; `integer` shows no decimals; `percent` shows the value × 100 with two decimals and "%" ("25,34 %"; `A ÷ B`, a ratio with 4 decimals, so the shift is exact). Q-H5 asks who applies `integer` and `percent` (the screen only shifts and groups the string; rounding must come from the API).

A value above what the browser keeps exact is "Valor muito grande" (7.12), the same component.

**"Saldos negativos (quantidade)"** is **informational** (decided 2026-11-26): a plain number like any `count` card, with no alert color, icon, badge, or warning words; nothing in the card says "problema" or "atenção". Its title is the member's (suggested "Saldos negativos (quantidade)"). It leaves out the harvests that are closed, like the notice in Estoque (user, 2026-12-27).

## One line per harvest in progress (AC-8a, Q-E)

When the answer has `lines` (a one-measure card on a grain product, "Safra atual", with no type chosen), the value area is a list of lines instead of one number:

```
+------------------------------------------------+
| Estoque · Milho                              ⋯ |
| Milho 2026/27                    1.200,00 sc   |
| Milho safrinha 2027                800,00 sc   |
| Do estoque da companhia                        |
+------------------------------------------------+
```

- A `ul`; each `li` is the harvest's name on the left (`text-sm`) and its value on the right, `tabular-nums`, `font-medium`, right-aligned, the unit after the number. Lines are in the API's order (start date, then name). **A harvest with no type is its own line**, named by the harvest's name (e.g. "Milho 2026/27" beside "Milho safrinha 2027").
- Separators are `border-b` hairlines, not boxes. No total row: summing the harvests is not what the card says (a total is a formula, which needs a type per term).
- On a phone the line is a block when the name and the value do not fit together: the name on top, the value below, right-aligned.
- A crop with no harvest in progress has **no line at all**, and the card is in `no_current_harvest` (below), never a line with "0".
- `Quantity`'s `title` shows kilos for sacas (7.2) as elsewhere.

## States (D6)

Every state keeps the title and the ⋯ menu (Editar, Remover), so a card that cannot be read is never stuck. The body is an icon (`aria-hidden`), a sentence, and, where noted, a button. Texts are in pt-BR and "approve" marks the ones the user has not seen yet (`texts.md`).

| `state` | Icon | Body | Notes |
|---|---|---|---|
| Loading (not a state of the API) | none | `Skeleton` of the value's size (one line; for a card with lines, two lines) | the title is real |
| `ok` | none | the value or the lines | |
| `no_permission` | `Lock` | one measure: "Sem permissão para ver este dado." · a formula (two or more terms): "Sem permissão para ver um dos dados deste card." | no value, no partial value (AC-14); **no button**: nothing the member does fixes it except asking an owner. A second line, muted, "Peça a um dono da companhia para liberar o acesso." (approve). The card comes back on its own when the permission returns (AC-16) |
| `unavailable` | `Ban` | "Este dado não está disponível agora." and, muted, "O produto ou a safra pode ter sido removido, ou falta a lousa do produto. Edite o card." (approve) | the API answers `reason` with `unavailable` (ADR 0030 D6, Delta 3, Q-H6): `not_found`, `no_board_price` with the `product_id` that has no lousa, the leaf's or another, `no_priced_purchase`, `no_priced_sale`, or `not_served`. For the two price codes the screen always shows "Nenhuma compra com preço nesta safra." / "Nenhuma venda com preço nesta safra." instead of the generic text (user 2026-12-24). The approved generic text above fits every other code. A screen may show the specific text instead: "Produto ou safra não encontrado." for `not_found`; "Falta a lousa de {produto}." for `no_board_price`, naming the product from the catalog's `products` (when it is not there: "Falta a lousa de um produto."). Button "Editar card" (`outline` `sm`) |
| `no_current_harvest` | `CalendarOff` | "Nenhuma safra em andamento" with no value | never shows another harvest (AC-8a). Muted: "Quando uma safra começar, o valor aparece aqui." (approve). No button: nothing to fix |
| `failed` | `TriangleAlert` | "Não foi possível calcular." | button "Tentar de novo" (`outline` `sm`) that reevaluates **this card only**; while it runs the button shows "Tentando…" and the card is `aria-busy` |
| `division_by_zero` | none | the value "—" (large) and "Divisão por zero." under it | never an error page; the other cards still show (AC-12). The "—" has the hidden text "sem valor" |
| `too_large` | `TriangleAlert` | "Valor grande demais para mostrar." | the arithmetic overflow of the formula, not the "dados demais" error of the whole panel |
| `busy` (503 of the whole read) | — | not a card state: the section handles it (`home.md`) | |

The state's text is the **card's own** text; a formula's state is decided by the API in the order of D6 (permission, unavailable, failed, no harvest in progress, arithmetic), so the card never shows a partial value.

## A card this version does not know (ADR 0030 D13.2)

A card is drawn as unsupported when the API answers `kind: "unsupported"`, and also when the screen itself does not fully know it: another `kind`, no `formula`, or a field, format, width, operation, filter or shape out of the ones above. One such card never stops the page or the other cards.

The same state answers a **value** the screen does not fully know, on the panel and in the editor's preview: an unknown state, reason, unit or warning, a missing list, a line without its harvest, a value that is not a decimal text, or an `ok` with nothing in it. That card keeps its title and its whole menu (Editar, Remover), because the card itself is known; only the body changes.

- The title, or "Card sem título" (approve) without one, "Card sem título (posição 2)" (approve) when two or more on the panel have none, the width it has, the icon `CircleHelp` (`aria-hidden`) and the text **"Esta versão do sistema não mostra este card. Recarregue a página. O card continua salvo."** (approved by the user, 2026-12-24). No value and no loading.
- Without a title the names read "Ações do card sem título", "Remover o card sem título?" and "Subir o card sem título", with the position too when there are two.
- Its ⋯ menu has only "Remover". It moves in "Editar" like the others.
- `/painel/{id}` of such a card shows its title, the same text and "Voltar ao dashboard", never the form. The same happens when the card becomes one while it is being edited in another tab; the draft is kept, and the focus goes to that title.
- Every save sends it back exactly as it was received. Removing it sends the cards without it and, for `kind: "unsupported"`, its id in `remove_unsupported`; without that id the API puts it back. "Card removido." shows only when the answer no longer has the card; otherwise the conflict dialog of `home.md`.

## The units warning (AC-11)

When `warnings` has `mixed_units`, the card shows, under the value and before the filters, a line with the icon `TriangleAlert` (`aria-hidden`) and the text **"Atenção: este card combina unidades diferentes (R$ e sc)."** in `text-sm`, color `warning-foreground` on the card's surface (the contrast of the `warning` text token, 6.9), never color alone. The value is shown without a unit (the API sends `unit: none`). The units are named `R$`, `sc`, `kg`, `t`, `R$/sc`, `R$/kg`, `R$/t`, "quantidade" (`count`), and the product's own label (for `product_unit`); three or more read "R$, sc e kg". The same sentence appears in the editor (`formula-bar.md`). It is a warning, not an error: the card still saves and still shows its value.

## The payroll notice

When `warnings` has `payroll_hidden` (interest paid and discounts obtained, for who has no payroll permission), the card shows, under the value, the text of the charts: **"Sem os gastos com pessoal: você não tem permissão para ver."** in `text-sm text-muted-foreground`. The value is of what the member may see.

## The contracts by value notice

When `warnings` has `contracts_by_value_left_out` (contracts to deliver, contracts to receive and uncovered, with an open contract by value that still lacks something: it has no sacas to count), the card shows, under the value and in the same style, **"Sem contar contratos por valor."**, also in a formula that uses one of them. The API sends its warnings only with `state: ok`: a formula that divides by "a entregar" while only contracts by value are open shows "Divisão por zero." alone.

## Card menu

⋯ `DropdownMenu`, `Button` `ghost` `icon` 36 px (44 px on a phone), `aria-label` "Ações do card {título}":

| Item | Does |
|---|---|
| Editar | goes to `/painel/{id}`; not on a card this version does not know |
| Remover | the `ConfirmDialog` of `home.md` |

No "duplicar" in S1 (not asked); if the user wants it, it is one more item that opens the editor with a copy.

## Components

`Card`, `DropdownMenu`, `Button`, `Skeleton`, `Tooltip` (only to show a cut text, never as the only place), `Money`, `Quantity`, the "Valor muito grande" form of 7.12. Feature-local: `DashboardCard`, `CardValue` (the format table above, one place), `CardLines`, `CardStateBody`, `CardFilterWords`, `UnitsWarning`. If another module needs the `unit` enum display (R$/sc, kg, t, count), `CardValue` is the one to promote to `components/shared` as `FigureValue` (request in the report).

## Accessibility

- The card is a `section` with `aria-labelledby` its `h3`. A screen reader reads the title, then the value and its unit in one phrase ("3.000,00 sc"), then the filter words, then the warning; with lines, the list ("lista, 2 itens: Milho 2026/27, 1.200,00 sc; …").
- States are words plus an icon; the icons are `aria-hidden`; "—" has the hidden text "sem valor".
- The retry button has the name "Tentar de novo: {título}" (the visible text stays "Tentar de novo").
- A refresh does not move focus and does not announce each card (the page's polite status does, once).
- Touch targets 44 px on phones, including the menu and the retry button.
- Contrast: the large value is `foreground`; muted lines are 4.5:1; the warning line uses the `warning` text token.

## Acceptance criteria covered

AC-4 (the card shows the value, its unit and the filters in words), AC-6 (a failing card alone), AC-7 (formats), AC-8, AC-8a, AC-8b (the harvest it used; lines; "Nenhuma safra em andamento"), AC-11 (the warning), AC-12 (division by zero), AC-14 and AC-16 (no permission, no partial value, the card stays), AC-2 item 9 (informational "Saldos negativos").
