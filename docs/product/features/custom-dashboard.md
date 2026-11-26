# Custom dashboard (painel personalizado na tela inicial)

**Status:** S1 ready (Q-1 to Q-8 decided 2026-11-18 ~16:50; Q-4, card titles in the audit, the export and the number type decided 2026-11-19 ~00:57; Q-A to Q-D decided 2026-11-26); one open question, Q-E, needed before S1's screens · S2 to S5 later · **Backlog:** #80 · **Modules:** new `dashboard` (the member's cards, their layout and formulas; reads the other modules through their public queries), `finance`, `inventory` (sources, read only), `party` (member removed, purges), `audit`, `data_export`, `app` (wiring, the home route), frontend (the home `/`) · **Company kinds:** every kind; the catalog follows each module's kinds · **Architecture:** ADR 0030 (being rebuilt by the Software Architect)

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
| Q-2 | **Today's home cards stay on top, as "Avisos"**; the member's dashboard comes below | same |
| Q-3 | **Combining different units is allowed, with a warning** | same |
| Q-4 | **The first cards are the PO's suggestion list** (AC-2) | 2026-11-19 ~00:57 |
| Q-5 | **A new member starts empty**, with "Começar com sugestões" | 2026-11-18 ~16:50 |
| Q-6 | **The current harvest is the one whose period contains today** | same |
| Q-7 | **The assistant builds cards in a later slice** (S3) | same |
| Q-8 | **One dashboard per company**: a member of two companies has one in each | same |
| Addition | **In the future, ready-made dashboards made by the assistant**, which a member can use as a base for their own (S5) | same |
| — | Exact arithmetic: the formulas compute with exact rational numbers (the `num-rational` dependency, on ADR 0030's conditions, with the `cargo deny`/`cargo audit` gate); rejected: `rust_decimal` | 2026-11-19 ~00:57 |
| — | **Card titles are personal data in the audit trail**, anonymized on the user's purge and cleared on the company's purge; rejected: titles out of the audit, or kept unprotected | same |
| — | **The company export includes the dashboards of its current members: layout and titles, never values**; rejected: dashboards out of the export | same |
| Q-A | The reconstructed suggestion list is approved, **with a change**: the suggestions follow the modules the company uses; a farm (`Farm`) never gets the contracts' to deliver/to receive cards nor the receiving capacity; no suggestion becomes an empty card. "Saldos negativos" is **informational, not an alert**: producers' negative balances are normal | 2026-11-26 |
| Q-B | The home is for **whoever has a card in "Meu painel" or an "Avisos" card**; everyone else keeps the redirect to their first menu entry | 2026-11-26 |
| Q-C | Overlapping harvests are normal (soybean and the corn safrinha overlap every year): **the current harvest is resolved per crop (cultura)**, never a single "most recent" harvest; a crop with none shows "Nenhuma safra em andamento" | 2026-11-26 |
| Q-D | The dashboard is a preference: **deleted when the member is removed from the company** | 2026-11-26 |

## Slices

| Slice | Delivers | Status |
|---|---|---|
| S1 | The home with "Avisos" on top and "Meu painel" below: number cards from the catalog, filters (product, harvest), formulas with + − × ÷, fixed numbers and parentheses, the units warning, "Começar com sugestões", order and size of the cards, audit, export, purges (AC-1 to AC-24) | ready (Q-E before the screens) |
| S2 | Charts: a measure over time or split by product/harvest | idea; specified with the user after S1 |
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
| Saldo das contas | R$ | account (optional; all by default) | [finance, accounts](../../../backend/crates/finance/docs/accounts-and-transactions.md) | `account:read` | every kind with `finance` |
| A receber em aberto | R$ | due until (optional) | [finance, titles](../../../backend/crates/finance/docs/titles-and-settlements.md) | `title:read` | same |
| A pagar em aberto | R$ | due until (optional) | same | `title:read` | same |
| Vencidos a receber / a pagar | R$ | — | same | `title:read` | same |
| Estoque | sc (grain), or the product's unit | product; harvest (default: the current one, Q-6); the company's own or third parties' | [inventory, Stock balances](../../../backend/crates/inventory/docs/stock-balances.md) | the balances' read permission | every kind with `inventory` |
| Saldos negativos (quantidade), informational (Q-A) | count | — (company-wide) | [inventory, Stock balances](../../../backend/crates/inventory/docs/stock-balances.md) (`negative=true`) | same | same |
| Contratos: a entregar / a receber | sc | product, harvest | [contracts-totals](contracts-totals.md) | `contract:read` | as contracts-totals AC-14 (a farm: sale side only) |
| Contratos sem via assinada | count | — | [finance, contract attachments](../../../backend/crates/finance/docs/contract-attachments.md) | `contract:read` | every kind with contracts |
| Posição da safra: comprado, vendido, descoberto | sc | product, harvest | [finance, harvest position](../../../backend/crates/finance/docs/harvest-position.md) | the position's permission | `GrainMerchant` (a farm's read-only position as #58) |
| Preço médio de compra / de venda | R$/sc | product, harvest | same | same | same |
| Capacidade de recebimento | R$ and sc | — | [finance, receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md) | the panel's permission | `GrainMerchant` |
| Preço da lousa em vigor | R$/sc | product | [finance, lousa](../../../backend/crates/finance/docs/board-price-and-settings.md) | the lousa's read permission | `GrainMerchant` |

The exact figures, permissions and kinds of each source are those of its module doc; the Architect maps each one to its public query (ADR 0030). A measure added to the catalog later is a change to this table.

## Acceptance criteria

Example: owner Carla of the cerealista "Cerealista Boa Safra"; harvests "Soja 2025/26" (01/09/2025 to 31/08/2026) and "Soja 2026/27" (01/09/2026 to 31/08/2027); today 26/11/2026.

### The home

- **AC-1** Given Carla opens the home, then she sees on top a section **"Avisos"** with today's home cards, unchanged (their rules, permissions and empty states, [contract-signed-copies](../../../frontend/docs/design/screens/finance/contract-signed-copies.md), [contracts-totals-home-card](../../../frontend/docs/design/screens/finance/contracts-totals-home-card.md)), and below it **"Meu painel"** with her cards (Q-2). "Precisa de atenção" is renamed "Avisos". **Who lands on the home (Q-B):** a member who has at least one card in "Meu painel" or one "Avisos" card they may see; any other member keeps today's redirect to their first menu entry ([navigation](../../../frontend/docs/design/system/navigation.md), the home redirect), so nobody lands on an empty page; the home stays reachable from "Resumo" in the menu for who may see it [the menu entry's visibility: the designer's].
- **AC-2** Given a member with no card in this company (Q-5), then "Meu painel" is empty with "Monte seu painel com os números que você acompanha." and two actions, **"Começar com sugestões"** and "Adicionar card". "Começar com sugestões" adds, in this order, the suggestions whose source the member may read and whose module the company uses (Q-4, Q-A). A suggestion the company's kind or modules don't have is never added, and none is added as an empty card: a farm never gets cards 6 and 7, and card 5 only for products with a balance:
  1. "Saldo das contas" (R$, every account);
  2. "A receber em aberto" (R$);
  3. "A pagar em aberto" (R$);
  4. "Caixa projetado" = Saldo das contas + A receber em aberto − A pagar em aberto (R$; a formula, so the member sees one);
  5. "Estoque da empresa" per grain product the company has a balance of, current harvest of its crop (sc);
  6. "Contratos: a entregar" and "Contratos: a receber", current harvest per crop (sc) — grain merchant;
  7. "Capacidade de recebimento" (sc) — grain merchant;
  8. "Preço médio de compra", current harvest (R$/sc) — grain merchant;
  9. "Saldos negativos (quantidade)": informational, shown as a plain number with no alert color, icon or warning wording (Q-A: producers' negative balances are normal).
  The added cards are ordinary cards: the member changes or removes them; the action is offered only while the dashboard is empty.
- **AC-3** A member who becomes a member of a company starts with an empty dashboard there, even if they have one in another company (Q-5, Q-8); nobody's dashboard is copied.

### Cards

- **AC-4** "Adicionar card": the member picks a measure of the catalog (only those they may read and the company's kind has), its filters, and types a title (suggested from the measure, e.g. "Estoque · Soja · Soja 2026/27"); the card shows the value, its unit, and the filters in words [title length and characters: the Architect's and the designer's].
- **AC-5** The member reorders the cards, picks each card's size from the designer's sizes, edits a card (measure, filters, formula, title) and removes it, with no confirmation beyond the designer's; every change is saved for that member in that company only (Q-1, Q-8).
- **AC-6** Values are computed when the home opens and on "Atualizar", each card on its own: a slow or failing source shows the card with "Não foi possível calcular." and "Tentar de novo", and never blocks the other cards or the "Avisos"; the page shows "Atualizado às 14:32".
- **AC-7** Numbers in pt-BR: R$ with two decimals ("R$ 1.234.567,89"), sacas with two decimals ("3.000,00 sc"), counts without decimals, R$/sc with two decimals ("R$ 128,50/sc").

### Current harvest (Q-6, Q-C)

- **AC-8** Given a card with "safra atual" for soybean, then the harvest used is the company's soybean harvest whose period contains today's date in Brasília time: on 26/11/2026, "Soja 2026/27"; on 01/09/2027 it moves to the next one by itself, and the card says which harvest it used ("Safra atual: Soja 2026/27"). A card may also name a fixed harvest, which never moves.
- **AC-8a** "Safra atual" is resolved **per crop** (Q-C): harvests of different crops overlap normally (e.g. "Soja 2026/27" and "Milho safrinha 2027"), and each crop uses its own current harvest; a card covering several crops shows one line per crop, each naming its harvest; a crop with no harvest containing today shows "Nenhuma safra em andamento" on its line, with no value, and never falls back to another harvest [two harvests of the same crop containing today: Q-E].

### Formulas

- **AC-9** A formula card combines catalog measures (each with its filters) and fixed numbers with **+ − × ÷** and parentheses, e.g. "Caixa projetado" = Saldo das contas + A receber em aberto − A pagar em aberto; "R$ por saca" = Saldo das contas ÷ Estoque da empresa; "Meta 10 %" = A receber em aberto × 0,10.
- **AC-10** The result is exact (rational numbers, no rounding until it is shown) and shown rounded half up to the unit's decimals (AC-7).
- **AC-11** The result's unit: + and − of the same unit keep it; × or ÷ by a fixed number keeps it; R$ ÷ sc is R$/sc; sc × R$/sc is R$. **Any other mix is allowed with a warning** (Q-3): the card shows the number without a unit and "Atenção: este card combina unidades diferentes (R$ e sc)." both in the editor and on the card.
- **AC-12** A division by zero (e.g. no stock) shows "—" and "Divisão por zero" on the card, never an error page, and the other cards still show.
- **AC-13** The editor refuses a formula that can't be read (an operator without a number, unbalanced parentheses, an empty formula) with the field's message, e.g. "Fórmula incompleta: falta um número depois de ×." [wording: the designer's]; nothing is saved until it is valid [the maximum size of a formula and of a fixed number: the Architect's].
- **AC-14** A formula uses only what the member may read: any measure they can't read makes the whole card "Sem permissão para ver um dos dados deste card." and no partial value is shown.

### Permissions and isolation

- **AC-15** A member sees and changes only their own dashboard, in the active company; no other member (an owner included) sees it on a screen or through the API (another member's: 404).
- **AC-16** Given a member loses a permission (e.g. `title:read`), then the cards that read it show "Sem permissão para ver este dado." with no value, and come back by themselves if the permission returns; the cards are not removed.
- **AC-17** The catalog and the values follow the company kind: a farm never sees the lousa, the receiving capacity, or the purchase side of contracts (contracts-totals AC-14, [company kinds](../../../backend/crates/finance/docs/company-kinds.md)).
- **AC-18** Building the dashboard has no load the other screens don't have: values are read through the modules' existing reads, with limits on how many reads one member and one company run at once [the numbers: ADR 0030]; a value is never kept in the dashboard's tables, the cache or a log.

### Audit, export and purges

- **AC-19** Every change to a dashboard (card added, edited, removed, reordered, "Começar com sugestões") is a change record of the member, with the cards' titles marked as **personal data** ([audit](../../../backend/crates/audit/CLAUDE.md), `personal_fields`); values are never in the audit.
- **AC-20** On the member's user purge, the titles in those records are anonymized ("[anonymized]"); on the company's purge, the records' contents are cleared as for every change record of the company.
- **AC-21** The company export (#14) includes the dashboards of **current members**: per member, the cards in order with title, measure, filters, formula and size; **never a value** [folder and format: the Architect's with `data_export`].
- **AC-22** A member removed from the company: their dashboard in that company is deleted when they are removed (Q-D: it is a preference); it is no longer shown nor exported, and if they come back they start empty (AC-3).
- **AC-23** On `CompanyPurged`, every dashboard of the company is deleted; on a user purge, that user's dashboards in every company are deleted.
- **AC-24** The assistant (MCP) has no dashboard operation in S1 (S3, Q-7): every dashboard route is `closed` to it.

## Out of scope (S1)

- Charts (S2), the assistant (S3), the company model (S4), ready-made dashboards (S5).
- Measures outside the catalog, free queries, or text typed as a formula over the database.
- Sharing a dashboard with another member, or a TV/kiosk view.
- Alerts or notifications from a card's value.
- Values in the export, or a history of values.

## Open questions

Q-A to Q-D were answered on 2026-11-26 (Decisions).

- **Q-E — Two harvests of the same crop containing today.** Inventory forbids overlap only for the same crop **and type** ([products and harvests](../../../backend/crates/inventory/docs/products-and-harvests.md)), so a corn 1ª safra (verão) and a corn safrinha may both contain today; Q-C (per crop) doesn't say which one a corn card uses. (a) Resolve per crop and type: the card shows one line per harvest in progress ("Milho verão 2026/27" and "Milho safrinha 2027"); (b) per crop, the one that started most recently; (c) the member picks the type on the card. **Recommendation: (a)**: it follows Q-C's "overlap is normal" and hides nothing. With (a), a formula that uses a "safra atual" measure names the product and the type, so it reads one value.

## Notes for the team

- The home's "Avisos" cards keep their own components and rules; they are not catalog cards and can't be removed by the member.
- Values are always computed from the modules' reads at view time; the `dashboard` module stores only the member's layout, titles, measures, filters and formulas.
- Additive only: a new module and its tables; no other module's table changes.
- Next owners: Software Architect (ADR 0030: the module, the catalog's queries, the formula's storage and evaluation with `num-rational`, the read limits, audit fields, export, purges, the OpenAPI), Product Designer (the home with "Avisos" and "Meu painel", the card editor, the formula editor, warnings and errors), `backend-dev`/`backend-qa`, `frontend-dev`/`frontend-qa`, `security-qa` (isolation per member, permission per source, titles as personal data, the new dependency).
