# Totais dos contratos (painel da lista)

**Route:** `/comercial/contratos` (a block of `contracts.md`, not a route) · **Layout:** App · **Users:** the owner or manager of a cerealista (do I have more purchase or more sale contracted?), the clerk who today adds the rows by hand; the farm owner (how much of my safra is sold in contract) · **Permission:** owner or `contract:read`, the same as the list; the block has no action of its own · **Company kinds:** grain merchant (sale, purchase, situation); farm (sale only, no situation) · **Backlog:** #70, slice 1 · **Home card:** `contracts-totals-home-card.md` (slice 2)

Rules: `docs/product/features/contracts-totals.md` (AC-1 to AC-10, AC-12 to AC-16 are this screen; the decisions Q-1 to Q-7 and the R$ rule), `backend/crates/finance/docs/contracts.md`, `docs/product/features/harvest-position.md` (AC-6: the same "a entregar" and "a receber"). Patterns: `design-system.md` 6.6, 6.7, 6.9, 6.26, 7.1, 7.2, 7.12, 8, 10.

## Purpose

The list shows one contract per row. This block answers the owner's question before the rows: **how much is contracted to sell, how much to buy, and which side is bigger right now**, per safra and product, in three bases side by side: the contracted quantity, what is still to deliver or receive, and R$. It reads; it writes nothing (AC-16). It is **not** the coverage bar of a contract (#63, `contract.md`): that one is "Coberto/Descoberto" by links; this one is "Mais venda/Mais compra" by totals (AC-15).

## Where it sits

Between the filter bar (with its chips) and the table, because the filters narrow it (AC-8). Order on the page: `PageHeader`, `FilterBar`, chips, **totals block**, table, pager. It is one `section` with the heading **"Totais dos contratos"** (`h2`, `text-lg`) and, under it, one line of `text-muted-foreground`: "Soma de todos os contratos do filtro, com ou sem ligação entre eles. A cobertura de cada contrato, por ligações, está na coluna «Cobertura»." (cerealista) / "Soma dos contratos de venda do filtro." (farm).

## Layout

Grouping (Q-2): one **group per safra** (`h3` = the safra, "Soja 2025/26"), and inside it one **product block** (`h4`, "Soja") that holds its own table. Sacas or reais of two products are never added; the situation is per product (AC-7). A safra group is a `Collapsible`; **the first group (newest safra) is open and the others closed** when more than one safra shows; a closed group keeps one summary line under its heading ("Venda 4.500,00 sc · Compra 3.500,00 sc · Mais venda do que compra"), so nothing is hidden without a word. With a `Safra` filter active, the one group is open.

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
- **The line about the sections** (shown only with "Situação: Abertos" and at least one closed contract in the other filters' result, which the totals read tells through the closed count; premise P-8): `text-sm text-muted-foreground`, "Os contratos encerrados aparecem em «Situação: Todos» ou «Situação: Encerrados»." It states a fact and carries no link.
- **The note "R$ parcial"** (below the table; a plain `text-sm` line with `AlertCircle` in `text-warning`, not an `Alert`, to avoid an alert box per block) appears **only when some figure of that block is partial**: "R$ parcial: conta só as sacas que já têm preço. O que está «sem preço» fica de fora das duas pontas e muda quando o preço é fixado." It is the visible text behind the `title` of every "parcial" word. One line "Os valores são brutos: sem Funrural, frete, secagem nem comissões." closes the **panel** once (as 6.24's note), not each block.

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
| Situação | **Yes, by section** (AC-17, no exception): *Abertos* (the list's default) shows the open figures and the situation **and no "Encerrados" lines**; *Encerrados* shows only the "Encerrados" lines and no situation (nothing open is counted); *Todos* shows both. The default of the list stays "Abertos" (the designer's pick under AC-17: `contracts.md` does not change), so on arrival the closed history is one filter click away, and the panel says so in its helper line (below) |
| Tipo (cerealista), Pagamento | **Yes** (decision C, 2026-11-03: every filter of the list narrows the totals; what is filtered is what is summed). Pagamento narrows both sides and the situation is computed over the filtered contracts. **Tipo narrows to one side**: with `tipo=venda` the block shows only the Venda row, with `tipo=compra` only the Compra row, and **no Situação row** (a situation needs both sides). In that case a plain line `text-sm text-muted-foreground` with `Info` under the table says "Situação indisponível com o filtro de tipo" (the one text, the spec's AC-8(a); it replaces the longer sentence of the earlier draft) It is a note, not an `Alert`, and nothing says the filter is ignored |

Safra and Produto: when the `Safra` filter is on, the block shows that group; when `Produto` is on, the safra group shows only that product block. "Sem filtro, toda safra com contrato aparece" (AC-8). The filter chips (6.26) are unchanged; the totals do not add chips of their own. An unknown `safra` id is dropped as in `contracts.md` (Q106); an unknown product or partner id leaves the block in its "Nenhum contrato" state with the list.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real heading and the helper line; **one** `Skeleton` product block shaped like the table (3 rows, 3 columns; on a phone, three short `dl` skeletons). The list's own skeleton runs beside it. No layout shift when data arrives (6.6) |
| Loading, again | the old block at `opacity-60`, `aria-busy="true"` |
| Success | the groups as above. The update is **not announced** by the block (the list's `role="status"` already announces the new count; one announcement per change) |
| Empty, nothing in the filter (AC-13) | the section stays, with the single line "Nenhum contrato" and, in `tabular-nums`, "Venda 0,00 sc · Compra 0,00 sc" (a farm: "Venda 0,00 sc"). **Never an error, never a situation badge.** When the company has **no contract at all** and no filter is active, the block is not drawn: the list's `Empty` ("Nenhum contrato cadastrado") is the whole page's answer, so two empty states do not stack |
| Only closed contracts match and "Situação: Abertos" (AC-17) | the group says "Nenhum contrato aberto" in place of the table, **and shows no closed lines**; the helper line below tells where they are |
| "Situação: Encerrados" | each product block shows only its "Encerrados" lines (Venda, Compra; a farm: Venda), no table of bases and no Situação row; none matching: "Nenhum contrato encerrado" |
| Error | `Alert` `destructive` **inside the block** with the API's message and "Tentar de novo" (retries only the totals, never reloads the page). The list keeps working. Text when the network failed: "Não foi possível carregar os totais." |
| No permission | the member without `contract:read` never reaches the page (`ForbiddenState`, as the list); the block adds nothing. If the permission is revoked while the page is open and the totals answer 403, the page shows `ForbiddenState` as the list would on its next load (no half page) |
| Another company's safra or product | 404 as in the list: the block shows "Nenhum contrato" for that filter, no data of the other company (AC-12) |
| Partial R$ (AC-5) | the word "parcial", the line "{x} sc sem preço" and the note of the block (above) |
| Too large to compute | **Valor muito grande** (7.12) in the figure, tooltip "O total passa do que o sistema consegue calcular."; the situation of that base says **Não calculado** (`outline`) |

There is no action, so there is no submit to duplicate and nothing to cancel; "Tentar de novo" is idempotent and disabled while it runs ("Tentando…").

## Accessibility

- The block is a `section` with `aria-labelledby` its `h2`; headings `h2`, `h3` (safra), `h4` (product) keep the page outline; the closed `Collapsible` trigger is a `button` with `aria-expanded` and the name "Safra Soja 2025/26: Venda 4.500,00 sc, Compra 3.500,00 sc, mais venda do que compra".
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
| Open the list, change a filter, page | the block reloads with the filters (the page number is **not** sent: totals cover all pages) | the totals read (premise P-1), sent with the same filter parameters as `GET /contracts` |
| Tentar de novo | reloads only the block | same call |
| Open or close a safra | local state only; remembered while the page is open, not in the URL | none |

## Premises about the endpoint (for the Software Architect; nothing here is a decision)

- **P-1** A read `GET` with the list's filter parameters (all of them, `harvest_id`, `product_id`, `partner_id`, `status`, `broker_id`, `number`, `signed`, `kind` and `payment_modality`, decision C) that answers, per safra and per product, the structure below, **not** the page of contracts. Whether it is its own route or a part of the list response is the Architect's call; the screen needs it independent so that it can fail and retry alone.
- **P-2** Per `(harvest, product)` and per `kind` (`sale`, `purchase`; a farm gets `sale` only): for the **open** contracts the contracted `quantity`, the quantity `to_move` (to deliver or to receive), and for R$: `contracted_value`, `to_move_value`, `contracted_unpriced`, `to_move_unpriced` (sacas without price); for the **closed** contracts `quantity`, `value`, `unpriced`. Quantities in grams (as the contracts) so kilos and sacas come from one source; money in cents as the module's strings. A value that does not fit comes as `null` (7.12).
- **P-3** The **situation is computed by the server** with the same definition as the harvest position's AC-6, and returned as a signed difference **in sacas** per base (`sale − purchase`: positive means "mais venda"; contracted and to move) so the screen only chooses words. **No difference in R$** is asked of the read (decision A): R$ of sale and of purchase come as two values. The screen must not subtract by itself (one definition, not two). "Parcial" is derived from `unpriced > 0` of either side.
- **P-4** Order: safras newest first (the harvest's start date), products by name; stable, because the first group opens by default.
- **P-5** Closed contracts follow the R$ rule too (priced part only), so "Encerrados" can be partial; if the Architect prefers the closed value as "valor contratado" with no partial mark, the design drops that one line and nothing else changes.
- **P-6** Contract counts ("{n} contratos") are **not** designed: they are not in the feature's ACs. If wanted, a short follow-up adds "{n} contratos" under Venda and Compra.
- **P-7** The block reads on page load and on every filter change, and again when the page gets focus (as the home counter). It never polls.
- **P-8** For the line about the sections the read says, per safra and product, whether closed contracts exist under the other filters (a boolean `has_closed`), even when the status filter leaves them out of the sums; without it the line is not drawn.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (open totals and "Encerrados") | the rows Venda and Compra of "Contratado"; "Encerrados" (with Todos or Encerrados) |
| AC-17 (Situação decides the sections) | "The filters narrow the totals", Situação row; the empty states; the line about the sections |
| AC-2 (a entregar / a receber, same as the position) | the column "A entregar / a receber"; P-3 |
| AC-3, AC-4 (the situation in sacas), AC-5 (R$ of sale and of purchase side by side, partial; **no difference in R$**, decision A) | the row Situação; the table of cases; the "parcial" word, the "sem preço" line, the note |
| AC-6 (three lines, each with its own label, may differ) | the row Situação; the phone's three lists |
| AC-7 (products and safras apart) | groups by safra, one block per product |
| AC-8 (filters narrow the totals of all pages) | "The filters narrow the totals"; P-1 |
| AC-9 (recomputed on reload; closed leaves the situation) | P-7; "Situação" rules |
| AC-10 (delivered above quantity counts 0) | the server's rule (P-3); the screen shows the figures it receives |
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

**To the Architect:** P-1 to P-8. **To QA:** the example of the feature with the R$ figures of this spec (the "A entregar" R$ 310.800,00 and "A receber" R$ 57.500,00 come from the proposed R$ rule applied to V1, V2, C1, C2; confirm with the Architect), the kilos in the `title` and in the text, the phone lists, and axe on the open and closed groups.
