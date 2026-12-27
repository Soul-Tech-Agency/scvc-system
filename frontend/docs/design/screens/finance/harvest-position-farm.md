# Posição da safra (fazenda)

**Route:** `/comercial/posicao-da-safra` (the safra in `?safra={id}`) · **Layout:** App · **Users:** the farm's owner or manager (how much of the safra is produced, how much is already sold, what is left to sell) · **Permission to open:** owner, or any of `field_cost:read` (produced) and `contract:read` (sold); the safra picker needs `harvest:read` · **Company kinds:** `farm` only; a grain merchant's page is `harvest-position.md` (same route, chosen by the company's kind)
Rules: `backend/crates/finance/docs/harvest-position.md` ("The farm's harvest position"), `backend/crates/finance/docs/company-kinds.md`, `backend/crates/farming/docs/costs-and-yield.md` (harvest comparison), `backend/crates/finance/docs/contracts.md`. Feature specs: `docs/product/features/farm-vs-grain-merchant.md` (slice 2, AC-9 to AC-11) and `docs/product/features/harvest-position-delivered.md` (#114). Patterns: `design-system.md` 3.5, 6.2, 6.6, 6.7, 7.1.

## Purpose

The farm sells its harvest by contract. This page answers one question for one safra: how much did I produce, how much did I already sell, how much is fixed, how much did I already deliver, and how much is still to deliver and to sell. It is read-only and has no backend of its own: the frontend composes two reads of the farm's company.

It is **not** the grain merchant's position: no purchases, average prices, margin, balances per owner, sobra técnica, or "Fechar safra". The farm's balance at the cerealista is not shown (Pending in `finance`, backlog #61).

## Layout

```
+------------------------------------------------------------------------------+
| Posição da safra                                                             |
| Quanto você colheu, quanto já vendeu em contrato, quanto já entregou e       |
| quanto falta entregar e vender.                                              |
|                                                                              |
| [ Safra: Soja 2025/26 v ]                       Atualizado às 14:32 [Atualizar]|
|                                                                              |
| +----------------------+ +----------------------+ +------------------------+ |
| | Produzido            | | Vendido em contrato  | | A vender               | |
| | 12.000,00 sc         | | 8.000,00 sc          | | 4.000,00 sc            | |
| | das colheitas        | | 2 contratos          | | produzido menos vendido| |
| +----------------------+ +----------------------+ +------------------------+ |
| +----------------------+ +----------------------+ +------------------------+ |
| | Fixado               | | Entregue             | | A entregar             | |
| | 6.000,00 sc          | | 4.500,00 sc          | | 3.000,00 sc            | |
| | preço fechado        | | vendas lançadas nos  | | contratos abertos      | |
| |                      | | contratos            | |                        | |
| +----------------------+ +----------------------+ +------------------------+ |
| Encerrado sem entregar: 500,00 sacas                                         |
| Cargas que saíram direto da cerealista só entram em «Entregue» quando a      |
| venda é lançada nesta fazenda.                                               |
|                                                                              |
| Contratos de venda desta safra                            [ Ver contratos ]  |
| Comprador  Contrato              Quantidade    Entregue  A entregar  Fixado  |
| Empresa B  004/2026                5.000 sc    2.000 sc    3.000 sc  5.000 sc [Fixo]   |
| Empresa C  005/2026 [Encerrado]    3.000 sc    2.500 sc           —  1.000 sc [A fixar]|
+------------------------------------------------------------------------------+
```

Region order: `PageHeader`; filter bar (safra, refresh time, "Atualizar"); six figure cards; (when there is any) the line of the closed rest; the note on what "Entregue" counts; (when there is any) the `Alert` of excess; the table of the safra's sale contracts. `max-w-5xl`.

Components: `PageHeader`, `HarvestSelect` (any crop, no "Todas": a safra is required), six figure cards (the `surface` groups already on the page), `Quantity`, `Alert`, `Table` (no paging inside the page; the list is the safra's contracts), `StatusBadge`, `ContractStatusBadge`, `Button` (outline, link), `Skeleton`, `Empty`, `RequirePermission`.

## The figures

All in sacas, `Quantity` with `tabular-nums`, right-aligned in the table.

| Card | Text | How it is built in the frontend | From |
|---|---|---|---|
| Produzido | "Produzido", note "das colheitas" | the sum of `sacks` of the rows of `GET /farming/reports/harvest?harvest_id=`, one row per plantio (hundredths of a saca) | `sacks` |
| Vendido em contrato | "Vendido em contrato", note "{n} contratos" ("1 contrato") | the sum of `quantity` of the contracts of `GET /contracts?kind=sale&harvest_id=` (removed ones are not listed) | `quantity` |
| A vender | "A vender", note "produzido menos vendido" | Produzido − Vendido em contrato; when below 0 the card shows 0 sc and the alert below appears | derived; drawn only with both blocks readable |
| Fixado | "Fixado", note "preço fechado" | the sum, per contract, of `quantity` when `pricing` is `fixed` and of `fixed` when `to_be_fixed` | `pricing`, `quantity`, `fixed` |
| Entregue | "Entregue", note "vendas lançadas nos contratos" | the sum of `delivered` of the same contracts, open and closed: the number on each contract's page | `delivered` |
| A entregar | "A entregar", note "contratos abertos" | the sum, per **open** contract, of `quantity` − `delivered`, never below 0: a contract delivered beyond its quantity adds 0 and takes nothing from another | `status`, `quantity`, `delivered` |

The order is the reading order: the harvest first (Produzido, Vendido em contrato, A vender: the third is the first minus the second), then the contracts (Fixado, Entregue, A entregar). Entregue and A entregar are always side by side from 640 px while A vender is drawn.

- **Excess.** When Vendido em contrato is above Produzido, "A vender" shows "0 sc" and an `Alert` (`warning`, `role="status"`, icon `TriangleAlert`) sits right above the table: "Vendido acima do produzido: {n} sacas" (n = the difference, formatted `1.234,56`). Color is never the only signal: the icon and the words carry it.
- **Closed rest.** When a closed contract has less delivered than its quantity, a plain line sits right below the cards: "Encerrado sem entregar: {n} sacas" (n = the sum of `quantity` − `delivered`, when positive, of the closed contracts, formatted `1.234,56`). It stays inside Vendido em contrato and never returns to A vender. Without one, or when the sum would read 0,00 (less than 300 g), the line isn't drawn.
- **What "Entregue" counts.** With the contracts loaded, below the cards (and the closed rest), in `text-muted-foreground`: "Cargas que saíram direto da cerealista só entram em «Entregue» quando a venda é lançada nesta fazenda."
- **No contract yet:** Vendido em contrato, Fixado, Entregue, and A entregar show "0 sc"; A vender equals Produzido.
- **No colheita yet:** Produzido shows "0 sc". The page still shows the contracts, and the excess alert follows the rule above.

## The table

"Contratos de venda desta safra": one row per contract, most recent first (the API's order). Columns: "Comprador" (`partner_name`, link to `/comercial/contratos/{id}` with `contract:read`; "Parceiro removido" when `null`), "Contrato" (`number`; "sem número" in `text-muted-foreground` when `null`; the badge "Encerrado" beside it when `status` is `closed`, none when open), "Quantidade" (`quantity`), "Entregue" (`delivered`), "A entregar" (`quantity` − `delivered`, never below 0; "—" on a closed contract, with the hidden text "contrato encerrado"), "Fixado" (`Quantity`, plus the badge "Fixo" when `pricing` is `fixed` and "A fixar" otherwise). The button "Ver contratos" goes to `/comercial/contratos?safra={id}`. The table has no totals row: the cards are the totals.

## Fields

| Field | Control | Default | Maps to |
|---|---|---|---|
| Safra | `HarvestSelect`, no "Todas" | `?safra`, else the latest safra | `harvest_id` in both calls |

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open; change the safra; "Atualizar" | changes the URL, then both queries in parallel | `GET /farming/reports/harvest?harvest_id=` (only with `field_cost:read` or owner) and `GET /contracts?kind=sale&harvest_id=` (only with `contract:read` or owner); the contracts are read page by page until none is left |
| Link on the buyer or "Ver contratos" | navigation | none |

The two blocks load, fail, and are unavailable **on their own** (below). The page has no write action and no "Fechar safra".

## States

| State | When | Behavior |
|---|---|---|
| Loading | first load | six `Skeleton` cards and a `Skeleton` table; the filter bar is already usable |
| Produced unavailable | the member lacks `field_cost:read` and is not owner | the card Produzido shows "—" and "Você não tem permissão para ver a produção.", A vender and the excess alert are not drawn (they depend on it); the contracts still show (AC-11) |
| Contracts unavailable | the member lacks `contract:read` and is not owner | the cards Vendido em contrato, Fixado, Entregue, and A entregar show "—" with "Você não tem permissão para ver os contratos."; A vender is not drawn (it depends on the contracts), nor the excess alert, the closed rest, and the note on "Entregue"; the table is not drawn; Produzido shows (AC-11) |
| Safras unavailable | the member lacks `harvest:read` and the URL has no `?safra=` | no safra can be picked or defaulted: instead of the cards and the table (no endless `Skeleton`), the page shows `Alert` `info` "Você não tem permissão para ver as safras."; the picker is not drawn. With `?safra=` in the URL the page works normally (the picker still needs `harvest:read`) |
| Entry hidden | the member has neither permission | the sidebar entry is not drawn; by address, `ForbiddenState` (6.7) |
| Empty (no safra) | the farm has no safra | `Empty`: "Nenhuma safra cadastrada." with the button "Cadastrar safra" (needs `harvest:create`) |
| Empty (no contract) | the safra has no sale contract | below the cards: "Nenhum contrato de venda nesta safra." and the button "Novo contrato" (needs `contract:create`, goes to `/comercial/contratos/novo`) |
| Error (one block) | a call failed | that block shows `Alert` `destructive`: "Não foi possível carregar a produção." or "Não foi possível carregar os contratos." with "Tentar de novo"; the other block stays |
| Success | both loaded | the cards, the alert when it applies, and the table; "Atualizado às {hh:mm}" is the time of the last load |
| Not available | a grain merchant opens the farm version | not applicable: the route renders by `kind` |

## Responsive and accessibility

- The cards, in the same order at every width:

| Width | Cards | Contracts |
|---|---|---|
| 1440 px and 1024 px (from `lg`) | three per row: the harvest, then the contracts | the table, six columns; the badges wrap under the number when the column is narrow |
| 768 px (from `sm`) | two per row: Produzido and Vendido em contrato; A vender and Fixado; Entregue and A entregar | the list below: six columns don't fit beside the icon rail |
| 360 px | one column, full width | a list of stacked rows: "Empresa C · 005/2026 [Encerrado]", then "Quantidade", "Entregue", "A entregar", and "Fixado" as labeled lines |

- The six cards are a `dl`-like group with an `aria-label` "Resumo da safra"; each figure's full reading is "Produzido: 12.000 sacas". After a refresh or a change of safra, a visually hidden `role="status"` says "Posição da safra atualizada."
- The excess alert is plain text with an icon, reachable in reading order right before the table; it is not announced on load except by `role="status"`.
- Contrast and focus follow `system/accessibility.md`; the badges "Fixo", "A fixar", and "Encerrado" carry an icon and text. The closed rest and the note are plain text, in reading order right after the cards, not live regions.

## Acceptance criteria covered

| Criterion | Where |
|---|---|
| AC-9 (12.000 produced; 5.000 fixed + 3.000 with 1.000 fixed → Vendido 8.000, Fixado 6.000, A vender 4.000; no purchases, prices, balances, sobra, or "Fechar safra") | "The figures", "Purpose" |
| AC-10 (contracts above the production show "Vendido acima do produzido: {n} sacas") | "The figures", Excess |
| AC-11 (without `field_cost:read` the produced is unavailable and contracts show; the opposite without `contract:read`; neither hides the entry) | "States" |
| #114 AC-1, AC-2, AC-3, AC-6, AC-7 (Entregue and A entregar) | "The figures" |
| #114 AC-4 (columns, badge, "—", labeled lines on the phone) | "The table", "Responsive and accessibility" |
| #114 AC-5 (without `contract:read`) | "States" |
| #114 AC-8 (the note), AC-9 (the closed rest) | "The figures" |

## Questions for the product owner

1. `GET /contracts` is paged: the frontend reads all pages of the safra to sum them. If the maximum `per_page` and the number of sale contracts per safra make this heavy, the sum should come from a backend field; today the rule says no backend change.
2. ~~Does "Vendido em contrato" count closed contracts?~~ Yes, with their whole quantity; the undelivered part is shown apart as "Encerrado sem entregar" and never returns to "A vender" (user, 2026-12-27, #114).
