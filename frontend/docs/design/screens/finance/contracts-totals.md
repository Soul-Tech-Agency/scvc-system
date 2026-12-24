# Totais dos contratos (painel da lista)

**Route:** `/comercial/contratos` (a block of `contracts.md`, not a route) · **Layout:** App · **Users:** the owner or manager of a cerealista (do I have more purchase or more sale contracted?), the clerk who today adds the rows by hand; the farm owner (how much of my safra is sold in contract) · **Permission:** owner or `contract:read`, the same as the list; the block has no action of its own · **Company kinds:** grain merchant (sale, purchase, situation); farm (sale only, no situation) · **Backlog:** #70, slice 1 · **Home card:** `contracts-totals-home-card.md` (slice 2)

Rules: `docs/product/features/contracts-totals.md` (AC-1 to AC-10, AC-12 to AC-16 are this screen; the decisions Q-1 to Q-7 and the R$ rule), `backend/crates/finance/docs/contracts.md`, `docs/product/features/harvest-position.md` (AC-6: the same "a entregar" and "a receber"). Patterns: `design-system.md` 6.6, 6.7, 6.9, 6.26, 7.1, 7.2, 7.12, 8, 10.

## Purpose

The list shows one contract per row. This block answers the owner's question before the rows: **how much is contracted to sell, how much to buy, and which side is bigger right now**, per safra and product, in three bases side by side: the contracted quantity, what is still to deliver or receive, and R$. It reads; it writes nothing (AC-16). It is **not** the coverage bar of a contract (#63, `contract.md`): that one is "Coberto/Descoberto" by links; this one is "Mais venda/Mais compra" by totals (AC-15).

## Where it sits

Between the filter bar (with its chips) and the table, because the filters narrow it (AC-8). Order on the page: `PageHeader`, `FilterBar`, chips, **totals block (one collapsed line by default, next section)**, table, pager. It is one `section` with the heading **"Totais dos contratos"** (`h2`, `text-lg`) and, under it, one line of `text-muted-foreground`: "Soma de todos os contratos do filtro, com ou sem ligação entre eles. A cobertura de cada contrato, por ligações, está na coluna «Cobertura»." (cerealista) / "Soma dos contratos de venda do filtro." (farm).

## Collapsed by default: one summary line with "Ver totais" (decided by the user, 2026-11-05)

The user chose option (c) of the filters report: the block no longer pushes the table down. On arrival, and after every filter change, it is **one line**; the full block of "Layout" below is what "Ver totais" opens. Nothing else of this spec changes (data, groups, rules, call).

### Closed (default)

```
+-------------------------------------------------------------------------------------------------------------+
| Totais dos contratos   Venda 4.500,00 sc · Compra 3.500,00 sc · Mais compra do que venda      [ Ver totais v ] |
+-------------------------------------------------------------------------------------------------------------+
| (table)                                                                                                      |
```

- **Container:** one `section` `aria-labelledby` its heading, `rounded-md border bg-card px-4`, **44 px high** (`min-h-11`) on desktop and phone, `gap-3`, `mb-4`. It replaces the 80 px block (140 px with the error), so the table starts about **60 px higher** at 1440 × 900 when the bar is one line. No new token: `border`, `bg-card`, `text-muted-foreground`.
- **Heading:** "Totais dos contratos" stays an `h2`, now `text-sm font-medium` (the `text-lg` is for the open block); the helper sentence ("Soma de todos os contratos do filtro…") is shown only when open.
- **Summary text** (`text-sm text-muted-foreground`, `tabular-nums` figures, one line, `truncate` with `title` on desktop; the full text is also the button's description):
  - **One product in the filter result** (one product block): that product's line, the same words as the closed safra line ("Venda 4.500,00 sc · Compra 3.500,00 sc · Mais compra do que venda"; the product name prefixes it only when the filter has no `Produto`: "Soja: Venda…"). With a situation the word is the same text-and-icon badge of 6.9 reduced to words ("Mais compra do que venda"), never color alone. Farm: "Venda 4.500,00 sc".
  - **More than one product or safra:** no figure is added across products (sacas of two products are never summed): **"{n} produtos em {m} safras"** (singular: "1 produto em 1 safra"). The figures wait in "Ver totais".
  - **"Situação: Encerrados":** the closed lines, with no "Encerrados" prefix, as the open block (the chip says it).
- **Trigger:** `Button` `ghost` `sm` "Ver totais" with `ChevronDown`, at the end of the row; `aria-expanded="false"`, `aria-controls` the content id. Accessible name "Ver totais dos contratos". It is the only control of the row; the row itself is not clickable.

### Open

The row stays as the header of the block (same height, the summary text is replaced by nothing: the figures are below), the trigger reads **"Ocultar totais"** with `ChevronUp`, `aria-expanded="true"`, and under it comes the content of this spec (helper line, safra groups, tables), inside the same `section` with the border continuing (`rounded-md border`, content `px-4 pb-4`). Opening **pushes the table down** (no overlay, no focus trap, no scroll jump: the row keeps its position). The first safra group is open and the others closed, as in "Layout".

- **Memory:** open or closed is local state, **remembered while the page is open** (as the safra groups) and **not** in the URL; every new arrival on the page starts closed. Changing a filter, paging or sorting does **not** reset it: a user who opened it keeps it open while filtering.
- **Height:** the open block is the one of "Layout"; the bar and the closed line together are what 6.26a budgets (bar 40 + chips + this 44).

### Keyboard and focus

`Tab` reaches the trigger once (after the filter chips and "Limpar filtros", before the table); `Enter` and `Space` toggle; focus **stays on the trigger** after toggling (never moves into the content or the table); `Esc` does nothing. Closing hides the content with `hidden`, so its safra triggers, "Tentar de novo" and links leave the tab order; opening adds them after the trigger, in reading order. The toggle is **not announced** by a live region (`aria-expanded` is the state); the data reload is not announced, as in "States and texts".

### Phone (360 px)

The row grows to two lines, **at most 88 px**: line 1 the heading (`h2`) with the trigger at the end (44 px target, label "Ver totais" / "Ocultar totais", chevron); line 2 the summary text, **wrapping up to 2 lines** (`line-clamp-2` with the full text as `title` is not enough on touch, so the full text is in the open block's first lines; a clamped summary never hides the situation word: the situation comes first on a phone, "Mais compra do que venda · Venda 4.500,00 sc · Compra 3.500,00 sc"; a product prefix stays before it, "Soja: Mais compra do que venda · Venda…"). Open: the content is the phone lists of "Phone (360 px)"; no horizontal scroll, reflow 10 holds at 320 px and 400 % zoom.

### States of the closed row

| State | What the row shows |
|---|---|
| Loading, first | the heading, a `Skeleton` in place of the summary text (one line, 220 px; phone: 2 lines of 60 % and 40 %), and the trigger **enabled**: opening during loading shows the one skeleton product block of "States and texts" |
| Loading, again | the old summary at `opacity-60`, `aria-busy="true"` on the `section`; trigger enabled |
| Empty, nothing in the filter | "Nenhum contrato · Venda 0,00 sc · Compra 0,00 sc" (farm: "Venda 0,00 sc"); trigger still opens the zero block |
| "Situação: Abertos" and only closed contracts | "Nenhum contrato aberto" |
| Error | the row stays 44 px: `AlertCircle` + "Não foi possível carregar os totais." in `text-destructive` (text, not color alone) and **"Tentar de novo"** (`Button` `outline` `sm`, "Tentando…" and disabled while it runs) **in place of** "Ver totais"; no destructive `Alert` block, so an error never costs 140 px. Focus stays on the button; on success it goes to the trigger "Ver totais". The list keeps working. **Phone:** the two lines of the closed row, at most 88 px: line 1 the heading and "Tentar de novo" (44 px), line 2 the icon and the message; never heading, message and button on three lines. At 320 px the heading may wrap |
| No contract at all, no filter | the row is not drawn (the list's empty state is the answer) |
| No permission / 403 | as in "States and texts" (`ForbiddenState`, no half page) |

### Dark and contrast

Only semantic tokens; in dark `bg-card` and `border` follow the theme, summary text is `text-muted-foreground` (4.5:1 on `bg-card` in both themes, `tokens-color.md`), the error text `text-destructive` with its icon, the focus ring `ring` on the trigger (3:1 against the card). Capture list for QA: closed, open, error, loading, empty at 1440 × 900 and 360 × 800, light and dark.

### Acceptance (new, on top of AC-1 to AC-17)

- On arrival the block is one line of 44 px and the first table row is not pushed by the figures; "Ver totais" opens the full block, "Ocultar totais" closes it, and the same state survives a filter change.
- The line never adds sacas of two products; it names the number of products and safras instead.
- Error and loading never grow the line.
- Keyboard: one tab stop, Enter and Space, focus stays on the trigger, hidden content is out of the tab order.

## Layout

Grouping (Q-2): one **group per safra** (`h3` = the safra, "Soja 2025/26"), and inside it one **product block** (`h4`, "Soja") that holds its own table. Sacas or reais of two products are never added; the situation is per product (AC-7). A safra group is a `Collapsible`; **the first group (newest safra) is open and the others closed** when more than one safra shows; a closed group keeps **one summary line per product**, prefixed with the product name, under its heading ("Milho: Venda 4.500,00 sc · Compra 3.500,00 sc · Mais compra do que venda"), so nothing is hidden without a word. The closed group's line uses **the same words as the collapsed row of the block** for the same product, in every state: with "Situação: Abertos" and a product that has only closed contracts it reads **"{Produto}: Nenhum contrato aberto"** (never "Venda 0,00 sc · Compra 0,00 sc · Compra e venda equilibradas": zeros with no open contract are not a situation, and an empty result never carries a situation word); with "Situação: Encerrados" it is the closed lines. One line per product, not per safra, because sacas of two products are never added; the line carries the situation of the contracted base only. With `Situação: Encerrados` the line shows the closed quantities, and its wording is a decision: **it carries no "Encerrados" prefix**, because the filter chip and the open block of the same page already say which section is shown; if QA or the user reads the figures as open ones, the follow-up is the prefix "Encerrados: Venda … · Compra …" (small, additive). With a `Safra` filter active, the one group is open.

Desktop, grain merchant, the example of the feature with **"Situação: Todos"** (so the "Encerrados" lines show; with "Abertos" they are absent, AC-17; Soja 2025/26, open and closed contracts; the R$ figures follow the proposed R$ rule):

```
+----------------------------------------------------------------------------------------------------------+
| Totais dos contratos                                                                                     |
| Soma de todos os contratos do filtro, com ou sem ligação entre eles. A cobertura de cada contrato, por   |
| ligações, está na coluna «Cobertura».                                                                    |
| v Soja 2025/26                                                                                           |
|   Soja                                                                                                   |
|   +--------------------------------------------------------------------------------------------------+   |
|   |                  Contratado            A entregar / a receber    Em R$                           |   |
|   | Venda            4.500,00 sc           3.000,00 sc               Contratado: R$ 490.800,00 parcial|   |
|   |                  270.000 kg            180.000 kg                  (!) 400,00 sc sem preço        |   |
|   |                                                                  A entregar: R$ 310.800,00 parcial|   |
|   |                                                                    (!) 400,00 sc sem preço        |   |
|   | Compra           3.500,00 sc           2.500,00 sc               Contratado: R$ 172.500,00 parcial|   |
|   |                  210.000 kg            150.000 kg                  (!) 2.000,00 sc sem preço      |   |
|   |                                                                  A receber: R$ 57.500,00 parcial  |   |
|   |                                                                    (!) 2.000,00 sc sem preço      |   |
|   |--------------------------------------------------------------------------------------------------|   |
|   | Situação         [Mais venda do que    [Mais venda do que        Só em sacas: o R$ de venda e o    |   |
|   |                   compra]               compra]                  de compra ficam lado a lado.      |   |
|   |                  1.000,00 sc           faltam 500,00 sc                                            |   |
|   +--------------------------------------------------------------------------------------------------+   |
|   (!) R$ parcial: conta só as sacas que já têm preço. O que está «sem preço» fica de fora das duas       |
|       pontas e muda quando o preço é fixado.                                                             |
|   Encerrados (não entram na situação)                                                                    |
|     Venda   0,00 sc · R$ 0,00            Compra   800,00 sc · R$ 91.200,00                               |
| > Milho 2025/26   Venda 0,00 sc · Compra 1.200,00 sc · Mais compra do que venda       (closed group)    |
+----------------------------------------------------------------------------------------------------------+
```

- **The table** is a real `table` (`Table` parts) with a visually hidden `caption` ("Totais de {produto} na safra {safra}: venda, compra e situação"), column headers `th scope="col"` (Contratado, A entregar / a receber, Em R$) and row headers `th scope="row"` (Venda, Compra, Situação). It sits in a `div` with a `border` and `rounded-lg` (6.1), no card inside a card; the product block is the card.
- **Quantities** are sacas first, kilos under (7.2, finance); `tabular-nums`, right-aligned; the unit always follows the number; kilos in `text-muted-foreground text-xs`. **Money** uses `Money` ("R$ 490.800,00"). A figure too large to compute reads **Valor muito grande** (7.12) with its tooltip.
- **Column "A entregar / a receber"**: the row Venda is "a entregar" and the row Compra is "a receber"; the cell carries the small word ("a entregar", "a receber") in `text-muted-foreground` under the number so the row does not need the header alone. Same figures as AC-6 of the harvest position (AC-2).
- **Column "Em R$"** has two lines per row, each labelled: for Venda "Contratado" and "A entregar", for Compra "Contratado" and "A receber" (the R$ of the contracted quantity and the R$ of what is still to move, AC-5). Each partial value carries the word **parcial** (`text-muted-foreground`, not only a tooltip) and, under it, the line "{x} sc sem preço" with `AlertCircle` in `text-warning` (the mark of 6.24). A value with nothing unpriced has neither word nor line (AC-5: "without a partial part the mark is absent").
- **The row Situação** (the answer, so it is the heaviest row: `bg-muted/40`, `font-medium`): in the first two columns (contracted; to deliver/receive) a `Badge` with an icon and the words, and under it the figure in `text-base font-semibold tabular-nums`:

| Case | Badge (6.9) | Under it |
|---|---|---|
| Contracted, sale above purchase (AC-3) | **Mais venda do que compra** · `warning` · `TriangleAlert` | "{n} sc" |
| Contracted, purchase above sale (AC-3) | **Mais compra do que venda** · `info` · `Info` | "{n} sc" |
| Contracted, equal (AC-3) | **Compra e venda equilibradas** · `success` · `CheckCircle2` | none |
| To move, sale above purchase (AC-4) | **Mais venda do que compra** · `warning` · `TriangleAlert` | "faltam {n} sc" |
| To move, purchase above sale (AC-4) | **Mais compra do que venda** · `info` · `Info` | "{n} sc sem venda" |
| To move, equal (AC-4) | **Equilibrado** · `success` · `CheckCircle2` | none |
| R$ (decision A, 2026-11-03) | **no badge and no difference line**: the cell says "Só em sacas" (`text-muted-foreground`), so the owner reads the R$ of sale and of purchase side by side and the comparison only in sacas. The screen never subtracts reais | none |

  In the R$ column there is **no situation and no difference** (decision A of the user, 2026-11-03): the sale value and the purchase value stand side by side in their own rows, each with its "parcial" mark, and the comparison exists only in sacas. The colors of the sacas bases follow the harvest position (6.9: "Faltam X sc para cobrir as vendas" is `warning`, "X sc sem destino" is `info`), so the owner reads one language. **Color is never the signal**: the sentence and the icon are. The two sacas cells may point in different directions (AC-6); each is its own sentence and none replaces another, and the R$ cell is a note, not a third sentence. For a screen reader the Situação cell reads in order: "Mais venda do que compra", "faltam 500,00 sc" (QA tests these texts, which are AC-3 to AC-5 without the colon).
- **"Encerrados"** (Q-3), under the table inside the product block: heading `text-sm font-medium text-muted-foreground` "Encerrados", the helper "Não entram na situação." and two lines "Venda {x} sc · R$ {y}" and "Compra {x} sc · R$ {y}" (the contracted quantity and its value). Same partial rule: a closed contract still a fixar shows "parcial" and "{x} sc sem preço" there too. A zero is written ("0,00 sc · R$ 0,00"), as AC-1 shows.
- **The line about the sections** (per product block, only with "Situação: Abertos" and `has_closed = true` for that product, ADR 0011 amendment 1): `text-sm text-muted-foreground`, "Os contratos encerrados aparecem em «Situação: Todos» ou «Situação: Encerrados»." It states a fact and carries no link. `has_closed` ignores the Situação filter and respects all the others, so the line never promises closed contracts the other filters would hide.
- **The note "R$ parcial"** (below the table; a plain `text-sm` line with `AlertCircle` in `text-warning`, not an `Alert`, to avoid an alert box per block) appears **only when some figure of that block is partial**: "R$ parcial: conta só as sacas que já têm preço. O que está «sem preço» fica de fora das duas pontas e muda quando o preço é fixado." It is the visible text behind the `title` of every "parcial" word. One line "Os valores são brutos: sem Funrural, frete, secagem nem comissões." closes the **panel** once (as 6.24's note), not each block.

### Why there is no situation (`situation_unavailable`, one text per reason)

When the server answers `situation: null`, the Situação row is not drawn and the reason decides the note under the table:

| `situation_unavailable` | Note (plain `text-sm text-muted-foreground`, icon `Info`) |
|---|---|
| `kind_filter` | **"Situação indisponível com o filtro de tipo"** (the text of AC-8(a)) |
| `closed_only` (Situação: Encerrados) | **"Situação indisponível: o filtro mostra só contratos encerrados."** |
| `farm` | **no note**: the farm never had a situation (AC-14), so there is nothing to explain; see "Farm" |
| `null` | the Situação row is drawn |

### Farm (AC-14)

Only the sale side; **no Compra row, no Situação row, no situation badge**. The product block shows, side by side, the same three columns without the Compra and Situação rows:

```
|   Soja                                                                       |
|   +----------------------------------------------------------------------+   |
|   |                  Contratado        A entregar         Em R$          |   |
|   | Venda            4.500,00 sc       3.000,00 sc        Contratado: R$ 490.800,00 parcial |
|   |                  270.000 kg        180.000 kg           (!) 400,00 sc sem preço         |
|   |                                                       A entregar: R$ 310.800,00 parcial |
|   +----------------------------------------------------------------------+   |
|   Encerrados   Venda 0,00 sc · R$ 0,00                                        |
```

Labels: the row "Contratos de venda", the column "A entregar nas vendas". The helper under the heading is "Soma dos contratos de venda do filtro. A posição da safra mostra o que falta vender." with the link "Ver posição da safra" to `/comercial/posicao-da-safra?safra={id}` only for owner or `finance_report:read`. The farm does not read purchase contracts, so the block does not mention them.

### Phone (360 px)

The three columns do not fit (numbers like "R$ 490.800,00" need ~95 px). Below 768 px the table is replaced by **one list per base**, in the same order and words, never a horizontal scroll (reflow 10):

```
+--------------------------------+
| Totais dos contratos           |
| v Soja 2025/26                 |
|   Soja                         |
|   Contratado                   |
|    Venda      4.500,00 sc      |
|    Compra     3.500,00 sc      |
|    [Mais venda do que compra]  |
|    1.000,00 sc                 |
|   --------------------------   |
|   A entregar / a receber       |
|    Venda      3.000,00 sc      |
|    Compra     2.500,00 sc      |
|    [Mais venda do que compra]  |
|    faltam 500,00 sc            |
|   --------------------------   |
|   Em R$                        |
|    Venda      R$ 490.800,00    |
|    parcial · 400,00 sc sem preço|
|    Compra     R$ 172.500,00    |
|    parcial · 2.000,00 sc sem preço|
|   A entregar / a receber (R$)  |
|    Venda      R$ 310.800,00    |
|    Compra     R$ 57.500,00     |
|    A situação é só em sacas.   |
|   Encerrados                   |
|    Venda 0,00 sc · R$ 0,00     |
+--------------------------------+
```

- Each base is a `dl` (`dt` Venda/Compra, `dd` value) under an `h5`-level label (`text-sm font-medium`); the Situação of the base is the last item of its list. The R$ base shows its two sub-values as two `dl`s: "Contratado" then "A entregar / a receber". The phone uses `md:hidden`; the table uses `hidden md:block`, so a screen reader meets only one.
- Touch: the safra `Collapsible` trigger is a `Button` `ghost` of 44 px with the name and the summary line; the first safra is open, the others closed (the summary line still answers).
- The block does **not** stick; it scrolls with the page and the list follows it. On a phone with several safras the page may be long: that is why closed groups carry a one-line answer.
- The farm on a phone is the same list without the Compra and Situação items.
- From 768 to 1023 px the table shows and "Em R$" keeps its two labelled lines; the columns shrink by content, the table never scrolls sideways (`table-fixed` with `w-full`, long figures wrap by line, never by digit).

## The filters narrow the totals (6.26, AC-8)

The block reads the **same filter state as the list** (the URL parameters of `contracts.md`) and is computed over **all pages**, not the page on screen. Changing a filter reloads the block together with the list; it keeps its old content at `opacity-60` with `aria-busy="true"` until the new figures arrive (the list's "Loading, again").

| Control of the list | Narrows the totals? |
|---|---|
| Número (search), Safra, Produto, Parceiro, Corretor, Via assinada | **Yes** (AC-8) |
| Situação | **Yes, by section** (AC-17, no exception): *Abertos* (the list's default) shows the open figures and the situation **and no "Encerrados" lines**; *Encerrados* shows only the "Encerrados" lines and no situation (nothing open is counted); *Todos* shows both. The default of the list stays "Abertos" (the designer's pick under AC-17: `contracts.md` does not change), so on arrival the closed history is one filter click away, and the panel says so in the line above |
| Tipo (cerealista), Pagamento | **Yes** (decision C, 2026-11-03: every filter of the list narrows the totals; what is filtered is what is summed). Pagamento narrows both sides and the situation is computed over the filtered contracts. **Tipo narrows to one side**: with `tipo=venda` the block shows only the Venda row, with `tipo=compra` only the Compra row (the server answers the other side as `null`), and **no Situação row** (`situation_unavailable = kind_filter`). A plain line `text-sm text-muted-foreground` with `Info` under the table says **"Situação indisponível com o filtro de tipo"**. It replaces the old `Alert` that said Tipo did not narrow; nothing says the filter is ignored |

Safra and Produto: when the `Safra` filter is on, the block shows that group; when `Produto` is on, the safra group shows only that product block. "Sem filtro, toda safra com contrato aparece" (AC-8). The filter chips (6.26) are unchanged; the totals do not add chips of their own. An unknown `safra` id is dropped as in `contracts.md` (Q106); an unknown product or partner id leaves the block in its "Nenhum contrato" state with the list.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real heading and the helper line; **one** `Skeleton` product block shaped like the table (3 rows, 3 columns; on a phone, three short `dl` skeletons). The list's own skeleton runs beside it. No layout shift when data arrives (6.6) |
| Loading, again | the old block at `opacity-60`, `aria-busy="true"` |
| Success | the groups as above. The update is **not announced** by the block (the list's `role="status"` already announces the new count; one announcement per change) |
| Empty, nothing in the filter (AC-13) | the section stays, with the single line "Nenhum contrato" (`groups: []`; with "Abertos" and with "Encerrados" the lines of those two rows below apply) and, in `tabular-nums`, "Venda 0,00 sc · Compra 0,00 sc" (a farm: "Venda 0,00 sc"). **Never an error, never a situation badge.** When the company has **no contract at all** and no filter is active, the block is not drawn: the list's `Empty` ("Nenhum contrato cadastrado") is the whole page's answer, so two empty states do not stack |
| "Situação: Abertos" and the product has only closed contracts (amendment 1: the group **still comes**, open figures at zero, `has_closed = true`) | that product block shows the single line **"Nenhum contrato aberto"** in place of the table, plus the line about the sections; no closed figure (`closed.*` is `null`) |
| Nothing matches any contract (`groups: []`) | the section's single line "Nenhum contrato" (AC-13) |
| "Situação: Encerrados" | each product block shows only its "Encerrados" lines (Venda, Compra; a farm: Venda), no table of bases and no Situação row, with the note of `closed_only`; a product with no closed contract shows the zero lines ("Venda 0,00 sc · R$ 0,00", AC-1 writes zeros); when `groups` is empty the section says "Nenhum contrato encerrado" with the zero line |
| Error | `Alert` `destructive` **inside the block** with the API's message and "Tentar de novo" (retries only the totals, never reloads the page). The list keeps working. Text when the network failed: "Não foi possível carregar os totais." |
| No permission | the member without `contract:read` never reaches the page (`ForbiddenState`, as the list); the block adds nothing. If the permission is revoked while the page is open and the totals answer 403, the page shows `ForbiddenState` as the list would on its next load (no half page) |
| Another company's safra or product | 404 as in the list: the block shows "Nenhum contrato" for that filter, no data of the other company (AC-12) |
| Partial R$ (AC-5) | the word "parcial", the line "{x} sc sem preço" and the note of the block (above) |
| Too large to compute | **Valor muito grande** (7.12) in the figure, tooltip "O total passa do que o sistema consegue calcular." (a `null` `value`; quantities and the situation never overflow). The "parcial" mark still follows `unpriced_quantity` |

### A safra or a product removed from the catalog (empty name)

A contract can keep a safra or a product that was later removed from the catalog. The totals still count it (the money and the sacas are real) and the server answers its name as an **empty string** (`harvest_name` or `product_name` equal to `""`; the id stays). The screen never draws an empty heading or an empty link:

| Where | Rule |
|---|---|
| Safra heading (`h3`) and the trigger name | **"Safra removida"** in place of the empty name; same weight as a name, `text-muted-foreground`. The group is still a `Collapsible`, still ordered where the server put it, and the trigger name and summary lines read as for any safra ("Safra removida. Soja: Venda …") |
| Product heading (`h4`), the table caption, the summary line, the `section` name | **"Produto removido"** in place of the empty name ("Totais de Produto removido na safra Soja 2025/26: venda, compra e situação") |
| Both removed | "Safra removida" with "Produto removido" inside; nothing else changes |
| Two removed products in one safra | two blocks, each "Produto removido" (the ids differ, so they are never merged; the figures tell them apart). Not worth a counter: it is a rare state of old data |
| Links | **none**: "Ver posição da safra" (farm) is not drawn for a removed safra, because the position screen cannot open a safra that is not in the catalog. Nothing in the block links by a removed id |
| Filters | the `Safra` and `Produto` filters list only the catalog, so a removed one can only be reached by the unfiltered panel (a saved link with a removed id is dropped, Q106, and the panel shows everything) |
| Home card | the row title reads "Produto removido · Soja 2025/26" (or "… · Safra removida"); **the row has no "Ver contratos" link** (the list would drop the removed id and open unfiltered, which would not agree with the row's numbers); "Ver todos os contratos" in the footer stays. The row's badge and figures are unchanged |
| Not an error | no `Alert`, no icon, no tooltip: the label is the whole message. "Removida" is for a safra (feminine) and "removido" for a product |

The same words are the frontend's fallback in one place (a helper of the feature), so the panel, the summary line, the caption, and the card say the same thing. A later change in the backend (the name of the removed row) would simply make the label unnecessary.

There is no action, so there is no submit to duplicate and nothing to cancel; "Tentar de novo" is idempotent and disabled while it runs ("Tentando…").

## Accessibility

- The block is a `section` with `aria-labelledby` its `h2`; headings `h2`, `h3` (safra), `h4` (product) keep the page outline; the safra `h3` wraps the `Collapsible` trigger (heading outside, `button` inside, as in the accordion pattern); the closed trigger is a `button` with `aria-expanded` and an accessible name made of its visible text, one summary line per product, e.g. "Safra Soja 2025/26: Venda 4.500,00 sc, Compra 3.500,00 sc, mais venda do que compra".
- The table has a hidden caption and `th scope`; each cell's unit and "R$" are text. The kilos are `title` and visible text (the title alone is not information).
- "parcial", "sem preço", and the situation are **words with icons**, never color alone; contrast of `text-warning` on the block is that of 6.24 (4.5:1 for the text; the icon is paired with text).
- No motion beyond the `Collapsible` height transition, which is off under `prefers-reduced-motion`.
- Reflow: at 320 px and 400 % zoom the block is the phone version, one column, no horizontal scroll. Targets 44 px on phones.
- Focus: nothing moves focus when the block reloads; "Tentar de novo" keeps focus on itself and, when it succeeds, on the block heading.

## Components

`Collapsible` (`CollapsibleTrigger` as `Button` `ghost`), `Table` (parts), `Badge` (6.9), `Alert`, `Skeleton`, `Money`, `Quantity`, `Tooltip` only as a second carrier, `Button`, `Separator`, icons `TriangleAlert`, `Info`, `CheckCircle2`, `AlertCircle`. New feature-local component in `features/finance`: **`ContractsTotalsPanel`** (the section), with `ContractsTotalsProduct` (one table or phone list) and `ContractsTotalsSituation` (the badge and figure for one base). Nothing in `components/shared/`: the home card reuses `ContractsTotalsSituation` through a feature export.

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open the list, change a filter, page | the block reloads with the filters (the page number is **not** sent: totals cover all pages) | `GET /finance/reports/contracts-totals` (ADR 0011), sent with the same filter parameters as `GET /contracts`, without the page |
| Tentar de novo | reloads only the block | same call |
| Open or close a safra | local state only; remembered while the page is open, not in the URL | none |

## The answer of the server (ADR 0011, `docs/adr/0011-contracts-totals.md`)

`GET /finance/reports/contracts-totals` takes the list's filters (all of them, `kind` and `payment_modality` included; no `page`) and answers `{ company_kind, groups }`. The earlier premises P-1 to P-8 are **closed by the ADR**; the screen is built on the answer below and adds no other field.

| In the answer | What the screen does |
|---|---|
| `has_closed` (per product) | only with "Situação: Abertos": true draws the line about the sections in that product block; it ignores `status` and follows the other filters |
| `groups[]` (safra, `starts_on` newest first) → `products[]` (by name) | one safra group, one product block; the first group opens |
| `open.sale`, `open.purchase` (`Side`: `contracted`, `to_move`) | the rows Venda and Compra; `to_move` is "a entregar" (sale) or "a receber" (purchase). **`null` is not drawn, zero is drawn**: a side `null` (farm: purchase; `kind` filter: the other kind) or a section `null` (the Situação filter left it out: `closed.*` with `status=open`, `open.*` with `status=closed`) has no row and no line; a side present with zeros shows "0,00 sc" (and, with `status=open`, a product whose open figures are all zero is the "Nenhum contrato aberto" case) |
| `Figure.quantity` (grams) | sacas first, kilos under (7.2); the screen only converts, never sums or compares |
| `Figure.value` (cents, `null`) | `Money`; `null` is "Valor muito grande" |
| `Figure.unpriced_quantity` (grams) | "parcial" and "{x} sc sem preço" when above 0; neither when 0 |
| `closed.sale`, `closed.purchase` (one `Figure`, contracted only) | the "Encerrados" lines, only when the filter lets closed contracts in (AC-17); `null` side not drawn |
| `situation.contracted`, `situation.to_move` (`direction`, `difference` ≥ 0 in grams) | the badge from `direction` (`sale_over` "Mais venda do que compra", `purchase_over` "Mais compra do que venda", `balanced` equilibrado), the figure from `difference` (never a subtraction by the screen) |
| `situation: null` + `situation_unavailable` | the reasons table above |
| `groups: []` | the empty states |

- **No R$ situation:** the answer carries none (decision A); the screen draws none.
- **Contract counts** ("{n} contratos") are not in the answer and are not designed; a later `count` per side would be additive.
- **Reading:** on page load, on every filter change, and when the page gets focus (as the home counter); `Cache-Control: no-store`; no polling.
- **Errors:** 403 → `ForbiddenState`; 404 of another company's safra, product, partner, or broker → the block shows "Nenhum contrato" for that filter (as the list); 422 on a malformed filter → the block's error `Alert` with the API's message.
- **Section by filter (amendment 1):** groups ignore `status`; `status=open` returns `closed.*` as `null`, `status=closed` returns `open.*` as `null` and `situation_unavailable = closed_only`; the screen does not hide anything the server sent.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (open totals and "Encerrados") | the rows Venda and Compra of "Contratado"; "Encerrados" (with Todos or Encerrados) |
| AC-17 (Situação decides the sections) | "The filters narrow the totals", Situação row; the empty states; the line about the sections |
| AC-2 (a entregar / a receber, same as the position) | the column "A entregar / a receber"; the answer (`to_move`) |
| AC-3, AC-4 (the situation in sacas), AC-5 (R$ of sale and of purchase side by side, partial; **no difference in R$**, decision A) | the row Situação; the table of cases; the "parcial" word, the "sem preço" line, the note |
| AC-6 (three lines, each with its own label, may differ) | the row Situação; the phone's three lists |
| AC-7 (products and safras apart) | groups by safra, one block per product |
| AC-8 (filters narrow the totals of all pages) | "The filters narrow the totals"; the answer takes every filter |
| AC-9 (recomputed on reload; closed leaves the situation) | reads on load, filter change and focus; "Situação" rules |
| AC-10 (delivered above quantity counts 0) | the server's rule (ADR 0011); the screen shows the figures it receives |
| AC-12 (no permission, no totals, another company's data 404) | States: No permission, Another company's safra |
| AC-13 (empty, zero totals, never an error) | State "Empty, nothing in the filter" |
| AC-14 (farm: sale only) | "Farm" |
| AC-15 (labels differ from the coverage bar) | "Mais venda/Mais compra" here, "Coberto/Descoberto" there; the helper line |
| AC-16 (reading writes nothing) | the block has no action that writes |

## Open points

**Answered by the user (D-1, D-3) and for the Bússola (D-2, D-4):**

- **D-1** (answered 2026-11-03, decision C) Tipo and Pagamento narrow the totals; the block follows every filter of the list. Tipo leaves one side and no situation.
- **D-2** (answered by the PO, AC-17) The sections follow the Situação filter, with no exception; the list's default stays "Abertos" (designer's pick, offered by AC-17). If the user prefers closed lines always visible, it is a short follow-up.
- **D-3** (answered 2026-11-03, decision A) R$ is shown as the sale value and the purchase value side by side, for the contracted and for the to-move quantity, **without a difference line**; the difference exists only in sacas.
- **D-4** Q-2's assumption (one number per product inside a safra) is kept; if the user wants one number per safra across products, only the grouping changes.

- **D-5** (answered 2026-11-05, option c of the filters report) The block is one collapsed summary line with "Ver totais"; the table sits right under the filters. If the user wants it open by default or remembered across visits, only the initial state changes.

**Architect:** ADR 0011 answers the premises (see "The answer of the server"). **To QA:** the example of the feature with the R$ figures of this spec (the "A entregar" R$ 310.800,00 and "A receber" R$ 57.500,00 come from the proposed R$ rule applied to V1, V2, C1, C2; confirm with the Architect), the kilos in the `title` and in the text, the phone lists, and axe on the open and closed groups.
