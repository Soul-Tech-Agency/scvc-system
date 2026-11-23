# Home dashboard (Início)

Full design of feature #27 ([home-dashboard](../../../../../docs/product/features/home-dashboard.md), decided 2026-11-22) over the contract [dashboard-contract](../../../../../docs/architecture/dashboard-contract.md). It also holds the stock card's "Produtores devendo" of #32 (section 4.4), which started this file. All pt-BR texts marked **(prov.)** are provisional, for the user's approval; texts in quotes in the feature spec are approved (Q12) and used as written.

Slices (Q18): **A** fixed dashboard (sections 2 to 4, 8, 9), **B** customizing (section 5), **C** charts (6.4), **D** formula cards (section 7). Each slice is usable alone; the spec marks what belongs to which.

## 1. Purpose, users, route

- **Purpose:** after login, the state of the business in one look: grain in the warehouse, what is overdue or due, and today's scale. Each person sees only what their permissions allow and can rearrange it.
- **Users:** owner or manager (desktop: money, stock); office clerk (desktop: titles due); scale operator (tablet, outdoors: today's tickets and the ones to fix); farm manager (phone: stock). They mostly **read**; customizing is occasional.
- **Route:** `/` (Início), inside the shell. It replaces `HomePlaceholder` (design system 3.5). Menu item "Início" needs no permission.
- **One job:** show the day. The only primary action is, in edit mode, "Salvar". Outside edit mode the page has no primary button: "Atualizar" and "Editar painel" are `outline`.

## 2. Data and permissions

### 2.1 Gating: permission only

`GET /me/membership` (contract section 3) gives the **effective** `permissions` of the member in the active company. The dashboard shows, requests, and links **by permission only, never by company kind** (contract D3): a `Farm` simply never holds `ticket:read`. Nothing in this screen reads `company_kind`.

| Source | Needs | Request | Cards |
|---|---|---|---|
| Balança hoje | `ticket:read` | `GET /tickets/summary` | `scale.*` |
| Financeiro, títulos | `title:read` | `GET /titles/summary` | `finance.payable.*`, `finance.receivable.*` |
| Financeiro, contas | `account:read` | `GET /accounts?per_page=100` (total in the browser) | `finance.accounts.*`, `finance.account.*` |
| Estoque | `stock_balance:read` | `GET /stock-balances/summary` | `stock.*` |

- One TanStack Query per source, key `[company_id, source]`, so a slow or failing source never blocks the others (AC-7). A source is requested only when the membership lists its permission and a card (or the open "Adicionar card" sheet) needs it (AC-3).
- `GET /me/membership` is read once per active company; refetched with "Atualizar" and after any 403.
- Cache of the previous company is dropped before the new company renders (AC-24): the switcher (design system 3.3) already clears it and goes to `/`; the dashboard shows `Skeleton`, never a number of the other company.
- "Atualizado às HH:MM": the **oldest** `as_of` among the sources on screen, formatted in `America/Sao_Paulo`. `GET /accounts` has no `as_of`: its time is the browser's receive time. The screen never computes "today": links use the summary's `date`.
- Every summary is `Cache-Control: no-store`; refetch every 5 minutes only while the tab is visible, and with "Atualizar" (AC-26).

### 2.2 Metric registry (frontend-owned, contract 6.4)

The backend stores keys and never interprets them. `lib/dashboard-metrics.ts` is the registry: label, unit, format, permission, summary field, optional hint, link, whether it accepts a product or an account. A key is never renamed. Units shown = units used in formulas (Q15).

| Key (contract 6.4) | Label (default card title) **(prov.)** | Unit and format | Hint under the value | Link (hidden when the screen isn't built or the user lacks its read permission) |
|---|---|---|---|---|
| `scale.tickets.count` **(new, derived: inbound + outbound; see 2.3)** | "Tickets hoje" | `31 tickets` | "{n} avulsas à parte" only when `third_party.count` > 0 | `/balanca/tickets` (its default period is Hoje) |
| `scale.inbound.count` / `scale.outbound.count` | "Entradas hoje (tickets)" / "Saídas hoje (tickets)" | tickets | none | `/balanca/tickets?direction=inbound` / `outbound` (+ `product_id`) |
| `scale.inbound.net_weight` / `scale.outbound.net_weight` | "Peso líquido das entradas hoje" / "...saídas hoje" | tons, 1 decimal: `912,3 t` (API kg / 1000) | "{n} tickets" (sibling count) | same as the count |
| `scale.third_party.count` | "Avulsas hoje" | tickets | none | none until the ticket list has the `third_party` filter (tickets.md Q32) |
| `scale.needs_attention.count` | "Precisam de atenção" | tickets | "{a} aguardando vínculos, {r} rejeitados" (omit a part that is 0) | `/balanca/tickets?stock_status=awaiting_links,rejected&from=&to=` (every day; see 9.2) |
| `finance.{payable,receivable}.{overdue,due_today,next_7_days}.amount` | "A pagar vencidas", "A pagar vencem hoje", "A pagar nos próximos 7 dias"; same for "A receber" | R$, 2 decimals, from cents | "{n} parcelas" (sibling count) | `/financeiro/titulos?kind=payable\|receivable&status=overdue` for vencidas; `&status=open&due_from=D&due_to=D` for hoje (D = summary `date`); `&status=open&due_from=D+1&due_to=D+7` for 7 dias |
| `...count` of the same | label + " (parcelas)" | `4 parcelas` | none | same as the amount |
| `finance.accounts.balance_total` | "Saldo total das contas" | R$, signed | none | `/financeiro/contas` |
| `finance.account.balance` (`account_id` or `per: account`) | "Saldo da conta {nome}" / "Saldo por conta" | R$, signed | none | `/financeiro/contas/{id}` (also needs `transaction:read`) |
| `stock.total` / `stock.own` / `stock.partners` (`product_id` or `per: product`) | "Estoque total de {produto}", "Estoque próprio de {produto}", "Estoque de terceiros de {produto}" | sacas, 1 decimal: `2.450,0 sc` (grams / 60.000), signed | the owing badge (4.4) on `total` and `partners` | `/estoque/saldos?product_id=`; own: `&own_stock=true` (hidden until `balances.md` offers it, Q23); partners: none |
| `stock.partners_owing` | "Produtores devendo ({produto})" | sacas, 1 decimal, always <= 0 | none | `/estoque/saldos?product_id=&negativos=1` |

- Counts use the singular ("1 parcela", "1 ticket"). Zero shows `0` with the unit, never blank (5.9).
- Dashboard exception to 5.9: sacas with **one** decimal and scale weights in **tons** with one decimal (home-dashboard Q4). Money and quantities right-aligned, `tabular-nums`, `Money`/`Quantity` shared components with a `compact` option.
- Titles links open the title list, which counts **titles**, while the card counts **installments** (a title may have some installments overdue and others not). The numbers can differ; see question 8.
- Scale `by_product` rows with `product_id: null` show as "Sem produto vinculado"; `product_name: null` with an id shows "Produto excluído" (contract 4.2). They exist only in per-product lists and charts, never as a card of their own (the layout reference needs a product id).
- A key the registry doesn't know, or a product or account absent from its summary: "Este dado não existe mais." with "Remover card" (Q17); removal outside edit mode: 5.5.

### 2.3 "Tickets hoje": proposal

Counts inbound + outbound tickets, **without** the avulsas, which are shown as a hint ("2 avulsas à parte"). Reason: the total then matches the weights of Entradas and Saídas (AC-8, AC-9: avulsas never move stock). It is a registry-only derived key (`scale.tickets.count`): no backend change, but contract 6.4 should list it. Alternative: add the avulsas (the ticket list of today then has the same number). Left as a proposal; the label "Tickets hoje" and the hint make either choice readable.

## 3. Layout

### 3.1 Page regions

```
Desktop (lg, 12 columns, 16 px gaps, row 72 px)
+--------------------------------------------------------------------------+
| Início                          Atualizado às 14:05 [Atualizar][Editar painel][...]|
| Cerealista Boa Safra                                                      |
+--------------------------------------------------------------------------+
| +-----------+ +-----------+ +-----------+ +-----------+                  |
| | Precisam  | | Tickets   | | Peso das  | | Peso das  |   Balança hoje   |
| | de atenção| | hoje      | | entradas  | | saídas    |                  |
| | 4 tickets | | 40 tickets| | 912,3 t   | | 270,1 t   |                  |
| | 3 aguard..| | 2 avulsas | | 31 tickets| | 9 tickets |                  |
| +-----------+ +-----------+ +-----------+ +-----------+                  |
| +-------------------------+ +-----------+ +-----------+                  |
| | Hoje por produto  (list)| | A pagar   | | A pagar   |   Financeiro     |
| | Soja    600,0 t  270,1 t| | vencidas  | | vencem hoje|                 |
| | Milho   ...             | | R$ 18.340 | | R$ 2.500  |                  |
| |                         | +-----------+ +-----------+                  |
| |                         | | A receber | | A receber |                  |
| +-------------------------+ +-----------+ +-----------+                  |
| ...                                                                       |
+--------------------------------------------------------------------------+
```

- `PageHeader`: `h1` "Início"; description = the company's name (AC-1; `company_name` from `/me/membership`). Actions: the "Atualizado às HH:MM" text (`text-sm text-muted-foreground`), `Button variant="outline"` "Atualizar" (`RefreshCw`, spinning while fetching, static under reduced motion), `Button variant="outline"` "Editar painel" (`Pencil`, slice B), `DropdownMenu` "Mais ações do painel" (5.2).
- Grid: CSS grid in the order of reading (`y`, then `x`): the DOM order always equals the visual order so Tab follows it. Cards are `Card` (`shadow-sm`, `p-4`), each a `section` labelled by its title (`h2`).
- No group headings: the stored layout holds cards only (contract 6.3). Cards of one source sit together in the default so the grouping is visible by position.

| Breakpoint | Grid | Edit |
|---|---|---|
| `lg` (1024+) | 12 columns as stored, row 72 px, `max-w-screen-2xl` | drag, resize, menu |
| `md` (768 to 1023) | 6 columns derived: `w` up to 3 stays 3 (two per row), `w` 4 or more becomes 6; height by content (min as stored) | menu only (no drag) |
| `base` (< 768) | 1 column, height by content, number cards full width, values never truncated | menu only; "Cancelar"/"Salvar" in a fixed bottom bar |

Only the 12-column layout is stored; smaller breakpoints are derived from it, never saved.

### 3.2 Default dashboard (built in, in the frontend; contract D5)

Shown when `GET /dashboard` answers `source: none`, and always in slice A. It is an ordered list of cards; cards whose source the member can't see are dropped and the rest packed upward. Order puts what needs action first (the phone shows one column in this order).

| # | Card | Type, size (w×h) | Needs |
|---|---|---|---|
| 1 | "Precisam de atenção" `scale.needs_attention.count` | number 3×2 | `ticket:read` |
| 2 | "Tickets hoje" `scale.tickets.count` | number 3×2 | `ticket:read` |
| 3 | "Peso líquido das entradas hoje" | number 3×2 | `ticket:read` |
| 4 | "Peso líquido das saídas hoje" | number 3×2 | `ticket:read` |
| 5 | "Hoje por produto": per product, columns inbound and outbound net weight | list 6×4 | `ticket:read` |
| 6 | "A pagar vencidas" amount | number 3×2 | `title:read` |
| 7 | "A pagar vencem hoje" | number 3×2 | `title:read` |
| 8 | "A receber vencidas" | number 3×2 | `title:read` |
| 9 | "A receber vencem hoje" | number 3×2 | `title:read` |
| 10 | "Próximos 7 dias": rows A pagar and A receber (amount, parcelas as row hint) | list 6×3 | `title:read` |
| 11 | "Saldo das contas": per account balance, footer Total | list 6×4 | `account:read` |
| 12 | "Grãos em estoque": per product, columns Total, Próprio, De terceiros, owing badge | list 6×4 | `stock_balance:read` |

No charts in the default (slice C cards are added by the user). When the company has a saved default (`source: company`) that is shown instead; a member's own copy (`source: member`) wins.

### 3.3 Card anatomy

Number card (3×2):

```
+------------------------------+
| A pagar vencidas   [!] (icon) |  h2 = title (the link to the screen), text-sm font-medium
| R$ 18.340,00                  |  value text-3xl semibold tabular-nums (text-2xl on base), right unit muted
| 4 parcelas                    |  hint text-sm muted (or a Badge)
+------------------------------+
```

List card, rows (`<dl>`: label left, value right; the row hint under the label in `text-xs muted`):

```
+--------------------------------------------+
| Próximos 7 dias                            |
| A pagar                      R$ 41.200,00  |
|   6 parcelas                               |
| A receber                    R$ 15.000,00  |
|   3 parcelas                               |
+--------------------------------------------+
```

List card, per product or per account (a table with one column per metric, at most 3; a footer "Total" for additive per lists):

```
+-----------------------------------------------------------+
| Grãos em estoque                              [Ver saldos] |
| Produto     Total        Próprio      De terceiros         |
| Soja       2.450,0 sc   1.900,0 sc     550,0 sc            |
|   [v] Devendo -200,0 sc                                    |
| Milho        900,0 sc     900,0 sc       0,0 sc            |
| Total      3.350,0 sc   2.800,0 sc     550,0 sc            |
+-----------------------------------------------------------+
```

- On `base` a multi-column list becomes stacked groups: the product name, then one line per column "Total ... 2.450,0 sc". A single-column list stays a two-column list.
- More rows than fit: the card body scrolls inside (`ScrollArea`, focusable, `aria-label` "Lista rolável"); never grows the page.
- The card's title is a `Link` (stretched over the whole card in view mode; `ArrowUpRight` icon) when the metric has a link; a card with several metrics links through each row's name when the row has a link. Formula cards have no link (AC-25).
- Alert signals (icon + text, never color alone): overdue amounts above 0 show `AlertTriangle` and `text-destructive`; "Precisam de atenção" above 0 shows a `Badge` warning with `AlertTriangle` and its hint; negative money and grain show the minus sign, `text-destructive`, and `sr-only` "menos".
- `sr-only` units: "reais", "toneladas", "sacas", "tickets" after each value.

## 4. Slice A: showing the dashboard (AC-1 to AC-27)

```mermaid
flowchart TD
  A[Abrir /] --> B[GET /me/membership]
  B -- erro --> B1[ErrorState da página: Tentar de novo]
  B --> C{Alguma permissão de fonte?}
  C -- não --> C1[Aviso AC-5; sem Editar painel]
  C -- sim --> D[Layout: GET /dashboard slice B, ou o padrão embutido]
  D --> E[Tira os cards sem permissão]
  E --> F1[GET /tickets/summary]
  E --> F2[GET /titles/summary]
  E --> F3[GET /accounts]
  E --> F4[GET /stock-balances/summary]
  F1 --> G[Cada fonte pinta os seus cards]
  F2 --> G
  F3 --> G
  F4 --> G
  G -- 403 ou 404 --> H[Some os cards da fonte; GET /me/membership de novo]
  G -- outro erro --> I[Card: Não foi possível carregar este dado. Tentar de novo]
```

### 4.1 Actions

| Action | What it does |
|---|---|
| "Atualizar" | refetches the membership and the sources on screen, and the layout (not while editing); announces "Painel atualizado às HH:MM." (`role="status"`, `sr-only`) |
| Card title or row link | goes to the screen with its filters (2.2); hidden when the destination is not built or not allowed |
| "Tentar de novo" (in a card) | refetches that card's source (all its cards recover together) |
| "Cadastrar conta" (accounts empty state) | `/financeiro/contas` with the create dialog; only with `account:create` |
| 5-minute refresh | `refetchInterval` while the tab is visible; old values stay until the new ones arrive (5.1) |

### 4.2 States of the page

| State | What the user sees |
|---|---|
| Loading membership | page `Skeleton`: header and 4 number-card skeletons; `aria-busy` |
| Membership failed | `ErrorState` "Não foi possível carregar" in place of the grid, "Tentar de novo" |
| No source (AC-5) | `Empty` icon `Lock`: "Você ainda não tem acesso a estoque, financeiro ou balança nesta empresa. Fale com o dono da empresa para liberar." No card, no "Editar painel" |
| No company (AC-23) | "Você ainda não faz parte de nenhuma empresa." with "Cadastrar empresa" (`/empresas/nova`); onboarding is not designed here |
| Several companies, none chosen | the "Escolha a empresa" dialog of the shell (3.3), before any request |
| Layout failed (slice B) | the built-in default, read-only, with an `Alert` "Não foi possível carregar o seu painel. Estamos mostrando o padrão." **(prov.)** and "Tentar de novo"; "Editar painel" disabled until the layout loads, so a save can never overwrite the saved one |
| A source answers 403 or 404 | its cards disappear without a trace (AC-3, AC-6); the membership is refetched; a toast "Suas permissões mudaram. O painel foi atualizado." **(prov.)**; if no source remains, the AC-5 state |
| Offline | the shell's banner "Sem conexão. Reconectando..."; "Atualizar" disabled |

### 4.3 States of a card (every type)

| State | Number | List | Chart |
|---|---|---|---|
| Loading | `Skeleton` title, value, hint | 4 `Skeleton` rows | `Skeleton` block of the chart's shape |
| Data | as 3.3 | as 3.3 | 6.4 |
| Empty | shows `0` and the unit (AC-12) | the source's empty text below, no table | the same text |
| Error (not 403) | "Não foi possível carregar este dado." + "Tentar de novo" (AC-6); the stale value is **not** kept: "Atualizado às" tells the time of what is still shown | same | same |
| Metric gone | "Este dado não existe mais." + "Remover card" (Q17) | same, per row not applicable: the whole card | same |
| Source without permission | **not rendered** (AC-3) | not rendered | not rendered |

Empty texts of list and chart cards: scale "Nenhum ticket pesado hoje." (AC-12); stock "Nenhum grão em estoque." (AC-21); titles with only vencidas/vencem hoje "Nada vencido nem vencendo hoje." (AC-17); titles including 7 dias "Nenhuma parcela no período." **(prov.)**; accounts "Nenhuma conta cadastrada." with the link "Cadastrar conta" (AC-17); mixed or other "Sem dados para mostrar." **(prov.)**. "Produtores devendo" per product with nobody owing: "Nenhum produtor devendo." **(prov.)**. A zero-balance product is hidden from lists and charts (AC-20) and shows `0,0 sc` on a card over that one product.

### 4.4 The stock card and "Produtores devendo" (#32, N10, AC-19)

The card "Estoque de {produto}" is a **list card** with the metrics `stock.total`, `stock.own`, `stock.partners`, `stock.partners_owing` of one product (the user's own build or "Grãos em estoque" per product). Rows are **net sums** (a negative balance lowers them); help under the total, once per card: "Soma de tudo, descontando o que os produtores devem."

```
+--------------------------------------------------+
| Soja                                  [Ver saldos]|
|   Total em estoque        2.450,0 sc             |
|   Próprio                 1.900,0 sc             |
|   De terceiros              550,0 sc             |
|   ----------------------------------------------|
|   Produtores devendo     -200,0 sc   [v] (red)   |
|   Ver quem deve                                  |
+--------------------------------------------------+
```

- Row labels in a one-product card: "Total em estoque", "Próprio", "De terceiros", "Produtores devendo" (the label wins over the registry's long label inside a one-product list).
- **"Produtores devendo" in a list card is drawn only when its value is below 0**; at 0 the row and "Ver quem deve" are absent (no "0 sc" noise). In a number card of `stock.partners_owing` it always shows (the user asked for that number).
- `text-destructive`, `TrendingDown`, the minus sign, and `sr-only` "Produtores devendo: menos 200 sacas". Link "Ver quem deve": `/estoque/saldos?product_id=&negativos=1`, only with `stock_balance:read` (already the card's gate). Names live on that list, never in the card (LGPD, decision 10).
- Own stock can also be negative: shown inside "Próprio" with the sign and `text-destructive`, no extra row.
- Only `Grain` products (the summary has no others, AC-22).

**Q-N4, proposal (not decided): where it sits when the layout has no one-product card.** A negative balance must not hide inside a net total. Rule: wherever a card shows `stock.total` or `stock.partners` of a product, and that product's `partners_owing` < 0, a `Badge` `destructive` outline with `TrendingDown` "Devendo -200,0 sc" appears with it: in a number card, in the hint line; in a per-product list, under the product name; in a chart legend, as a note. The badge is not drawn when the same card already holds `stock.partners_owing` of that product (the row says it). The data is in the same summary and under the same permission, so no extra request. The badge links to the "Ver quem deve" list.

## 5. Slice B: customizing (AC-28 to AC-36)

### 5.1 Entering and leaving edit mode

```mermaid
flowchart TD
  V[Painel] -->|Editar painel| E[Modo de edição: rascunho local]
  E -->|Adicionar card| S[Sheet do card]
  S -->|Adicionar| E
  E -->|Mover, tamanho, remover| E
  E -->|Restaurar padrão + confirmação| R[DELETE /dashboard] --> V
  E -->|Cancelar| Q{Mudou algo?}
  Q -- não --> V
  Q -- sim --> D[AlertDialog: Descartar mudanças?] -->|Descartar| V
  E -->|Salvar| P[PUT /dashboard]
  P -- 200 --> V
  P -- 409 dashboard_changed --> X[Alert no topo: Recarregar]
  X -->|Recarregar| V
  P -- 422 invalid --> W[Alert com a mensagem]
```

- Edit mode works on a **local draft** (a copy of the layout the user sees); nothing is saved until "Salvar" (AC-28). Values keep refreshing in edit mode so the preview is real; the layout is not refetched.
- Edit mode is hidden without any source (AC-5), and in slice A.
- A sticky toolbar under the header (`sticky`, with `scroll-padding` so focus is never hidden):

```
+--------------------------------------------------------------------------+
| Editando seu painel   [+ Adicionar card] [Restaurar padrão] [Cancelar] [Salvar]|
+--------------------------------------------------------------------------+
  cards with dashed border; each: drag handle, [...] menu, corner resize handle
```

On `base` and `md` the toolbar shows "Adicionar card" at the top and "Cancelar" / "Salvar" in a fixed bottom bar (44 px targets); "Restaurar padrão" goes to the `Mais ações` menu.

### 5.2 Header menu "Mais ações do painel" (`DropdownMenu`)

| Item | Who | What |
|---|---|---|
| "Restaurar padrão" | member whose `source` is `member` (hidden otherwise: nothing to restore) | `AlertDialog` (AC-32): "Seu painel volta ao padrão. Continuar?" [Cancelar] [Restaurar] then `DELETE /dashboard`; the answer is the layout now in effect; toast "Painel restaurado." |
| "Editar padrão da empresa" | owner only (Q19; `role: owner` of the membership) | enters edit mode on `GET /dashboard/default` |
| "Atualizar" | everyone | same as the button (on `base` the button moves here) |

The owner's company-default mode: an `Alert` (info) under the toolbar "Você está editando o padrão da empresa. Todos os membros da empresa podem ver este painel e os títulos dos cards, mesmo sem acesso aos valores. Quem ainda não personalizou o painel passa a ver estas mudanças." **(approved 2026-11-23)** (AC-33; the default and its card titles are readable by every member through `GET /dashboard`, values stay permission-checked); the starting point is the current default (company default, else the built-in), never the owner's own layout; "Salvar" is `PUT /dashboard/default`; "Restaurar padrão" becomes "Restaurar original" with `AlertDialog` "O padrão da empresa volta ao original do sistema. Quem não personalizou o painel passa a ver o original. Continuar?" **(prov.)** and `DELETE /dashboard/default`; toast "Padrão da empresa salvo." / "Padrão da empresa restaurado." **(prov.)**.

### 5.3 Save and conflict

| Case | Call | Result |
|---|---|---|
| Save | `PUT /dashboard` `{ layout, version }`; `version` is the one read when `source` is `member`, else `null` (the member edits from the company default or the built-in and creates a copy) | 200: leave edit mode, toast "Painel salvo.", keep the returned `version` |
| Two windows (AC-34) | 409 `dashboard_changed` | an `Alert` destructive in the toolbar, `role="alert"`, with the approved text "Seu painel foi alterado em outra janela. Recarregue para ver a versão atual." and the button "Recarregar" (refetch `GET /dashboard`, drop the draft). Nothing is lost silently: the draft stays visible until the user presses it. Same for the company default |
| 422 `invalid`, field `layout` | `PUT` | the API's message "Painel inválido: {onde}." in an `Alert`; the editor prevents it, so it is a safety net |
| Network error | `PUT` | `Alert` "Não foi possível salvar. Verifique sua conexão e tente de novo." **(prov.)** with "Tentar de novo"; the draft stays |
| Unsaved changes | leaving the page or closing the tab | `beforeunload` prompt; "Cancelar" with changes asks "Descartar mudanças?" / "O painel volta ao que estava." [Continuar editando] [Descartar] **(prov.)** |

"Salvar" is disabled until something changed. The layout JSON is generated by the frontend (`id` UUID per card, `schema_version: 1`, at most 40 cards).

### 5.4 Cards of a source the member cannot see

They are **not rendered, not requested, not editable**, but they **stay in the stored layout** and are sent back unchanged on save, so a permission restored later brings them back and a save never silently deletes them. Formula cards over such a source are the exception: they stay visible with the message of section 7 (Q16). Question 6 asks to confirm.

### 5.5 Card menu and the grid

- On `lg`, drag by the handle (`GripVertical`) and resize by the corner. Because dragging alone fails WCAG 2.5.7 and keyboard users, **every move and resize also exists in the card's menu** (`DropdownMenu`, `aria-label` "Ações do card {título}", button 44 px on touch):
  - "Editar card" (opens the Sheet of 5.6)
  - "Mover para antes" / "Mover para depois" (swaps the reading position with the neighbour card)
  - "Tamanho" submenu: presets by type (number: Pequeno 3×2, Médio 6×2; list: Pequeno 4×3, Médio 6×4, Largura total 12×4; chart: Pequeno 4×4, Médio 6×4, Largura total 12×5; formula as number)
  - "Remover card" (destructive, last; no confirmation: the draft is not saved yet and "Cancelar" brings it back)
- Minimum sizes: number and formula 3×2; list 4×3; chart 4×4. Maximum as the contract (12 columns, 24 rows). The grid compacts vertically; overlaps are the library's to resolve (contract 6.3).
- A new card goes to the end of the reading order, takes the type's default size, receives focus, and the status line says "Card adicionado." (`role="status"`).
- At 40 cards "Adicionar card" is disabled with the tooltip "Seu painel pode ter até 40 cards." **(prov.)**.
- "Remover card" outside edit mode (cards with "Este dado não existe mais."): removes and saves at once (`PUT /dashboard`, same version rules), toast "Card removido."; a 409 shows the conflict alert of 5.3.

### 5.6 "Adicionar card" and "Editar card" (`Sheet`)

`Sheet` `side="right"` (480 px) on `lg`, full height from the bottom on `base` (the shared `ResponsiveDialog` rule, 4). One form, no steps: the fields below the type change with the type. A **Prévia** at the top renders the card with real data and updates as the user chooses (`aria-live="polite"`: the announcement is the title and value, debounced). Buttons: "Adicionar" (primary; "Concluir" when editing) and "Cancelar".

```
+------------------------------------------+
| Adicionar card                      [x]  |
| Prévia  +---------------------------+    |
|         | A pagar vencidas          |    |
|         | R$ 18.340,00  4 parcelas  |    |
|         +---------------------------+    |
| Tipo de card                             |
| (o) Número  ( ) Lista  ( ) Barras        |
| ( ) Pizza   ( ) Fórmula                  |
| Dado                                     |
| [ Buscar dado...                      v ] |
|   Balança hoje                           |
|   Financeiro   (A pagar / A receber...)  |
|   Estoque                                |
| Título (opcional)                  0/60  |
| [                                       ]|
| Se ficar vazio, usamos o nome do dado.   |
| Não use nomes de pessoas: o título fica  |
| guardado no histórico.                   |
|                    [Cancelar] [Adicionar]|
+------------------------------------------+
```

| Field | Control | Required | Default | Validation text | Layout field |
|---|---|---|---|---|---|
| Tipo de card | `RadioGroup` with icons: Número `Hash`, Lista `List`, Barras `BarChart3`, Pizza `PieChart` (shown as rosca), Fórmula `Sigma`. Fixed when editing: help "Para mudar o tipo, remova o card e adicione outro." **(prov.)** | yes | Número | – | `cards[].type` (`number`, `list`, `bar`, `pie`, `formula`) |
| Dado (Número) | `Combobox` (`Command`) with the catalog grouped **Balança hoje**, **Financeiro**, **Estoque**, only metrics of sources the member can see (AC-29); searchable by name | yes | none | "Escolha o dado." | `metrics[0].metric` |
| Produto or Conta | `Combobox`, shown when the chosen metric has the dimension; products from the stock summary (so `stock_balance:read`), else `GET /products` with `product:read`, else the control is replaced by "Um por produto" only (lists and charts); accounts from `GET /accounts` | yes (Número) | none | "Escolha o produto." / "Escolha a conta." | `metrics[0].product_id` / `account_id` |
| Linhas (Lista), Comparar (Barras, Pizza) | `RadioGroup`: "Dados escolhidos" / "Um por produto" / "Um por conta" | yes | Dados escolhidos | – | `metrics[].per` (`product`/`account`) or absent |
| Dados | multi `Combobox` building an ordered list; each item has "Subir"/"Descer"/"Remover" icon buttons. Limits: list 20 rows (3 columns when per product or account), bar 4 series, pie 1 series per product/account, or up to 5 chosen data as slices | yes | none | "Escolha ao menos um dado." / "Este tipo aceita até {n} dados." **(prov.)** | `metrics[]` (at most 20) |
| Título | `Input`, counter; help under it (two lines, `aria-describedby`): "Se ficar vazio, usamos o nome do dado." and "Não use nomes de pessoas: o título fica guardado no histórico." **(approved 2026-11-23)** (titles are kept in the audit and never anonymized, AC-36; in the company default every member reads them) | no | empty = the metric's name | "Use até 60 caracteres." | `cards[].title` (empty becomes `null`) |
| Fórmula, Formato, Casas decimais | section 7 | | | | `formula` |

- **Charts and mixing.** A chart compares one unit and one kind of category: after the first data is chosen, the catalog lists only data of the same unit, with the help "Só aparecem dados em {unidade}: o gráfico compara a mesma unidade." **(prov.)**. "Um por produto" and "Dados escolhidos" never mix in one card.
- Choosing a per-product data on a list with "Um por produto" needs no product; on a number card it does (AC-29, "Estoque total de Milho").
- Catalog entries show the unit in muted text on the right; entries the user already picked are disabled.
- Focus: opens on "Tipo de card"; closing returns to the "Adicionar card" button; `Esc` closes.

## 6. Cards by type

### 6.1 Number

One metric. Value, unit, hint (2.2). Link as in 2.2. Value never truncated: the text wraps below the unit if needed.

### 6.2 List

Rows of chosen metrics, or a table per product/account (3.3). Footer "Total" on per lists of additive metrics (every registry metric is additive). One-product card: 4.4.

### 6.3 Reading order and keyboard

Card links and menus are in reading order. In view mode each card is one tab stop for its link (rows with their own link add stops); the scrollable body is a stop only when it overflows.

### 6.4 Charts (slice C)

shadcn `Chart` (Recharts), colors `--chart-1` to `--chart-5` (light and dark tokens of 2.1). Only **one moment** of data: now or today (AC-31); no time axis. Neither chart type exists in the default.

- **Bar:** horizontal bars always (category names read on 360 px), value labels at the end of each bar with unit, grouped when several series (up to 4), a legend with series names. Negative values draw to the left of the axis with the minus sign in the label. More than 10 categories: the 10 largest and the line "Mostrando os 10 maiores de {n}." **(prov.)**.
- **Pie (donut):** at most 5 slices: the 4 largest plus "Outros" (the sum of the rest) when there are more. Only non-negative values are slices; a negative one (a product that owes grain) is left out with a line "Fora do gráfico por ser negativo: {nome} ({valor})." **(prov.)**. The donut centre shows the total with its unit. Legend rows: name, value, share ("42%"), so colors never carry the meaning alone.
- Every chart has `role="img"` with an `aria-label` that states the title and the largest value, and a **"Ver como tabela"** toggle (`Button variant="ghost"`, `Table2`) that swaps the drawing for an accessible table of the same numbers. Contrast of every series against the card is at least 3:1 and neighbours are told apart by position and labels, not color. Animation off under `prefers-reduced-motion`.
- Empty: the source's empty text (4.3); loading: block `Skeleton`; error: as every card.
- Owing signal in a stock chart: the note of Q-N4 under the chart ("Devendo -200,0 sc: Soja"), with the link "Ver quem deve".

## 7. Slice D: formula cards (AC-37 to AC-42)

The editor is text first (the clerk's keyboard) with the catalog one key away.

```
+------------------------------------------+
| Fórmula                                  |
| [ [Estoque total de Milho (sacas)] × 2,5 ]|  single line, grows to 3 lines
| [Inserir dado]   + − × ÷ ( )             |
| Resultado agora: 3.000,0                 |  aria-live polite
| Formato [ Número  v ]  Casas decimais [ 1 v ]|
+------------------------------------------+
```

- **Typing:** numbers with a decimal comma ("2,5"); `+`, `-` or `−`, `*` or `×`, `/` or `÷`, and `(` `)`; the editor rewrites `*`, `/`, `-` to `×`, `÷`, `−`. A dot in a number is an error with the message "Use vírgula nos decimais: 2,5." **(prov.)**. A negative constant is allowed only directly before a number ("−5"); to negate an expression write "0 − (...)".
- **Data:** "Inserir dado" (or typing `[`) opens the catalog `Command`; picking inserts a token `[Nome (unidade)]`, with the unit as shown in the catalog (AC-38: "Estoque total de Milho (sacas)"; weights in toneladas, money in reais, stock in sacas). Two identical labels get "(2)". The token keeps the metric reference, so the label can change without breaking the formula. Tokens delete as one piece with Backspace.
- **Validation** blocks "Salvar" and shows `Fórmula inválida: {onde}` (AC-39) under the field, with `aria-invalid`, `aria-describedby`, and the caret placed at the problem. {onde} **(prov.)**: "falta fechar o parêntese aberto", "falta um valor depois de ×", "'2,5,1' não é um número", "falta um operador entre 2 valores", "o dado [x] não está na lista", "a fórmula está vazia", "a fórmula é longa demais (até 50 itens)", "use até 15 dígitos e 6 casas decimais".
- **Result format:** `Select` "Formato": Número, R$, Sacas, Kg, Toneladas, % (`formula.format`: `number`, `brl`, `sacas`, `kg`, `t`, `percent`); "Casas decimais" 0, 1 or 2 (`formula.decimals`). Defaults **(prov.)**: R$ 2, Sacas 1, Toneladas 1, Kg 0, Número 2, % 1. No unit checking: "sacas × R$" is allowed (Q15). The `%` format writes the number with "%" and does **not** multiply by 100 (question 7).
- The card title is required for a formula (a formula has no default name): "Dê um nome ao card." **(prov.)**.
- Live **Resultado agora** uses the loaded summaries, exact decimals, rounded half up only for display (AC-42). Division by zero: "—" with "Divisão por zero" (AC-40).
- **View mode states (AC-40, AC-41, Q16):**

| State | Card |
|---|---|
| Value | the number in the chosen format; no link (AC-25); title as typed |
| Division by zero | "—" and the hint "Divisão por zero" |
| An input failed to load | "Não foi possível calcular." with "Tentar de novo" |
| An input from a source the member no longer sees | no value, "Você não tem mais acesso a um dos dados desta fórmula." and the button "Editar fórmula"; the missing input shows in the editor as a read-only token `Badge` warning "Dado sem acesso" holding its reference; saving the card with it is allowed; its value never reaches the browser (the source was never requested) |
| An input whose product or account is gone | "Este dado não existe mais." (Q17 extended **(prov.)**) with "Editar fórmula" and "Remover card" |

## 8. Accessibility

- One `h1` ("Início"); each card `section` with an `h2`; the page is a `main` with the skip link target `#conteudo`.
- Reading order equals DOM order equals Tab order; a card's whole surface is a link only in view mode, and its accessible name is its title.
- Values carry written units in `sr-only`; signs are in the text; color is never the only signal (icons: `AlertTriangle`, `TrendingDown`, `Clock`).
- Edit mode: every drag has the menu alternative (WCAG 2.5.7); the toolbar is sticky with `scroll-padding` so the focused card is not hidden (2.4.11); "Card adicionado", "Card removido", "Painel atualizado às HH:MM" are announced (`role="status"`); errors of save use `role="alert"`.
- Targets 44 px on `base` and `md`; contrast of `text-destructive`, `text-muted-foreground`, and the warning badge at least 4.5:1 in light and dark; chart series at least 3:1.
- Reduced motion: no spinning refresh icon, no chart animation.
- axe at 360 and 1280 px, light and dark, in view and edit mode, with the "Adicionar card" sheet open.

## 9. Responsive and links

### 9.1 Phone (360 px) and tablet

- Phone: one column; number cards full width in the default order (attention first); value `text-2xl`, never ellipsis; multi-column lists stacked (3.3); "Atualizar" inside the menu; "Atualizado às HH:MM" under the title. The scale operator's tablet (768x1024, landscape too) shows two number cards per row.
- Edit on `base` and `md`: add, edit, remove, move before or after, resize by presets; no dragging.

### 9.2 What this screen needs from other screens

- `/balanca/tickets` must accept `direction`, `product_id`, and a **comma-separated `stock_status`** (contract 4.5) and show it as a chip "Precisam de atenção" when it is `awaiting_links,rejected`; and an **explicit empty `from` and `to`** meaning "Todos os períodos" (otherwise its default Hoje wins and the link would show only today's tickets). Delta for `tickets.md` (question 9).
- `/estoque/saldos` needs `negativos=1` (exists) and, for the own-stock link, `own_stock=true` (Q23, now served by the API).
- `/financeiro/titulos` accepts `kind`, `status`, `due_from`, `due_to` (exists).

### 9.3 Links summary

A link is shown only when the destination is built **and** the member holds its read permission (menu rule 3.2); a card without a link is a plain card, never a disabled one.

## 10. Not designed (pending, leave room)

- **B3.12 "Grão sem safra"** (rules review, not decided): would add one figure per grain product to the stock summary (additive field). Room: one more registry row and one more column or row in the stock cards; the "signals" slot (hint line or badge) already holds more than one item. Not built.
- **B3.14 scale per company** (not decided): the dashboard gates by effective permissions, so a change of the rule in the backend does not touch this screen.
- Shortcuts for field tasks (register use in a harvest), charts over time, alerts, names of debtors, sharing a dashboard: out of scope (home-dashboard).

## 11. Texts for approval (all provisional unless the feature spec approved them)

"Tickets hoje", "Entradas hoje (tickets)", "Saídas hoje (tickets)", "Peso líquido das entradas hoje", "Peso líquido das saídas hoje", "Avulsas hoje", "Precisam de atenção" (approved metric name), "{n} avulsas à parte", "{a} aguardando vínculos, {r} rejeitados", "A pagar vencidas", "A pagar vencem hoje", "A pagar nos próximos 7 dias" and the "A receber" twins, "(parcelas)", "Saldo total das contas", "Saldo da conta {nome}", "Estoque total de {produto}", "Estoque próprio de {produto}", "Estoque de terceiros de {produto}", "Produtores devendo ({produto})", "Hoje por produto", "Próximos 7 dias", "Saldo das contas", "Grãos em estoque", "Devendo -200,0 sc", "Nenhuma parcela no período.", "Sem dados para mostrar.", "Nenhum produtor devendo.", "Suas permissões mudaram. O painel foi atualizado.", "Não foi possível carregar o seu painel. Estamos mostrando o padrão.", "Painel restaurado.", "Painel salvo.", "Card removido.", "Card adicionado.", "Painel atualizado às HH:MM.", "Descartar mudanças?" / "O painel volta ao que estava." / "Continuar editando" / "Descartar", "Não foi possível salvar. Verifique sua conexão e tente de novo.", "Seu painel pode ter até 40 cards.", "Mais ações do painel", "Editar padrão da empresa", "Você está editando o padrão da empresa. Todos os membros da empresa podem ver este painel e os títulos dos cards, mesmo sem acesso aos valores. Quem ainda não personalizou o painel passa a ver estas mudanças." (approved 2026-11-23), "Restaurar original", "O padrão da empresa volta ao original do sistema. Quem não personalizou o painel passa a ver o original. Continuar?", "Padrão da empresa salvo.", "Padrão da empresa restaurado.", "Para mudar o tipo, remova o card e adicione outro.", "Escolha o dado.", "Escolha o produto.", "Escolha a conta.", "Escolha ao menos um dado.", "Este tipo aceita até {n} dados.", "Só aparecem dados em {unidade}: o gráfico compara a mesma unidade.", "Mostrando os 10 maiores de {n}.", "Fora do gráfico por ser negativo: {nome} ({valor}).", "Ver como tabela", "Use vírgula nos decimais: 2,5.", "Não use nomes de pessoas: o título fica guardado no histórico." (approved 2026-11-23), the "Fórmula inválida: {onde}" reasons, "Dê um nome ao card.", "Editar fórmula", "Dado sem acesso", "Um dos dados desta fórmula não existe mais" (reuses "Este dado não existe mais.").

## 12. Questions

1. **Q-N4 (open, proposal in 4.4):** the owing badge on every card that shows `stock.total` or `stock.partners` of a product, suppressed when the card has the owing row. Confirm or choose "only in the one-product card".
2. **U-A (Q48) and U-B (Q49):** decided 2026-11-23 (design system section 12); no effect on the dashboard.
3. **"Tickets hoje" and avulsas (2.3):** proposed without them, with a hint. Alternative: add them. Recommend without.
4. **New registry key `scale.tickets.count`:** frontend-only; the contract 6.4 table should list it (Architect or whoever owns the contract).
5. **Edit on phone and tablet without dragging** (menu: add, edit, remove, move, size presets). Alternative: customizing on desktop only. Recommend as designed.
6. **Cards of a source the member lost** stay in the stored layout (5.4) instead of being deleted. Confirm (AC-3 says "not shown", not "deleted").
7. **Formula format "%":** writes the number with "%" without multiplying by 100. Alternative: the value is a fraction and shows ×100. Recommend the first.
8. **Title cards count installments, the title list counts titles.** Options: (a) accept and say so in the destination ("Parcelas vencidas" helps), (b) ask `finance` for an installment-level filter later. Recommend (a).
9. **Tickets screen delta (9.2):** `stock_status` list, explicit all-period link. Needs a change in `tickets.md` before the link works.
10. **A stale value after a failed refresh:** AC-6 replaces the card with the error. For a phone with weak signal, keeping the last number with "Atualizado às 14:05" and a warning line might serve better. Recommend keep AC-6 as approved; revisit after field use.

## 13. Acceptance criteria covered

AC-1 to AC-7 (3, 4.2, 4.3), AC-8 to AC-13 (2.2, 3.2), AC-14 to AC-18 (2.2, 4.3), AC-19 to AC-22 (2.2, 4.3, 4.4), AC-23 to AC-27 (4.1, 4.2, 2.1), AC-28 to AC-36 (5), AC-31 (6.4), AC-37 to AC-42 (7). AC-43 to AC-45 are the backend's. Also [negative-grain-balance](../../../../../docs/product/features/negative-grain-balance.md) AC-12 and N10 (4.4), US-4 of #32.
