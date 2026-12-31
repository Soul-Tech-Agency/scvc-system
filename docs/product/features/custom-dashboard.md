# Custom dashboard (painel personalizado na tela inicial)

**Status:** S1 in production since 2026-12-25, and its model of page, sizes and editor replaced by the user the same day ([new model](custom-dashboard-grid.md), proposed; the chart screens wait for it) · S1 (Q-1 to Q-8 decided 2026-11-18 ~16:50; Q-4, card titles in the audit, the export and the number type decided 2026-11-19 ~00:57; Q-A to Q-E decided 2026-11-26; U-1 and U-2 decided 2026-11-26 afternoon) · [S2, charts](#s2-charts): C-1 to C-7 decided 2026-12-24, and revised the same day for "o máximo possível de gráficos" with calculations; blocked by the texts and the Architect · S3 to S5 later · **Backlog:** #80 · **Modules:** new `dashboard` (the member's cards, their layout and formulas; reads the other modules through their public queries), `finance`, `inventory` (sources, read only), `party` (the new event `MemberRemoved`, ADR 0030 D8; purges), `audit`, `data_export`, `app` (wiring, the home route), frontend (the home `/`) · **Company kinds:** every kind; the catalog follows each module's kinds · **Architecture:** ADR 0030 (rebuilt, proposed 2026-11-26; this spec aligned with its "Alignment with the spec")

> **New model (user, 2026-12-25): [custom-dashboard-grid](custom-dashboard-grid.md).** After using release 1, the user ended the page "Resumo" and the empty start, and asked for a grid with drag and drop, models by size, and formulas typed as in Sheets. That file has the new stories (US-14 to US-20), criteria (AC-61 to AC-107), slices (G1 to G14) and questions (D-1 to D-4). This file keeps the catalog, the permissions, the current harvest, the units, audit, export, purges, and what each chart counts. The criteria it replaces are marked **[Replaced]** here and stay as history; each holds in production until the slice that replaces it is published.

Rebuilt on 2026-11-26 from the user's decisions in [decisions.md](../../delivery/decisions.md) (2026-11-18 ~12:45, ~16:50; 2026-11-19 ~00:57; 2026-11-26 "pode colocar na fila"): the first version (Bússola, `build/po-custom-dashboard` @ 3ad6c88c) was never pushed and is lost. The suggestion list of AC-2 was reconstructed and approved again by the user on 2026-11-26, with a change (Q-A).

Checked against: the home "Resumo" ([contract-signed-copies](../../../frontend/docs/design/screens/finance/contract-signed-copies.md), [contracts-totals-home-card](../../../frontend/docs/design/screens/finance/contracts-totals-home-card.md), [navigation](../../../frontend/docs/design/system/navigation.md), the home redirect), [inventory, Products and harvests](../../../backend/crates/inventory/docs/products-and-harvests.md) (a harvest's period, overlap per crop and type), [inventory, Stock balances](../../../backend/crates/inventory/docs/stock-balances.md), [finance](../../../backend/crates/finance/CLAUDE.md) and its topics [accounts](../../../backend/crates/finance/docs/accounts-and-transactions.md), [titles](../../../backend/crates/finance/docs/titles-and-settlements.md), [harvest position](../../../backend/crates/finance/docs/harvest-position.md), [receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md), [lousa](../../../backend/crates/finance/docs/board-price-and-settings.md), [company kinds](../../../backend/crates/finance/docs/company-kinds.md), [contracts-totals](contracts-totals.md), [audit](../../../backend/crates/audit/CLAUDE.md) (personal fields, anonymization), [company-data-export](company-data-export.md).

## Problem

"Um dashboard na tela inicial que cada usuário monta" (user, 2026-11-18 ~12:45): cards and charts with the data each one chooses, combined with **sum, subtraction, division, multiplication and fixed numbers**; a future update, not at the expense of the current goal.

Today the home `/` ("Resumo") exists only for a member with `contract:read` and has fixed cards in "Precisa de atenção": "Contratos sem via assinada", "Contratos: compra e venda", the incomplete partners; every other member is redirected to their first menu entry. The figures an owner follows every day (cash, what is to receive and pay, the stock, the capacity to receive, the contracts) are on separate screens, and a figure like "caixa + a receber − a pagar" or "R$ por saca" is done on a calculator.

## Who

| Who | Needs |
|---|---|
| Owner | the figures they follow every day on one screen, combined their own way |
| Manager, office clerk | their own figures (the stock, contracts to deliver), only what they may read |
| A new member | a quick start without building from zero |

## Decisions (user)

| # | Decision | When |
|---|---|---|
| Q-1 | **Each member builds their own dashboard**; a company model (one dashboard the owner sets for others) is later (S4) | 2026-11-18 ~16:50 |
| Q-2 | **Replaced on 2026-12-26 by the user (AC-68):** the home has no "Avisos". Until then: **Today's home cards stay on top, as "Avisos"**; the member's dashboard comes below | same |
| Q-3 | **Combining different units is allowed, with a warning** | same |
| Q-4 | **The first cards are the PO's suggestion list** (AC-2) | 2026-11-19 ~00:57 |
| Q-5 | **A new member starts empty**, with "Começar com sugestões". **Replaced by the user on 2026-12-25: never an empty screen** ([AC-62](custom-dashboard-grid.md#g1-never-empty)) | 2026-11-18 ~16:50 |
| Q-6 | **The current harvest is the one whose period contains today** | same |
| Q-7 | **The assistant builds cards in a later slice** (S3) | same |
| Q-8 | **One dashboard per company**: a member of two companies has one in each | same |
| Addition | **In the future, ready-made dashboards made by the assistant**, which a member can use as a base for their own (S5) | same |
| — | Exact arithmetic: the formulas compute with exact rational numbers (the `num-rational` dependency, on ADR 0030's conditions, with the `cargo deny`/`cargo audit` gate); rejected: `rust_decimal` | 2026-11-19 ~00:57 |
| — | **Card titles are personal data in the audit trail**, anonymized on the user's purge and cleared on the company's purge; rejected: titles out of the audit, or kept unprotected | same |
| — | **The company export includes the dashboards of its current members: layout and titles, never values**; rejected: dashboards out of the export | same |
| Q-A | The reconstructed suggestion list is approved, **with a change**: the suggestions follow the modules the company uses; a farm (`Farm`) never gets the contracts' to deliver/to receive cards nor the receiving capacity; no suggestion becomes an empty card. "Saldos negativos" is **informational, not an alert**: producers' negative balances are normal | 2026-11-26 |
| Q-B | **Replaced in part on 2026-12-26 by the user:** a card, or `contract:read`. Until then: the home is for **whoever has a card in "Meu painel" or an "Avisos" card**; everyone else keeps the redirect to their first menu entry | 2026-11-26 |
| Q-C | Overlapping harvests are normal (soybean and the corn safrinha overlap every year): **the current harvest is resolved per crop (cultura)**, never a single "most recent" harvest; a crop with none shows "Nenhuma safra em andamento" | 2026-11-26 |
| Q-D | The dashboard is a preference: **deleted when the member is removed from the company** | 2026-11-26 |
| Q-E | **One line per harvest in progress, by crop and type** (e.g. "Milho verão 2026/27" and "Milho safrinha 2027" on separate lines); a formula's "safra atual" measure names the product and the type | 2026-11-26 |
| — | "A entregar nas vendas" stays out of a farm's suggestions, but a farm member **may add it by hand from the catalog** (contracts-totals AC-14 unchanged); #72's "Saldos negativos" alert card on the home is removed (only this dashboard's informational card remains) | 2026-11-26 |
| U-1 | **"Sem tipo" counts as a harvest type**: a "safra atual" measure inside a formula always names the type, and "Sem tipo" is one of the choices; a saved card never breaks when a new harvest of the crop starts (AC-8b). Rejected: asking the type only when the crop has more than one harvest in progress today (fewer clicks, but a saved card could stop working when the calendar changes) | 2026-11-26 afternoon |
| U-2 | **A farm's "Posição da safra" (#58) is not a dashboard measure in S1**; a farm has no position measure; the farm's figures ("Produzido", "A vender") may be added later as a change to the catalog, if the user asks. Rejected: adding them in S1 (a new `farming` source, query and port) | 2026-11-26 afternoon |
| C-1 | **Charts: the four money charts first, then the three of grain.** Rejected: all seven together; grain first | 2026-12-24 ("concordo") |
| C-2 | **Columns by month and horizontal bars**, no line and no pie | same |
| C-3 | **A past month shows the corrected value.** Rejected: also keeping what was shown on the day (needs values stored daily) | same |
| C-4 | In "Entradas e saídas" a credit card purchase counts **when the bill is paid**; the expenses show it on the purchase date (follows from the user's answer on "Saldo das contas", as told to him) | same |
| C-5 | "Despesas por categoria" follows the expense report: grain purchases and withheld taxes out, payroll in one line "Pessoal", only for who may see it (follows from 2026-11-07, as told to him) | same |
| — | **As many charts as possible, and calculations inside them**: "eu quero que tenha o máximo possível de gráficos, e neles precisa ser possível fazer contas também" | same |
| — | **New model**: "Resumo" and the empty start end; elements dragged to a grid, with the size the member decides and models by size; formulas as in Google Sheets or Excel ([the user's words](custom-dashboard-grid.md#what-the-user-said-2026-12-25-after-using-release-1)) | 2026-12-25 |

## Slices

| Slice | Delivers | Status |
|---|---|---|
| S1 | The home with "Avisos" on top and "Meu painel" below: number cards from the catalog, filters (product, harvest), formulas with + − × ÷, fixed numbers and parentheses, the units warning, "Começar com sugestões", order and size of the cards, audit, export, purges (AC-1 to AC-24) | in production |
| G1 to G14 | [The new model](custom-dashboard-grid.md#slices): the dashboard never empty, the grid, the gallery, typed formulas, the money charts of S2a on the grid, functions, and a card used in another. It comes before S2b, S2c and S2d | proposed; G1 and G2 have no open question |
| S2 | [Charts](#s2-charts) from the dated records the system already keeps, with no daily storage (AC-25 to AC-60), in four slices that ship alone. S2a: money (11 charts, the four of C-1 first); S2b: grain (10, the three of C-1 first); S2c: "Monte o seu gráfico", with calculations; S2d: the rest (13: by person, scale, inputs, farm) | C-1 to C-7 decided 2026-12-24; S2a's figures and permissions stay, its screens wait for the new model ([what stays](custom-dashboard-grid.md#what-stays-from-s2a)) |
| S3 | The assistant builds and changes the member's cards, with preview and confirmation (Q-7) | idea |
| S4 | A company model: a dashboard the owner offers to members (Q-1, later) | idea |
| S5 | Ready-made dashboards made by the assistant, used by a member as a base for their own (Addition) | idea |

The lost version numbered the ready-made dashboards S8; this rebuild keeps only the slices the decisions name.

## User stories

- **US-1** As an owner, I want to put on my home the figures I follow (cash, to receive, to pay, the stock, the capacity), so that I see them in one place when I open the system.
- **US-2** As an owner, I want a card that combines figures ("Caixa + A receber − A pagar", "Valor ÷ sacas") and fixed numbers, so that I stop doing it on a calculator.
- **US-3** As a new member, I want to start from suggestions, so that I don't build from zero.
- **US-4** As any member, I want the warnings I have today to stay on top, so that the dashboard doesn't hide what needs attention.
- **US-5** As a member, I want to see only data I may read, so that the dashboard never shows what my permissions hide.

## The catalog (S1)

A card shows one **measure** of the catalog, or a **formula** of measures and fixed numbers. Each measure comes from an existing read of its module, keeps that read's permission and company kinds, and is computed when the dashboard is opened or refreshed; **no value is stored**.

| Measure (pt-BR) | Unit | Filters | Source (existing rule) | Permission | Kinds |
|---|---|---|---|---|---|
| Saldo das contas (bank and cash; a card account without bills is still subtracted, #146) | R$ | account (optional; all by default) | [finance, accounts](../../../backend/crates/finance/docs/accounts-and-transactions.md) | `account:read` | every kind with `finance` |
| Total devido nos cartões (#146, with its slice C2) | R$ | — (company-wide) | [credit-and-debit-cards](credit-and-debit-cards.md), AC-41 | `account:read` | every kind with `finance` |
| Juros e multas pagos no mês / Juros e multas recebidos no mês / Descontos obtidos no mês / Descontos dados no mês | R$ | — (the current month, by the day of the payment) | [finance, titles](../../../backend/crates/finance/docs/titles-and-settlements.md) | `finance_report:read` | every kind with `finance` |
| A receber em aberto | R$ | due until (optional; counts as the titles list: a title with an installment due in the period enters whole, user 2026-12-24) | [finance, titles](../../../backend/crates/finance/docs/titles-and-settlements.md) | `title:read` | same |
| A pagar em aberto | R$ | due until (optional; same rule) | same | `title:read` | same |
| Vencidos a receber / a pagar | R$ | — | same | `title:read` | same |
| Estoque | sc (grain), or the product's unit | product; harvest (default: the current one, Q-6); the company's own or third parties' (only the balances above zero, user 2026-12-23; without the sócios, user 2026-12-24) | [inventory, Stock balances](../../../backend/crates/inventory/docs/stock-balances.md) | the balances' read permission | every kind with `inventory` |
| Saldos negativos (quantidade), informational (Q-A) | count | — (company-wide) | [inventory, Stock balances](../../../backend/crates/inventory/docs/stock-balances.md) (`negative=true`) | same | same |
| Contratos: a entregar / a receber | sc | product, harvest | [contracts-totals](contracts-totals.md) | `contract:read` | as contracts-totals AC-14 (a farm: sale side only) |
| Contratos sem via assinada | count | — | [finance, contract attachments](../../../backend/crates/finance/docs/contract-attachments.md) | `contract:read` | every kind with contracts |
| Posição da safra: comprado, vendido, descoberto | sc | product, harvest | [finance, harvest position](../../../backend/crates/finance/docs/harvest-position.md) | the position's permission | `GrainMerchant` only; a farm has no position measure in S1 (U-2: its read-only position, #58, [The farm's harvest position](../../../backend/crates/finance/docs/harvest-position.md#the-farms-harvest-position), is a later catalog change if the user asks; ADR 0030 D3) |
| Preço médio de compra / de venda | R$/sc | product, harvest | same | same | same |
| Capacidade de recebimento | R$ (the total), or sc of one grain product with a lousa in effect (`per_product`) | product (optional; needed for sc) | [finance, receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md) | the panel's permission | `GrainMerchant` |
| Preço da lousa em vigor | R$/sc | product | [finance, lousa](../../../backend/crates/finance/docs/board-price-and-settings.md) | the lousa's read permission | `GrainMerchant` |

The exact figures, permissions and kinds of each source are those of its module doc; ADR 0030 D3 maps each one to a metric id and its public query.

**Harvest type.** A harvest's type (`season`: 1ª safra or verão, 2ª safra or safrinha, 3ª safra) is optional, and **most harvests in production have none** ([inventory, Products and harvests](../../../backend/crates/inventory/docs/products-and-harvests.md): two harvests of a crop without a type count as the same type and never overlap; one without a type may overlap a typed one). Wherever the dashboard lists harvests, "sem tipo" is a group of its own (ADR 0030 D3). A measure added to the catalog later is a change to this table.

## Acceptance criteria

Example: owner Carla of the cerealista "Cerealista Boa Safra"; harvests "Soja 2025/26" (01/09/2025 to 31/08/2026) and "Soja 2026/27" (01/09/2026 to 31/08/2027); today 26/11/2026.

### The home

- **AC-1** **[Replaced in part by AC-61, AC-66 and AC-68:** the names "Resumo" and "Meu painel", the menu entry for everyone, and "Avisos" on top (2026-12-26); who lands on the home stays, with `contract:read` in place of an "Avisos" card**]** Given Carla opens the home, then she sees on top a section **"Avisos"** with today's home cards, unchanged (their rules, permissions and empty states, [contract-signed-copies](../../../frontend/docs/design/screens/finance/contract-signed-copies.md), [contracts-totals-home-card](../../../frontend/docs/design/screens/finance/contracts-totals-home-card.md)), and below it **"Meu painel"** with her cards (Q-2). "Precisa de atenção" is renamed "Avisos". **Who lands on the home (Q-B):** a member who has at least one card in "Meu painel" or one "Avisos" card they may see; any other member keeps today's redirect to their first menu entry ([navigation](../../../frontend/docs/design/system/navigation.md), the home redirect), so nobody lands on an empty page; the home stays reachable from "Resumo" in the menu for who may see it [the menu entry's visibility: the designer's].
- **AC-2** **[Replaced in part by AC-62 to AC-67:** the empty state and its two actions; the list 1 to 9, its order, its conditions and the stop at 24 stay, as the ready-made dashboard**]** Given a member with no card in this company (Q-5), then "Meu painel" is empty with "Monte seu painel com os números que você acompanha." and two actions, **"Começar com sugestões"** and "Adicionar card". "Começar com sugestões" adds, in this order, the suggestions whose source the member may read and whose module the company uses (Q-4, Q-A). A suggestion the company's kind or modules don't have is never added, and **none is added as an empty card**: a suggestion, or a product of it, that would give no value at that moment is skipped. A farm never gets cards 6, 7 and 8 (it may still add "Contratos: a entregar" of its sale contracts by hand from the catalog, as contracts-totals AC-14). Cards 5 to 8 **expand to one card per grain product** (two for card 6), products in name order, each titled "{measure} · {produto}" (ADR 0030 D6):
  1. "Saldo das contas" (R$, every account);
  2. "A receber em aberto" (R$);
  3. "A pagar em aberto" (R$);
  4. "Caixa projetado" = Saldo das contas + A receber em aberto − A pagar em aberto (R$; a formula, so the member sees one); skipped if any of its three measures is unreadable. A credit card's debt enters once, through its bills in "A pagar em aberto", never through the balance too (user, 2026-12-24; [credit-and-debit-cards](credit-and-debit-cards.md), AC-41);
  5. "Estoque · {produto}": one per grain product with a positive balance of the company's own in a harvest in progress of its crop; current harvest, sc, one line per harvest in progress (AC-8a);
  6. "Contratos: a entregar · {produto}" then "Contratos: a receber · {produto}": per grain product, each side only when it has an open quantity in a harvest in progress of the product's crop; current harvest, sc, one line per harvest in progress — grain merchant;
  7. "Capacidade de recebimento · {produto}": one per grain product with a lousa in effect now (sc, the module's `per_product`; a product with no lousa would be an empty card) — grain merchant;
  8. "Preço médio de compra · {produto}": one per grain product with purchases in a harvest in progress of its crop; current harvest, R$/sc, one line per harvest in progress — grain merchant;
  9. "Saldos negativos (quantidade)": informational, shown as a plain number with no alert color, icon or warning wording (Q-A: producers' negative balances are normal).
  A title longer than the title limit is cut with "…". **The expansion stops at 24 cards** (the card limit, AC-4), in the order above; when some suggestions didn't fit, the screen says so [wording: the designer's]. Whether a suggestion "has a value" is read once, when the member taps the action; a card added then may later read zero or "Nenhuma safra em andamento", as any card. The added cards are ordinary cards: the member changes or removes them; the action is offered only while the dashboard is empty.
- **AC-3** **[Replaced in part by AC-62:** they start with the ready-made dashboard, not empty; nothing is copied from another company or person**]** A member who becomes a member of a company starts with an empty dashboard there, even if they have one in another company (Q-5, Q-8); nobody's dashboard is copied.

### Cards

- **AC-4** **[Replaced in part by AC-82 to AC-84:** adding is done in the gallery; what a card may show, the suggested title and the limits stay**]** "Adicionar card": the member picks a measure of the catalog (only those they may read and the company's kind has), its filters, and types a title (suggested from the measure, e.g. "Estoque · Soja · Soja 2026/27"); the card shows the value, its unit, and the filters in words [titles of 1 to 60 characters, at most 24 cards: ADR 0030 D2].
- **AC-5** **[Replaced in part by AC-70 to AC-86:** place and size on the grid, saved once per edit; "for that member in that company only" stays**]** The member reorders the cards, picks each card's size from the designer's sizes, edits a card (measure, filters, formula, title) and removes it, with no confirmation beyond the designer's; every change is saved for that member in that company only (Q-1, Q-8).
- **AC-6** Values are computed when the home opens and on "Atualizar", each card on its own: a slow or failing source shows the card with "Não foi possível calcular." and "Tentar de novo", and never blocks the other cards; the page shows "Atualizado às 14:32".
- **AC-7** Numbers in pt-BR: R$ with two decimals ("R$ 1.234.567,89"), sacas with two decimals ("3.000,00 sc"), counts without decimals, R$/sc with two decimals ("R$ 128,50/sc").

### Current harvest (Q-6, Q-C)

- **AC-8** Given a card with "safra atual" for soybean, then the harvest used is the company's soybean harvest whose period contains today's date in Brasília time: on 26/11/2026, "Soja 2026/27"; on 01/09/2027 it moves to the next one by itself, and the card says which harvest it used ("Safra atual: Soja 2026/27"). A card may also name a fixed harvest, which never moves.
- **AC-8a** "Safra atual" is resolved **per crop and type** (Q-C, Q-E): harvests overlap normally (e.g. "Soja 2026/27" and "Milho safrinha 2027"; "Milho verão 2026/27" and "Milho safrinha 2027"), and each crop and type uses its own harvest in progress; a card covering several shows **one line per harvest in progress**, each naming it ("Preço médio" lists only the harvests with a price); **a harvest with no type is its own line**, named by the harvest's name (e.g. "Milho 2026/27" beside "Milho safrinha 2027"); a crop with no harvest containing today shows "Nenhuma safra em andamento" on its line, with no value, and never falls back to another harvest. In a formula, a "safra atual" measure names the product and the harvest type, so it reads one value.
- **AC-8b** "Sem tipo" counts as a harvest type (U-1). Given Carla adds "Estoque · Milho" with "safra atual" to a formula, when she saves, then the measure must name the harvest type, chosen among the three types and **"Sem tipo"**; if none is chosen, the formula is not saved and the field shows "Escolha o tipo de safra para {produto}." [wording: the designer's]. The type is asked always, even when the crop has a single harvest in progress. With "Sem tipo", the measure reads the crop's harvest with no type whose period contains today (or "Nenhuma safra em andamento", AC-8a). **A saved card never breaks**: when a new harvest of the crop starts (e.g. "Milho safrinha 2027" beside the untyped "Milho 2026/27"), the card keeps reading the type it names and needs no edit.

### Formulas

- **AC-9** **[Extended by AC-87 to AC-96, AC-101 to AC-107:** typed in a formula bar, then with functions and other cards**]** A formula card combines catalog measures (each with its filters) and fixed numbers with **+ − × ÷** and parentheses, e.g. "Caixa projetado" = Saldo das contas + A receber em aberto − A pagar em aberto; "R$ por saca" = Saldo das contas ÷ Estoque da empresa; "Meta 10 %" = A receber em aberto × 0,10.
- **AC-10** The result is exact (rational numbers, no rounding until it is shown) and shown rounded half up to the unit's decimals (AC-7).
- **AC-11** The result's unit: + and − of the same unit keep it; × or ÷ by a fixed number keeps it; R$ ÷ sc is R$/sc; sc × R$/sc is R$. **Any other mix is allowed with a warning** (Q-3): the card shows the number without a unit and "Atenção: este card combina unidades diferentes (R$ e sc)." both in the editor and on the card.
- **AC-12** A division by zero (e.g. no stock) shows "—" and "Divisão por zero" on the card, never an error page, and the other cards still show. "Preço médio" with no priced purchase or sale in the harvest shows "Nenhuma compra com preço nesta safra." or "Nenhuma venda com preço nesta safra." instead (user 2026-12-24).
- **AC-13** **[Replaced in part by AC-90:** the messages, now at the place of the error; "nothing is saved until it is valid" stays**]** The editor refuses a formula that can't be read (an operator without a number, unbalanced parentheses, an empty formula) with the field's message, e.g. "Fórmula incompleta: falta um número depois de ×." [wording: the designer's]; nothing is saved until it is valid [the maximum size of a formula and of a fixed number: the Architect's].
- **AC-14** A formula uses only what the member may read: any measure they can't read makes the whole card "Sem permissão para ver um dos dados deste card." and no partial value is shown.

### Permissions and isolation

- **AC-15** A member sees and changes only their own dashboard, in the active company; no other member (an owner included) sees it on a screen or through the API (another member's: 404), except the company export (AC-21).
- **AC-16** Given a member loses a permission (e.g. `title:read`), then the cards that read it show "Sem permissão para ver este dado." with no value, and come back by themselves if the permission returns; the cards are not removed.
- **AC-17** The catalog and the values follow the company kind: a farm never sees the lousa, the receiving capacity, or the purchase side of contracts (contracts-totals AC-14, [company kinds](../../../backend/crates/finance/docs/company-kinds.md)).
- **AC-18** Building the dashboard has no load the other screens don't have: values are read through the modules' existing reads, with limits on how many reads one member and one company run at once [the numbers: ADR 0030]; a value is never kept in the dashboard's tables, the cache or a log.

### Audit, export and purges

- **AC-19** Every change to a dashboard (card added, edited, removed, reordered, "Começar com sugestões") is a change record of the member, with the cards' titles marked as **personal data** ([audit](../../../backend/crates/audit/CLAUDE.md), `personal_fields`); values are never in the audit.
- **AC-20** On the member's user purge, the titles in those records are anonymized ("[anonymized]"); on the company's purge, the records' contents are cleared as for every change record of the company.
- **AC-21** The company export (#14) includes the dashboards of **current members**: per member, the cards in order with title, measure, filters, formula and size; **never a value** [folder and format: the Architect's with `data_export`].
- **AC-22** A member removed from the company: their dashboard in that company is deleted when they are removed (Q-D: it is a preference); it is no longer shown nor exported, and if they come back they start empty (AC-3) **[Replaced by AC-62:** with the ready-made dashboard**]**.
- **AC-23** On `CompanyPurged`, every dashboard of the company is deleted; on a user purge, that user's dashboards in every company are deleted.
- **AC-24** The assistant (MCP) has no dashboard operation in S1 (S3, Q-7): every dashboard route is `closed` to it.

## Out of scope (S1)

- Charts (S2), the assistant (S3), the company model (S4), ready-made dashboards (S5).
- Measures outside the catalog, free queries, or text typed as a formula over the database.
- Sharing a dashboard with another member, or a TV/kiosk view.
- Alerts or notifications from a card's value.
- Values in the export, or a history of values.

## Open questions

The new model has D-1 to D-4, in [custom-dashboard-grid](custom-dashboard-grid.md#open-questions). None for S1. Q-A to Q-E (2026-11-26) and U-1, U-2 (2026-11-26 afternoon) are answered (Decisions).

## Notes for the team

- **Replaced on 2026-12-26 by the user (AC-68):** the home has no "Avisos". Until then, the home's "Avisos" cards keep their own components and rules; they are not catalog cards and can't be removed by the member.
- Values are always computed from the modules' reads at view time; the `dashboard` module stores only the member's layout, titles, measures, filters and formulas.
- Additive only: a new module and its tables; no other module's table changes. `finance` and `inventory` gain read-only total queries; `party` gains the event `MemberRemoved` (ADR 0030 D8), which ADR 0029 D9 also uses.
- AC-22 covers every path that ends a membership (ADR 0030 D8): member remove or leave, member purge, user remove, user purge; staff's `remove_employee_access` is bound by the same rule when it is built.
- Next owners: Software Architect (ADR 0030: the module, the catalog's queries, the formula's storage and evaluation with `num-rational`, the read limits, audit fields, export, purges, the OpenAPI), Product Designer (the home with "Avisos" and "Meu painel", the card editor, the formula editor, warnings and errors), `backend-dev`/`backend-qa`, `frontend-dev`/`frontend-qa`, `security-qa` (isolation per member, permission per source, titles as personal data, the new dependency).

## S2: charts

**What the user decided:** cards **and charts** from the data each member chooses (2026-11-18), confirmed on 2026-12-24: "lembrando que na dashboard, eu quero que seja possível inserir gráficos também, ok?"; then C-1 to C-5, and "concordo. eu quero que tenha o máximo possível de gráficos, e neles precisa ser possível fazer contas também, ok?" ([Decisions](#decisions-user)). **Everything else in this section is a proposal**: which charts beyond the seven of C-1, how the calculations work, the limits and the texts. S1's rules stay: one dashboard per member and company, values read live, nothing stored.

### User stories (S2)

- **US-6** As an owner, I want to see month by month the money that came in and went out and how much was left, so that I notice a bad month without opening each account.
- **US-7** As an owner, I want to see in which months my bills and my receipts fall due, so that I prepare for a tight month.
- **US-8** As an owner, I want to see where the money was spent, so that I know which category to look at first.
- **US-9** As a manager of a grain merchant, I want to see the grain bought, sold and stored by month, so that I follow the harvest.
- **US-10** As any member, I want to add a ready-made chart in a couple of taps, on the phone too, so that I don't have to configure anything.
- **US-11** As a member who can't rely on the drawing or its colors, I want to read every number of the chart, so that I get the same information.
- **US-12** As an owner, I want a chart of a calculation of my own (what was left in the month, the stock at the lousa's price), so that I follow my own figure month by month without a spreadsheet.
- **US-13** As a member, I want to start from a ready-made chart and change its calculation, so that I don't build one from zero.

### The charts

Two shapes only (C-2): **columns by month**, with one to three series, and **horizontal bars**, one per category, product, account or person. The chart decides its shape; the member doesn't choose it. A chart is either ready-made, from the lists below, or built by the member ([Monte o seu gráfico](#monte-o-seu-gráfico)).

"6 months" (the default) is the current month and the five before it; the other choice is 12. Months and "today" are Brasília's. "Period" is this month (default), last month, this year or last year, the whole January to December before this one ("Ano passado" is read first, and offered from the next release on). **Σ** marks a chart that "Personalizar" opens as an editable formula. A grain chart shows **one product**; where it says "harvest", the choice is every harvest and sem safra (default), or one harvest.

**What exists (2026-12-25).** All 34 ready-made charts below are built, server and screens, on the dashboard's branches. **None is published yet:** production has no charts.

| Group | Charts | State |
|---|---|---|
| S2a, money | 1 to 11 | built, not published |
| S2b, grain | 12 to 21 | built, not published |
| S2d, the rest | 22 to 34 | built, not published |
| S2c, [Monte o seu gráfico](#monte-o-seu-gráfico), and "Personalizar" (every **Σ** below) | — | **not built** |
| Comparison with the past month, and small chart, in a number card | the accounts' balance, the own stock (of one harvest, or of a product without harvests) and the lousa | built, not published |
| The same for any other number | — | **not offered**: "Left out, and why" |

A `GrainMerchant` is offered 30 of the 34 (not 21, 32, 33 and 34) and a `Farm` 25 (not 12, 15, 16, 17, 18, 20, 26, 28 and 29), each member only those of their permissions. The charts planned and given up are in "Left out, and why".

**S2a, money** (both kinds; the first four are C-1's and come first):

| # | Chart (pt-BR) | Shape | Shows | Choices | Permission | Σ |
|---|---|---|---|---|---|---|
| 1 | Entradas e saídas por mês | columns, 2 series | R$ in and out of the accounts, by `occurred_on` | months; all accounts or one | `transaction:read`; the list of accounts needs `account:read` | yes |
| 2 | Saldo das contas por mês | columns | R$ at the end of each month | months; all accounts or one | `account:read` and `transaction:read` | yes |
| 3 | A receber e a pagar por vencimento | columns, 2 series | R$ open today: "Vencidos", this month and the next five, "Depois" | none | `title:read` | no |
| 4 | Despesas por categoria | bars | R$ of expenses paid | period | `finance_report:read`; "Pessoal" also needs `payroll_summary:read` or `payroll:read` | no |
| 5 | Sobra do mês | columns | R$ entradas − saídas | months; all accounts or one | as 1 | yes |
| 6 | Caixa previsto por mês | columns | R$ today's balance plus what is open to receive, less what is open to pay, accumulated by due month | none | `account:read` and `title:read` | no |
| 7 | Saldo por conta | bars | R$ in each account now | none | `account:read` | no |
| 8 | Contas vencidas por atraso | columns, 2 series | R$ overdue, to receive and to pay: até 30 dias, 31 a 60, 61 a 90, mais de 90 | none | `title:read` | no |
| 9 | Receitas por categoria | bars | R$ received, by income category | period | `finance_report:read` | no |
| 10 | Despesas por mês | columns | R$ the total of chart 4, each month | months | as 4 | yes |
| 11 | Uma categoria por mês | columns | R$ paid or received in the category chosen | category; months | `finance_report:read` and `category:read`; a payroll category only with chart 4's payroll permissions | yes |

**S2b, grain** (the first three are C-1's and come first):

| # | Chart (pt-BR) | Shape | Shows | Choices | Permission | Kinds | Σ |
|---|---|---|---|---|---|---|---|
| 12 | Compras e vendas de grão por mês | columns, 2 series | sacas, by `purchased_on` and `sold_on` | product; harvest; months | `finance_report:read` (as S1's position measures) | `GrainMerchant` (U-2) | yes |
| 13 | Estoque por mês | columns | sacas of the company's own stock at the end of each month | product; harvest; months | `stock_balance:read` | every kind with `inventory` | yes |
| 14 | Estoque por produto | bars | sacas of each grain product in the company's own stock now, every harvest and sem safra | none | `stock_balance:read` | same | no |
| 15 | Valor de compras e vendas por mês | columns, 2 series | R$ of what already has a price | product; harvest; months | `finance_report:read` | `GrainMerchant` | yes |
| 16 | Preço médio de compra e de venda por mês | columns, 2 series | R$/sc, priced value ÷ priced quantity of the month | product; harvest; months | `finance_report:read` | `GrainMerchant` | yes |
| 17 | Lousa por mês | columns | R$/sc in effect at the end of each month | product; months | `board_price:read` | `GrainMerchant` | yes |
| 18 | Estoque de terceiros por mês | columns | sacas third parties had at the end of each month, as S1 counts them | product; harvest; months | `stock_balance:read` | `GrainMerchant` | yes |
| 19 | Estoque por safra | bars | sacas of the company's own stock now, one bar per harvest, and "Sem safra" | product | `stock_balance:read` | every kind with `inventory` | no |
| 20 | Estoque pela lousa | bars | R$ of each grain product: own stock now × the lousa in effect now | none | `stock_balance:read` and `board_price:read` | `GrainMerchant` | no |
| 21 | Vendas de grão por mês | columns | sacas sold from the farm's own stock | product; harvest; months | `finance_report:read` | `Farm` | yes |

**S2d, the rest** (each line can ship alone):

| # | Chart (pt-BR) | Shape | Shows | Choices | Permission | Kinds | Σ |
|---|---|---|---|---|---|---|---|
| 22 | Fornecedores que mais receberam | bars | R$ paid, as the expense report's suppliers | period | `finance_report:read` and `title:read` | both | no |
| 23 | A receber por cliente | bars | R$ open now | none | `title:read` | both | no |
| 24 | A pagar por fornecedor | bars | R$ open now, payroll left out | none | `title:read` | both | no |
| 25 | A pagar por categoria | bars | R$ open now, payroll left out | none | `title:read` and `category:read` | both | no |
| 26 | Compras por produtor | bars | sacas bought | product; period | `finance_report:read` and `purchase:read` | `GrainMerchant` | no |
| 27 | Vendas por comprador | bars | sacas sold | product; period | `finance_report:read` and `sale:read` | both | no |
| 28 | Retiradas por mês | columns | sacas producers took out, by `withdrawn_on` | product; harvest; months | `withdrawal:read` | `GrainMerchant` | yes |
| 29 | Movimento da balança por mês | columns, 2 series | sacas in and out by final weight, by the second weighing | product; months | `ticket:read` | `GrainMerchant` | yes |
| 30 | Quebras de grão por mês | columns | sacas lost from the company's own stock (movements of kind `Loss`) | product; harvest; months | `movement:read` | every kind with `inventory` | yes |
| 31 | Compras de insumos por mês | columns | R$ of the input purchases, by `purchased_on` | months | `input_purchase:read` | both | yes |
| 32 | Colheita por mês | columns | sacas harvested, by `harvested_on` | crop; harvest; months | `field_harvest:read` | `Farm` | yes |
| 33 | Produtividade por talhão | bars | sc/ha of each plantio of one harvest | harvest | `field_cost:read` | `Farm` | no |
| 34 | Custo por hectare por talhão | bars | R$/ha of each plantio of one harvest | harvest | `field_cost:read` | `Farm` | no |

Charts 22, 23, 24, 26 and 27 show names of people and companies, only to who already sees them on their own screens (C-6, decided).

**Left out, and why:**

| Chart | Why not |
|---|---|
| Contracts to deliver and to receive, uncovered position, receiving capacity, by month | only today's value exists; the past needs values stored daily ([table below](#what-todays-records-allow)) |
| What was open or overdue at the end of a past month, also as the comparison or the small chart of "A receber" and "A pagar" in a number | only an approximation: it would be wrong without saying so. A title keeps no date of its changes: its installments may be replaced and the title removed, and the past value would change with them |
| The past months of the third parties' stock **in a number** | the list of sócios left out has no dates: making a partner a sócio today would change every past month. Chart 18 shows it with a note that says so |
| "Lucro" or "Receitas e despesas por mês" side by side | it would be wrong: C-5 takes the grain purchases out of the expenses while the grain sales are in the income. "Sobra do mês" is money in less money out, and never called profit |
| Custo da secagem por saca, by month | the energy and firewood bills fall due in the month after the grain was dried (`backend/crates/drying/docs/drying-cost.md:6`), so each month would pair one month's bills with another's grain |
| Fretes by the month of the trip | a freight keeps only the date it was registered (`backend/crates/finance/docs/freights.md:19`); what was paid is in "Uma categoria por mês" with Frete |
| Payroll by employee | payroll has its own screens and permissions |

**What each figure counts:**

- **Retiradas por mês** counts the grain that left even when its charge was canceled, and never a reversed exit (user, 2026-12-25).
- **Produtividade por talhão** leaves out the talhão without a colheita (user, 2026-12-25).
- **Entradas e saídas** and **Saldo das contas** use the same set of accounts, the one S1's "Saldo das contas" counts. A transfer between two accounts of the set is neither in nor out; an opening balance is not money in. So, from the second month with a balance on (the first takes every earlier entry into it): balance at the end = balance of the previous month + in − out + the opening balances of accounts opened in that month. An account removed since still counts in the months it had money. **Saldo das contas por mês** asks for both permissions because the difference of two months gives "Sobra do mês" (ruled in the review of 2026-12-24).
- **Saldo das contas** counts the entries dated up to the month's last day. An entry may carry a future date: then the current month differs from S1's card, which adds every entry, by the entries dated in later months only.
- **A receber e a pagar** counts what each **installment** still owes, in the month it is due. S1's card with a date limit counts a title with an installment due in the period whole (user, 2026-12-24); a chart by month can't, or one title would count in several months. The sum of every column of a series equals S1's "A receber em aberto" / "A pagar em aberto" without a date.
- **Despesas por categoria** follows "Pago" of the [expense report](../../../backend/crates/finance/docs/expense-report.md) (user, 2026-11-07): settlements by `settled_on` plus manual expenses by `occurred_on`; never "Não cobrar"; inter-company categories, `Compra de grão` and `Impostos retidos` out; payroll in the single line "Pessoal" (C-5).
- **Compras e vendas** counts as S1's "comprado" and "vendido": canceled and reverted ones out, those still without a price in.
- **One account only** (charts 1, 2 and 5): then a transfer to or from another account counts as money out or in, or the balance wouldn't close.
- **Caixa previsto** starts from S1's "Saldo das contas" and adds what is overdue in the current month, as if settled now. Its last column, "Depois", equals S1's "Caixa projetado".
- **"Pago" and "recebido"** in charts 4, 9, 10 and 11 include compensations, where no money moves: barter today, and what was paid by someone else's card with #146. The charts say so.
- **Receitas por categoria** is chart 4's rule on the income categories (`done` of the [category report](../../../backend/crates/finance/docs/categories-and-report.md)); inter-company categories out. `Venda de grão` is in.
- **Despesas por mês** without a payroll permission is chart 4's "Total sem pessoal" and says so. **Uma categoria por mês** may be `Compra de grão` or `Impostos retidos`, because the member chose it.
- **Valor de compras e vendas** and **Preço médio** read only what has a price. A sale a fixar enters its own month (`sold_on`) on the day it gets a price. The average is of the month, exact, weighted by quantity as S1's; it is never an average of averages.
- **Lousa por mês** is the price in effect at the end of the month's last day; in the current month, the one in effect now.
- **Estoque de terceiros** adds, at each month's end, only the balances above zero, without the sócios (user, 2026-12-23 and 2026-12-24). The list of sócios has no history: **today's list is used for every month**, and the chart says so.
- **Vendas de grão por mês** of a farm counts only grain that left its own stock ([company kinds](../../../backend/crates/finance/docs/company-kinds.md)); grain delivered at the cerealista isn't there, and the chart says so. This is not the farm's harvest position (U-2 stays).
- **Movimento da balança** counts tickets not removed, not pesagem avulsa, of the product, with a final weight above 0, as the drying report's grain received; a corrected ticket counts at its corrected weight. A ticket is not a purchase: the two charts differ.
- **Open titles by person or category** leave payroll titles out for everyone, so no employee's name or pay reaches the dashboard, and the chart says so.
- **Products are never added** in sacas ([contracts-totals](contracts-totals.md), ADR 0011). "Estoque pela lousa" adds reais.

### Monte o seu gráfico

A columns-by-month chart whose series the member writes with S1's formula builder ([formula bar](../../../frontend/docs/design/screens/dashboard/formula-bar.md)): the same rows, + − × ÷, fixed numbers, groups, precedence, "Como a conta é lida", exact arithmetic, rounding once, units and messages. **The calculation is done separately in each month**, with that month's figures. ADR 0030 D2 left room for it (`series` of `{ label, formula }`).

**Figures offered**, only those with a true value in every month:

| Kind | Read as | Figures |
|---|---|---|
| What happened **in the month** | "(no mês)" | Entradas · Saídas · Despesas sem pessoal · Despesas com pessoal · Uma categoria · Comprado (sc) · Vendido (sc) · Valor comprado · Valor vendido · Preço médio de compra · Preço médio de venda; with S2d: Retiradas · Entrada na balança · Saída na balança · Perdas · Compras de insumos · Colheita |
| What there was **at the month's end** | "(no fim do mês)" | Saldo das contas · Estoque da companhia (any product, in S1's units) · Estoque de terceiros (without the sócios of today's list in every month, and the chart says so with chart 18's note) · Lousa |

Each has the permission, kinds and choices of its ready-made chart. "Despesas sem pessoal" and "Despesas com pessoal" are two figures, so the same formula never gives two members different numbers. Contracts, uncovered position, receiving capacity, open and overdue totals, and the counts have only today's value: they aren't offered, and the builder says why in one sentence.

- **Series:** 1 to 3, each with a name (1 to 40 characters, personal data like the title) and a formula. At most **12 numbers in the whole chart**, S1's limit for one card, so a chart never costs more than a card may cost today.
- **One unit per chart.** Series with different units aren't saved together. Inside one formula S1's rule holds: a mix is allowed, without a unit, with the warning. A series of only fixed numbers (a goal) takes the others' unit; at least one series needs a figure.
- **In month and at the month's end together** (e.g. balance ÷ money out) is allowed: every figure carries its words in the readout, and one informative line explains the mix. It isn't a warning: the units may be fine.
- **A harvest** is every harvest (default) or a fixed one. "Safra atual" isn't offered: it would change every past month on the day the harvest turns.

| In a month | Shows |
|---|---|
| Division by zero | "—" and "Divisão por zero"; the other months show |
| No purchase, sale or expense in the month | that figure is 0, a real value |
| A figure that doesn't exist yet (balance before the first account, average with nothing priced, lousa before the first entry) | "—" and its reason; **never read as 0**, so the whole month of that series is "—" |
| More than one of these | the missing figure first, then the division by zero |
| The current month | computed with what is recorded so far, marked "(em andamento)"; its balances are the latest ones |
| A value too large | "—" and S1's message, that month only |

**By category or product: left out.** A bar chart with a member's formula isn't worth it now. The figures don't split the same way (money has categories, stock has products), so few calculations are possible; and "Outros" can't be computed for a ratio. The one useful case, stock × lousa by product, is the ready-made chart 20.

**"Personalizar"** on a chart marked Σ opens it as its equivalent formula, with the same values: "Sobra do mês" opens as Entradas − Saídas. From then on it is the member's own chart. On the others it offers only the title, choices and size, and says so. Until S2c ships, it does this for every chart.

### Cards and bills (#146)

[Item 4 of the improvement round](improvement-round-2026-12-24.md#4-credit-and-debit-cards-contas-e-caixa-contas-a-pagar-contas-a-receber) and the user's answers of 2026-12-24 ([decisions](../../delivery/decisions.md)) give the rules: a purchase on a credit card is an expense once, paying the bill is not a new expense, a store's refund lowers the category in the month of the refund, and "Saldo das contas" counts only bank and cash accounts, with an account not converted yet staying as today. The charts then read (C-4):

| Event | Entradas e saídas · Saldo das contas | A pagar por vencimento | Despesas por categoria |
|---|---|---|---|
| Purchase on a converted credit card | nothing: no money left the bank | the bill's line, in the month the bill is due; the original account is paid and leaves | the whole purchase, in its month and category |
| Bill paid | out, on the payment date | the bill leaves | nothing, except interest, fee and IOF, each once in its own category |
| Purchase on a card account not converted yet | out, on the purchase date (the card is still in the set) | as today | the whole purchase |
| Its bill paid by transfer | nothing: a transfer inside the set | as today | nothing |

Converting a card changes the set for every month at once, past ones included, so no month counts both the purchase and the payment. #146 builds the rules; the charts must read the same definitions, not a copy. The other charts and every formula follow from these: "Sobra do mês" as entradas e saídas, "Caixa previsto" as the balance plus the bill's line in its due month, "Despesas por mês" and "Uma categoria" as the expenses. "Saldo por conta" shows the accounts of "Saldo das contas" only. A formula that takes both saídas and despesas counts a card purchase in each: they are different figures, and the member chose both.

### What today's records allow

ADR 0030 (the S2 row of D12) says a chart over time needs values stored by day. Checked figure by figure on 2026-12-24 (`fin` = `backend/crates/finance`, `inv` = `backend/crates/inventory`):

| Figure over time | Today? | Evidence |
|---|---|---|
| Money in and out by month | **yes** | each transaction has `occurred_on` (`fin/docs/accounts-and-transactions.md:34`), indexed by company and date (`fin/migrations/20261015200000_create_finance_tables.up.sql:59`) |
| Account balance at a month's end | **yes** | the balance is never stored: opening balance plus transactions (same doc, `:19`); `period_balances` already answers a past month's opening and closing (`:73`) |
| To receive and to pay by due month | **yes** (what is open now) | each installment has `due_on`, `amount`, `settled` (`fin/docs/titles-and-settlements.md:35-37`) |
| Expenses by category in a period | **yes** | the category report already sums any period (`fin/docs/categories-and-report.md:40`, `fin/src/infra/database/category_repository.rs:312-326`) |
| Grain bought and sold by month | **yes** | `purchased_on`, `sold_on` (`fin/docs/purchases-sales-withdrawals.md:29,51`), indexed (`create_finance_tables.up.sql:203,250`) |
| R$ and average price by month | **yes** | the same rows' items with `value` (`fin/docs/purchases-sales-withdrawals.md:33,56`); a sale a fixar gains its price when it is fixed, so its month changes then |
| By harvest, by producer, by buyer | **yes** | `harvest_id`, `producer_id`, `buyer_id` on the same rows (`:26,30,48,53`) |
| Withdrawals by month | **yes** | `withdrawn_on` (`:92`), indexed (`create_finance_tables.up.sql:286`) |
| Income and one category by month | **yes** | the same category report, both kinds of category (`fin/docs/categories-and-report.md:40`) |
| Paid by supplier | **yes** | the expense report's `suppliers` (`fin/docs/expense-report.md:18`) |
| Overdue by delay, open by person or category, expected cash | **yes** (what is open now) | open installments by `due_on`, with the title's partner and category (`fin/docs/titles-and-settlements.md:14,16,35-37`) |
| Input purchases by month | **yes** | `purchased_on` (`fin/docs/input-purchases.md:26`), indexed (`create_finance_tables.up.sql:307`) |
| Grain through the scale by month | **yes** | `second_weighing_at` and the final weight (`backend/crates/weighing/docs/tickets.md:18,37`), already summed over any dates for what comes in (`backend/crates/weighing/src/infra/database/queries.rs:65-87`), indexed (`backend/crates/weighing/migrations/20261015180000_create_weighing_tables.up.sql:91`); what goes out needs the same query |
| Losses by month | **yes** | movements of kind `Loss` with `occurred_at` (`inv/docs/movements.md:17,42`), a reversal read on the original's date |
| Harvested by month; yield and cost by talhão | **yes** | `harvested_on` (`backend/crates/farming/docs/harvest-records.md:17,50`); the comparison of one harvest already answers sc/ha and R$/ha (`backend/crates/farming/docs/costs-and-yield.md:18,21,33`) |
| Own stock at a month's end | **yes**, reading a reversal on the date of what it reverses (below) | balances change only through movement lines (`inv/docs/stock-balances.md:5`); movements have `occurred_at` and are never edited or deleted (`inv/docs/movements.md:5,17`) |
| Third parties' stock at a month's end | **yes, with a limit** | same ledger, but the list of sócios left out has no history (`fin/docs/board-price-and-settings.md:33`): the past would use today's list |
| Lousa by month | **yes** | each price is an entry with `effective_at` that never changes (`fin/docs/board-price-and-settings.md:16,21`); only an unused one may be removed (`:48`) |
| Open or overdue total as it was at a past month's end | **only an approximation** | settlements are dated, but a title has no issue date, only `created_at`, and its installments may be replaced (`fin/docs/titles-and-settlements.md:23,102`) |
| Contracts to deliver and to receive, uncovered position, in the past | **no: needs stored values** | a contract's quantity is changed in place (`fin/docs/contracts.md:152`) and the change keeps no dated value to read |
| Receiving capacity in the past | **no: needs stored values** | computed from today's titles, contracts, third parties, sócios and lousa, "never stored" (`fin/docs/receiving-capacity.md:3,22-23`) |
| Any figure **exactly as the screen showed it** that day | **no: needs stored values** | corrections change or remove the old record (below) |

So the ADR's sentence holds only for the last three rows and, exactly, for the open totals. None of them is a chart of S2.

**A past month after a correction (C-3).** A chart shows the past **as the records are now**, not as they were seen then:

| Correction | How the system records it | The past month then shows |
|---|---|---|
| A transaction or settlement corrected or undone | in place, or `deleted_at` (`fin/docs/accounts-and-transactions.md:67-68`, `fin/docs/titles-and-settlements.md:112-113`) | the corrected value, in the original month, and every later balance follows |
| A purchase or sale undone | `Canceled` or `Reverted`, with no date of its own (`fin/docs/stock-and-pricing.md:37`) | without it |
| A stock movement reversed | a new movement dated **now** (`inv/docs/transfers-and-reversals.md:21`, `inv/docs/tickets-and-purchases.md:19`) | without it, **only if** the reversal is read on the original's date |
| A ticket corrected | reversed now, then posted again with the date of its weighing (`backend/crates/weighing/docs/stock.md:17`) | the corrected weight once, under the same rule. Read by its own date, the past month would hold both the wrong and the right weight |

### Acceptance criteria (S2)

Example: Carla, owner of "Cerealista Boa Safra"; today 26/11/2026; one bank account and one cash account, opened on 01/06/2026 with R$ 100.000,00 in all. All values are invented.

| Month | Entradas | Saídas | Saldo no fim |
|---|---|---|---|
| jun/26 | R$ 80.000,00 | R$ 50.000,00 | R$ 130.000,00 |
| jul/26 | R$ 60.000,00 | R$ 90.000,00 | R$ 100.000,00 |
| ago/26 | R$ 0,00 | R$ 0,00 | R$ 100.000,00 |
| set/26 | R$ 40.000,00 | R$ 155.000,00 | −R$ 15.000,00 |
| out/26 | R$ 120.000,00 | R$ 45.000,00 | R$ 60.000,00 |
| nov/26 (em andamento) | R$ 30.000,00 | R$ 20.000,00 | R$ 70.000,00 |

**Adding, editing, removing**

- **AC-25** **[Replaced by AC-82, AC-83 and AC-97:** charts come from the gallery; the groups, the defaults and the product already chosen stay**]** Given Carla taps "Adicionar card", then the same page offers "Número" (chosen, S1 unchanged) and "Gráfico". When she taps "Gráfico" and then the ready-made "Entradas e saídas por mês", then the chart is saved at the end of her dashboard with its defaults (title suggested, 6 months, size "Médio") and the page returns to the dashboard: **two taps**, nothing to type. The list is in groups (Dinheiro, Grão, and with S2d Pessoas e empresas, Balança, Insumos e lavoura), so its size never hides a chart. The grain charts share one "Produto" choice at the top of their group, already filled with the first grain product by name, for who has `product:read`: another product is one more choice, not one more list. Only a chart that can't guess its choice ("Uma categoria por mês", and those of one harvest by talhão) opens the editor on that field. "Personalizar" on a ready-made chart opens the editor instead, with the live preview.
- **AC-26** The list offers only the charts whose permission the member has and the company's kind serves (AC-17); a farm never sees "Compras e vendas de grão por mês".
- **AC-27** **[Replaced in part by AC-72 to AC-84 and AC-100:** edited on the grid, in the element's panel; a number may also show a chart by its model, but stays a number**]** Given a saved chart, when Carla edits it, then she changes its title, its choices (period, product, harvest, account, category) or its series, and its size, with the same preview, save, conflict and discard rules as a number card (AC-5); she removes it and reorders it as any card. A saved card never turns from number into chart or back.
- **AC-28** **[Replaced by [Models by size](custom-dashboard-grid.md#models-by-size);** the whole width on a phone stays**]** A chart has two sizes, "Médio" (2 of 3 columns) and "Largo" (the whole row). On a phone (360 px) every chart takes the whole width, with no horizontal scroll of the page; with 12 months, nothing is cut or overlapped [how: the designer's].
- **AC-29** **[Replaced from G8 on:** a new ready-made dashboard may start with one chart; a saved one never gains it**]** "Começar com sugestões" doesn't change: it adds the cards of AC-2 and no chart.

**Values**

- **AC-30** Given the table above, when "Entradas e saídas por mês" opens with 6 months, then it shows exactly those twelve values, and "Saldo das contas por mês" the six balances; a R$ 10.000,00 transfer from the bank to the cash account in October appears in neither series.
- **AC-31** **Correction.** Given an expense of R$ 5.000,00 dated 10/10/2026 is removed on 26/11/2026, when the dashboard is refreshed, then October shows out R$ 40.000,00 and balance R$ 65.000,00, and November's balance is R$ 75.000,00 (C-3).
- **AC-32** Given open installments to receive of R$ 8.000,00 overdue, R$ 12.000,00 due 30/11/2026, R$ 30.000,00 due in December and R$ 10.000,00 in February, and to pay of R$ 5.000,00 overdue, R$ 3.000,00 due 28/11/2026, R$ 20.000,00 in December, R$ 15.000,00 in January and R$ 40.000,00 in August 2027, then the chart shows "Vencidos" 8.000 / 5.000, nov 12.000 / 3.000, dez 30.000 / 20.000, jan 0 / 15.000, fev 10.000 / 0, mar 0 / 0, abr 0 / 0, "Depois" 0 / 40.000; the series add up to R$ 60.000,00 and R$ 83.000,00, the values of S1's two cards. A title in three installments counts each one in its own month.
- **AC-33** **Many categories.** Given, in another company, October's expenses are Combustível R$ 18.000,00, Frete 12.000,00, Energia 9.000,00, Manutenção 7.500,00, Peças 5.000,00, Escritório 3.000,00, Seguros 2.500,00, Limpeza 900,00, Telefone 600,00 and Diversos 500,00, then the chart shows the first seven, then "Outros (3 categorias)" R$ 2.000,00, always last, and "Total" R$ 59.000,00. With 8 categories or fewer, each has its own bar and there is no "Outros". Categories are ranked by the size of the value, sign aside; ties by name.
- **AC-34** A category renamed shows its new name; a category removed since keeps its amounts, by name. R$ 250.000,00 of `Compra de grão` in October isn't in the bars or the total, and the chart says so.
- **AC-35** **Negative values.** September's −R$ 15.000,00 is drawn below the zero line and written with the minus sign. A category with only a store's refund of R$ 300,00 in the month shows −R$ 300,00, on the other side of zero, and lowers the total. Zero is always on the axis, and no axis is cut to exaggerate a difference.
- **AC-36** **Empty.** August, with nothing, shows R$ 0,00 and keeps its place. A month before the company's first account shows "—", never zero. When every value of a chart is empty or zero, the card shows its empty text instead of an empty drawing, and stays on the dashboard; "Saldo das contas por mês" at zero with accounts open is a value, not empty.
- **AC-37** **Stock.** Given 1.000 sc of soybean in the company's own stock at the end of September and a ticket of 10/10/2026 posted with 300 sc, reversed on 05/11/2026 and posted again with 280 sc, then "Estoque por mês · Soja" shows out 1.280,00 sc and nov 1.280,00 sc, never 1.580,00 sc in October. The current month equals the sum of the product's own balances now.
- **AC-38** Given purchases of soybean of 4.000 sc in September, one of them of 500 sc undone in November, then September shows 3.500,00 sc and November nothing negative.
- **AC-39** **Month's edge.** A stock movement at 23:30 of 31/10/2026 in Brasília counts in October. On 01/12/2026 at 00:00 in Brasília the window moves to jul–dez.
- **AC-40** **Cards.** Given a converted card that closes on day 25 and is due on day 5, and an account of R$ 1.200,00 in "Manutenção" paid on it on 20/01/2027 in 3 installments, then "Despesas por categoria" shows R$ 1.200,00 in January and nothing for it in the months its bills are paid; "A pagar" shows R$ 400,00 in each of February, March and April until paid; and "Entradas e saídas" shows R$ 400,00 out in each month a bill is paid, nothing in January. Over the whole period: R$ 1.200,00 of expense, once, and R$ 1.200,00 out of the bank, once.

**Units, permissions, reading**

- **AC-41** **One unit per chart.** No chart mixes R$ and sacas on its axis or has two axes, and no ready-made one adds the sacas of two products; "Estoque por produto" shows only grain, in sacas, with no "Outros" and no total: the 8 products with the most stock and "Mais 3 produtos fora do gráfico." when there are 11. Values follow AC-7.
- **AC-42** **Permissions.** Given a member without `title:read` whose dashboard has "A receber e a pagar por vencimento", then the card shows "Sem permissão para ver este dado." and the API answer carries **no value, month total or category name** of it; the chart returns with the permission (AC-16). In "Despesas por categoria", a member with neither payroll permission gets no "Pessoal" amount in any field, the total is named "Total sem pessoal", and the notice shows always, whether or not there is payroll in the period. A product, or a chart, of another company is never read (AC-15).
- **AC-43** **Exact numbers.** **[Replaced in part by [Models by size](custom-dashboard-grid.md#models-by-size):** in small sizes the table opens with "Ver tudo"; the screen reader always has it**]** Every value of the chart is written on the card as text: beside each bar, and in a table of months under the columns, with no tap or hover needed. A screen reader reads the title, one sentence about the chart, and the table. The two series differ by name and by pattern, not only by color; contrast and keyboard follow the design system.
- **AC-44** **Failure and load.** A chart that fails shows "Não foi possível calcular." with "Tentar de novo", alone (AC-6). Each figure of a chart is one read of its module, whatever the number of months, inside S1's limits (ADR 0030 D7). How many charts fit: AC-59. No value goes to a table, a cache or a log (AC-18).
- **AC-45** **Nothing changes for who has no chart.** Given a dashboard saved in S1, then after the release its cards, order, sizes, titles and values are the same and nothing is rewritten. The audit, the export, and the purges treat a chart as a card (AC-19 to AC-23): its title is personal data; the export has its choices, series names and formulas, never its values. The assistant stays out (AC-24).

**More ready-made charts**

- **AC-46** **Sobra do mês and one account.** Given the first table, then "Sobra do mês" shows jun R$ 30.000,00, jul −R$ 30.000,00, ago R$ 0,00, set −R$ 115.000,00, out R$ 75.000,00 and nov R$ 10.000,00: together −R$ 30.000,00, from the opening R$ 100.000,00 to R$ 70.000,00. "Saldo por conta" shows bank R$ 58.000,00 and cash R$ 12.000,00. With only the cash account chosen, the R$ 10.000,00 transfer of AC-30 counts as an entry of October.
- **AC-47** **Caixa previsto.** Given today's R$ 70.000,00 and the open installments of AC-32, then it shows nov R$ 82.000,00 (70.000 + 8.000 + 12.000 − 5.000 − 3.000), dez R$ 92.000,00, jan R$ 77.000,00, fev, mar and abr R$ 87.000,00, and "Depois" R$ 47.000,00, the value of S1's "Caixa projetado" (70.000 + 60.000 − 83.000). A month below zero is drawn and written as AC-35.
- **AC-48** **Contas vencidas por atraso.** Given that AC-32's overdue R$ 8.000,00 to receive are R$ 5.000,00 due 10/11/2026 (16 days) and R$ 3.000,00 due 01/09/2026 (86 days), and the R$ 5.000,00 to pay were due 20/08/2026 (98 days), then "Até 30 dias" shows 5.000 / 0, "31 a 60" 0 / 0, "61 a 90" 3.000 / 0 and "Mais de 90" 0 / 5.000. An installment due today isn't overdue.
- **AC-49** **Grain in sacas, reais and price.** Given another cerealista with no soybean before September and these figures (500 sc of October's sales have no price yet):

  | Soja | Comprado | Vendido | Valor comprado | Valor vendido | Estoque no fim | Lousa no fim |
  |---|---|---|---|---|---|---|
  | set/26 | 3.500 sc | 1.400 sc | R$ 385.000,00 | R$ 168.000,00 | 2.100 sc | R$ 112,00 |
  | out/26 | 2.000 sc | 2.500 sc | R$ 228.000,00 | R$ 242.000,00 | 1.600 sc | R$ 115,00 |
  | nov/26 (em andamento) | 0 sc | 500 sc | R$ 0,00 | R$ 61.500,00 | 1.100 sc | R$ 118,00 |

  then "Preço médio de compra e de venda por mês" shows set R$ 110,00 and R$ 120,00, out R$ 114,00 and R$ 121,00 (R$ 242.000,00 ÷ 2.000 sc priced, not 2.500), and nov "—" ("Sem compra com preço") and R$ 123,00. When the 500 sc are fixed at R$ 125,00, October's sale value becomes R$ 304.500,00 and its average R$ 121,80. "Estoque pela lousa" shows Soja R$ 129.800,00 (1.100 × 118,00); a product with stock and no lousa has no bar and is named under the chart, never counted as R$ 0,00.
- **AC-50** **Third parties and harvest.** Given that at the end of October a producer had 800 sc of soybean and another −200 sc, neither a sócio, then "Estoque de terceiros por mês · Soja" shows 800,00 sc in October, not 600. A sócio's grain is in no month, also before he became one, and the chart says so. With one harvest chosen, only its purchases, sales or balances count, and the card names it.
- **AC-51** **People.** In a chart by person, the first seven and "Outros" follow AC-33; two partners of the same name stay two bars; a sale without a buyer is in "Sem comprador"; a removed or purged partner shows as the figure's own screen shows them. A member without one of the chart's permissions receives no name (AC-42). The charts by account, harvest or category follow AC-33 too. The two by talhão are ratios, which don't add up: they show the 8 largest and "Mais 3 talhões fora do gráfico.", with no "Outros" and no total.
- **AC-52** **Farm.** A farm is offered the money charts, "Estoque por mês", "Estoque por produto", "Estoque por safra", "Vendas de grão por mês", and with S2d those marked both or `Farm`; never a lousa, purchase, withdrawal, scale or third-party chart, nor their figures in the builder (AC-17).

**Calculations**

- **AC-53** **A formula by month.** Given AC-49, when the member builds "Vendido ÷ comprado" as Vendido ÷ Comprado in percent, then it shows set 40,00 %, out 125,00 % and nov "—" with "Divisão por zero"; September and October still show. "Estoque × lousa" shows set R$ 235.200,00, out R$ 184.000,00 and nov R$ 129.800,00 with no warning (sc × R$/sc = R$, AC-11). "Venda − compra por saca" shows set R$ 10,00/sc, out R$ 7,00/sc and nov "—" with "Sem compra com preço", never R$ 123,00.
- **AC-54** **In the month and at its end.** Given the first table, when Carla builds "Meses de caixa" = Saldo das contas ÷ Saídas, then the readout says "Saldo das contas (no fim do mês) ÷ Saídas (no mês)", the informative line shows, and the values are jun 2,6000, jul 1,1111, ago "—" ("Divisão por zero"), set −0,0968, out 1,3333 and nov 3,5000.
- **AC-55** **Series and units.** A chart has 1 to 3 series, each with its name. "Entradas" (R$) with "Comprado" (sc) isn't saved: the field shows the units message, and nothing changes. "Entradas" with a series "Meta" of the fixed number 100000 is saved, and "Meta" reads R$ 100.000,00 in every month. A formula that adds R$ and sc is saved with AC-11's warning, in the editor and on the card. The 13th number in the chart is refused with S1's message.
- **AC-56** **Only figures with a value in each month.** The builder's list has no contract, receiving capacity, uncovered position, open or overdue total, or count, and shows the sentence that says why. The API refuses such a figure in a chart, and "safra atual", also when the screen is bypassed.
- **AC-57** **One figure without permission hides the chart.** Given "Meses de caixa" and a member who loses `account:read`, then the chart shows "Sem permissão para ver um dos dados deste card." and the answer carries no value of **any** series or month, nor of the figures behind them (AC-14). The preview follows the same rule. A figure of another company, or removed, shows S1's "Produto ou safra não encontrado.".
- **AC-58** **Personalizar.** **[Replaced in part, for S2c:** in the element's panel, with the formula bar for each series, not on a page with chips**]** Given "Sobra do mês", when Carla taps "Personalizar", then the editor shows Entradas − Saídas with the same six values; she adds a series "Meta", saves, and the chart keeps its place and size. "Despesas por mês" opens as "Despesas com pessoal" for who has a payroll permission and as "Despesas sem pessoal" for who doesn't. "Caixa previsto por mês" shows its title, choices and size, and the sentence that its calculation can't be changed. Leaving without saving changes nothing.

**How many**

- **AC-59** **Every card may be a chart:** up to **24**, S1's limit of cards, with no smaller limit for charts [the Architect confirms by measuring; if the server needs a lower number, it comes back to the user with the measurement]. Each chart is reached by scrolling, one column on a phone, and the numbers' cards never wait for a chart.
- **AC-60** **Charts load as they come into view.** Given 20 charts, when the home opens, then the number cards load as today, the charts on the screen and the next one load, and each other loads when the member scrolls near it or reaches it by keyboard or screen reader; its space is already there, so nothing jumps. "Atualizar" recalculates what was loaded, and the rest when it is reached. "Atualizado às" is the time of the oldest value on the screen. One slow chart stops no other.

### Texts for the user's approval (S2)

**All waiting for the user's approval.** Texts of S1 are reused where they exist.

| Where | Text |
|---|---|
| Kind of card | Número · Gráfico |
| Ready-made list | Gráficos prontos · Toque em um gráfico para adicionar ao seu painel. · Personalizar |
| No chart to offer | Não há gráficos para o que você pode ver agora. |
| Groups of the list | Dinheiro · Grão · Pessoas e empresas · Balança · Insumos e lavoura · Produto dos gráficos de grão |
| Chart names and suggested titles | the 34 names of the tables in [The charts](#the-charts), column "Chart" |
| With a product, a harvest, an account or a category | {gráfico} · {produto} · {gráfico} · {produto} · {safra} · {gráfico} · {conta} · {categoria} por mês |
| Added (toast) | Gráfico adicionado. |
| Period | Período · Últimos 6 meses · Últimos 12 meses · Este mês · Mês passado · Este ano · Ano passado |
| Choices | Todas as contas · Todas as safras · Categoria · Escolha a categoria. · Escolha a safra. |
| Current month | {mês} (em andamento) |
| Series | Entradas · Saídas · A receber · A pagar · Compras · Vendas · Compra · Venda |
| Due columns | Vencidos · Depois |
| Delay columns | Até 30 dias · 31 a 60 dias · 61 a 90 dias · Mais de 90 dias |
| Bars without a name | Sem safra · Sem comprador · Sem fornecedor informado |
| Rest and total | Outros ({n} categorias) · Outros (1 categoria) · Total · Total sem pessoal |
| Payroll | Pessoal · Sem os gastos com pessoal: você não tem permissão para ver. |
| Left out of the expenses | Compra de grão e impostos retidos não entram neste gráfico. |
| Products left out | Mais {n} produtos fora do gráfico. · Mais 1 produto fora do gráfico. |
| Compensations note (charts 4, 9, 10 and 11) | to be written |
| Money dated after this month (charts 1, 2 and 5) | to be written |
| Entries note | Transferências entre as suas contas não entram. |
| Outros of the other bars | Outros ({n} nomes) · Outros (1 nome) · Outras ({n} contas) · Outras (1 conta) · Outras ({n} safras) · Outras (1 safra) · Outros ({n} produtos) · Outros (1 produto) |
| Talhões left out | Mais {n} talhões fora do gráfico. · Mais 1 talhão fora do gráfico. |
| Stock note | Estoque da companhia, todas as safras. · Estoque da companhia, safra {safra}. |
| One account note | Com uma conta só, as transferências contam como entrada ou saída. |
| Sobra note | É o que entrou menos o que saiu das contas. Não é o lucro. |
| Caixa previsto note | Saldo de hoje mais o que há para receber, menos o que há para pagar. O que está vencido entra neste mês. |
| Price note | Só o que já tem preço. |
| Third parties note | Sem o grão dos sócios, pela lista de sócios de hoje. |
| Farm sales note | Só o grão que saiu do estoque da própria fazenda. |
| Payroll left out | Contas de pessoal não entram neste gráfico. |
| Card bills left out | Faturas de cartão ficam de fora. |
| No lousa | Sem lousa, fora do gráfico: {produtos}. |
| Scale note | Pelo peso final, sem as pesagens avulsas. |
| Builder entry | Monte o seu gráfico · Faça uma conta com os números do sistema e veja o resultado mês a mês. |
| Builder, figures not listed | Só aparecem números com valor em cada mês. Contratos, capacidade de recebimento e contas em aberto só têm o valor de hoje. |
| Builder, series | Séries do gráfico · Nome da série · Adicionar série · Remover série · Dê um nome para a série. · Use até 40 caracteres. · O gráfico chegou ao máximo de 3 séries. |
| Words after a figure | (no mês) · (no fim do mês) |
| In the month and at its end | Esta conta junta o que aconteceu no mês com o que havia no fim do mês. |
| Different units | As séries têm unidades diferentes (R$ e sc). Use a mesma unidade em todas ou faça outro gráfico. |
| Only fixed numbers | Escolha pelo menos um número do sistema. |
| Personalizar, fixed calculation | A conta deste gráfico é fixa. Você pode mudar o título, as opções e o tamanho. |
| Month without a value | Divisão por zero · Sem conta neste mês · Sem compra com preço · Sem venda com preço · Sem lousa neste mês |
| Loading | Carregando gráfico… |
| Empty (the other charts) | Nenhuma conta vencida. · Nenhuma receita neste período. · Nada neste período. |
| Empty | Nenhuma entrada ou saída neste período. · Nenhuma conta cadastrada. · Nada em aberto para receber ou pagar. · Nenhuma despesa paga neste período. · Nenhuma compra ou venda neste período. · Nenhum estoque neste período. · Nenhum grão em estoque. |
| Month with no account yet | — (read as "sem conta neste mês") |
| Sentence for the screen reader | {título}, de {mês} a {mês}. Os valores estão na tabela abaixo. |
| Size hint | none: a chart takes the width of any other card, from 4 to 12 of the 12 columns ([custom-dashboard-grid](custom-dashboard-grid.md)) |
| Limit | S1's limit of cards, no new text |

### Out of scope (S2)

- Line and pie charts (C-2), colors chosen by the member, zoom.
- Values stored by day, and every figure that needs them; the charts of "Left out, and why"; weeks or days as the step; free dates.
- A member's formula by category or product; "safra atual" in a chart; a month compared with another month inside a formula.
- Later, from the records that exist: opening a category's or a person's titles on tap.
- Charts in "Começar com sugestões", built by the assistant (S3), or in the export as images.

### Open questions (S2)

C-1 to C-5 are answered ([Decisions](#decisions-user)).

| # | Question | Options | Recommendation |
|---|---|---|---|
| C-6 | May the home show **names** of producers, buyers, clients and suppliers in the bars (charts 22, 23, 24, 26, 27)? | (a) yes, only to who may already see those names and values on their own screens; (b) no charts by person on the home, because someone beside the screen reads them | (a): each member chooses to add the chart, and the permission is the same. It blocks only those five charts. **Decided (user, 2026-12-24): (a).** |
| C-7 | When does "Monte o seu gráfico" come? | (a) after money and grain, so it starts with all their figures; (b) right after money, sooner, but at first only with money figures, and the grain charts wait | (a): it keeps the order of C-1. **Decided (user, 2026-12-24): (a).** |

### For the Architect (ADR 0030)

1. Correct the S2 row of D12: only the figures the table above marks need values stored by day.
2. How a chart is stored: `kind: chart` with either a ready-made chart id and its choices, or the `series` of `{ label, formula }` that D2 left room for (S2c); the labels as personal data (D8); whether `layout_schema` changes; and what an older build or an open tab does with a layout that has a chart (today an unknown `kind` makes the whole layout unreadable, `backend/crates/dashboard/src/infra/layout_json.rs:67`).
3. The answer's shape for a list of points in `GET /dashboard/values` and the preview, with each value as D5's exact rounded string.
4. The new read-only queries in `finance` and `inventory`: one statement per chart for every month (D7), checked with `EXPLAIN`. The known risks: the own stock at a month's end reads every line of the product, and the open installments by due month.
5. The own-stock query dates a `Reversal` by the movement it reverses (`origin_id`), for the reason in "A past month after a correction".
6. New permissions the catalog reads: `transaction:read`, and `payroll_summary:read` or `payroll:read` for "Pessoal". When a permission is partial, how the answer says so without an amount.
7. One shared definition of the accounts in "Saldo das contas" with #146, so the card and both charts change together.
8. Whether the drawing needs a library (Recharts is named by the design system but is not installed) or plain HTML and CSS, as the expense report's bars.
9. **24 charts** (AC-59), after measuring. Two limits of S1 may bind first: the 48 calls, counted today over the whole dashboard, and the 32 KB of the layout, which 24 charts with full formulas may pass. With AC-60 a request evaluates one or a few cards, so the 48 may count per request; say what the member then sees at a save.
10. Loading by view (AC-60): `POST /dashboard/preview` already evaluates one stored card by `card_id` (D6). How `GET /dashboard/values` leaves the charts out, how many charts one screen asks at once under the cap of 2 evaluations per member, and that two charts may read two different moments.
11. The formula by month: a figure as a list of months instead of one number, a missing month apart from zero, one read per figure for the whole window, and the evaluator run once per month.
12. The catalog: which figures have a monthly value, "in the month" or "at the month's end"; charts and number cards share the same metric where the figure is the same (`finance.account_balance`, `inventory.stock`, `finance.board_price`).
13. New sources of S2d: `weighing` and `farming` ports, `ticket:read`, `field_harvest:read`, `field_cost:read`, and names in the answer (charts by person), which are never logged.
