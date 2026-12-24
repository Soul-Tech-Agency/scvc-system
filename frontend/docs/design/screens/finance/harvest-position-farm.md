# Posição da safra (fazenda)

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/estoque/safras`. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/comercial/posicao-da-safra` (the safra in `?safra={id}`) · **Layout:** App · **Users:** the farm's owner or manager (how much of the safra is produced, how much is already sold, what is left to sell) · **Permission to open:** owner, or any of `field_cost:read` (produced) and `contract:read` (sold); the safra picker needs `harvest:read` · **Company kinds:** `farm` only; a grain merchant's page is `harvest-position.md` (same route, chosen by the company's kind)
Rules: `backend/crates/finance/docs/harvest-position.md` ("The farm's harvest position"), `backend/crates/finance/docs/company-kinds.md`, `backend/crates/farming/docs/costs-and-yield.md` (harvest comparison), `backend/crates/finance/docs/contracts.md`. Feature spec: `docs/product/features/farm-vs-grain-merchant.md` (slice 2, AC-9 to AC-11). Patterns: `design-system.md` 3.5, 6.2, 6.6, 6.7, 7.1.

## Purpose

The farm sells its harvest by contract. This page answers one question for one safra: how much did I produce, how much did I already sell, how much is fixed, and how much is still to sell. It is read-only and has no backend of its own: the frontend composes two reads of the farm's company.

It is **not** the grain merchant's position: no purchases, average prices, margin, balances per owner, sobra técnica, or "Fechar safra". The farm's balance at the cerealista is not shown (Pending in `finance`, backlog #61).

## Layout

```
+------------------------------------------------------------------------------+
| Posição da safra                                                             |
| Quanto você colheu, quanto já vendeu em contrato e quanto falta vender.      |
|                                                                              |
| [ Safra: Soja 2025/26 v ]                       Atualizado às 14:32 [Atualizar]|
|                                                                              |
| +--------------+ +-------------------+ +--------------+ +------------------+ |
| | Produzido    | | Vendido em contrato| | Fixado       | | A vender         | |
| | 12.000 sc    | | 8.000 sc           | | 6.000 sc     | | 4.000 sc         | |
| | das colheitas| | 2 contratos        | | preço fechado| | produzido - vendido|
| +--------------+ +-------------------+ +--------------+ +------------------+ |
|                                                                              |
| Contratos de venda desta safra                      [ Ver contratos ]        |
| Comprador        Contrato   Quantidade   Fixado                              |
| Empresa B        004/2026   5.000 sc     5.000 sc  [Fixo]                    |
| Empresa C        005/2026   3.000 sc     1.000 sc  [A fixar]                 |
+------------------------------------------------------------------------------+
```

Region order: `PageHeader`; filter bar (safra, refresh time, "Atualizar"); four figure cards; (when there is any) the `Alert` of excess; the table of the safra's sale contracts. `max-w-5xl`.

Components: `PageHeader`, `HarvestSelect` (any crop, no "Todas": a safra is required), `Card` ×4, `Quantity`, `Alert`, `Table` (no paging inside the page; the list is the safra's contracts), `Badge`, `Button` (outline, link), `Skeleton`, `Empty`, `RequirePermission`.

## The figures

All in sacas, `Quantity` with `tabular-nums`, right-aligned in the table.

| Card | Text | How it is built in the frontend | From |
|---|---|---|---|
| Produzido | "Produzido", note "das colheitas" | the sum of `sacks` of the rows of `GET /farming/reports/harvest?harvest_id=`, one row per plantio (hundredths of a saca) | `sacks` |
| Vendido em contrato | "Vendido em contrato", note "{n} contratos" ("1 contrato") | the sum of `quantity` of the contracts of `GET /contracts?kind=sale&harvest_id=` (removed ones are not listed) | `quantity` |
| Fixado | "Fixado", note "preço fechado" | the sum, per contract, of `quantity` when `pricing` is `fixed` and of `fixed` when `to_be_fixed` | `pricing`, `quantity`, `fixed` |
| A vender | "A vender", note "produzido menos vendido" | Produzido − Vendido em contrato; when below 0 the card shows 0 sc and the alert below appears | derived; drawn only with both blocks readable |

- **Excess.** When Vendido em contrato is above Produzido, "A vender" shows "0 sc" and an `Alert` (`warning`, `role="status"`, icon `TriangleAlert`) sits right above the table: "Vendido acima do produzido: {n} sacas" (n = the difference, formatted `1.234,56`). Color is never the only signal: the icon and the words carry it.
- **No contract yet:** Vendido em contrato and Fixado show "0 sc"; A vender equals Produzido.
- **No colheita yet:** Produzido shows "0 sc". The page still shows the contracts, and the excess alert follows the rule above.

## The table

"Contratos de venda desta safra": one row per contract, most recent first (the API's order). Columns: "Comprador" (`partner_name`, link to `/comercial/contratos/{id}` with `contract:read`; "Parceiro removido" when `null`), "Contrato" (`number`; "sem número" in `text-muted-foreground` when `null`), "Quantidade" (`quantity`), "Fixado" (`Quantity`, plus the badge "Fixo" when `pricing` is `fixed` and "A fixar" otherwise). The button "Ver contratos" goes to `/comercial/contratos?safra={id}`. The table has no totals row: the cards are the totals.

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
| Loading | first load | four `Skeleton` cards and a `Skeleton` table; the filter bar is already usable |
| Produced unavailable | the member lacks `field_cost:read` and is not owner | the card Produzido shows "—" and "Você não tem permissão para ver a produção.", A vender and the excess alert are not drawn (they depend on it); the contracts still show (AC-11) |
| Contracts unavailable | the member lacks `contract:read` and is not owner | the cards Vendido em contrato and Fixado show "—" with "Você não tem permissão para ver os contratos."; A vender is not drawn (it depends on the contracts), nor the excess alert; the table is not drawn; Produzido shows (AC-11) |
| Safras unavailable | the member lacks `harvest:read` and the URL has no `?safra=` | no safra can be picked or defaulted: instead of the cards and the table (no endless `Skeleton`), the page shows `Alert` `info` "Você não tem permissão para ver as safras."; the picker is not drawn. With `?safra=` in the URL the page works normally (the picker still needs `harvest:read`) |
| Entry hidden | the member has neither permission | the sidebar entry is not drawn; by address, `ForbiddenState` (6.7) |
| Empty (no safra) | the farm has no safra | `Empty`: "Nenhuma safra cadastrada." with the button "Cadastrar safra" (needs `harvest:create`) |
| Empty (no contract) | the safra has no sale contract | below the cards: "Nenhum contrato de venda nesta safra." and the button "Novo contrato" (needs `contract:create`, goes to `/comercial/contratos/novo`) |
| Error (one block) | a call failed | that block shows `Alert` `destructive`: "Não foi possível carregar a produção." or "Não foi possível carregar os contratos." with "Tentar de novo"; the other block stays |
| Success | both loaded | the cards, the alert when it applies, and the table; "Atualizado às {hh:mm}" is the time of the last load |
| Not available | a grain merchant opens the farm version | not applicable: the route renders by `kind` |

## Responsive and accessibility

- Desktop: the four cards on one row. 768 px: two by two. 360 px: one column, cards full width, and the table becomes a list of stacked rows ("Empresa B · 004/2026", then "Quantidade" and "Fixado" as labeled lines).
- The four cards are a `dl`-like group with an `aria-label` "Resumo da safra"; each figure's full reading is "Produzido: 12.000 sacas". After a refresh or a change of safra, a visually hidden `role="status"` says "Posição da safra atualizada."
- The excess alert is plain text with an icon, reachable in reading order right before the table; it is not announced on load except by `role="status"`.
- Contrast and focus follow `system/accessibility.md`; the badges "Fixo" and "A fixar" carry text.

## Acceptance criteria covered

| Criterion | Where |
|---|---|
| AC-9 (12.000 produced; 5.000 fixed + 3.000 with 1.000 fixed → Vendido 8.000, Fixado 6.000, A vender 4.000; no purchases, prices, balances, sobra, or "Fechar safra") | "The figures", "Purpose" |
| AC-10 (contracts above the production show "Vendido acima do produzido: {n} sacas") | "The figures", Excess |
| AC-11 (without `field_cost:read` the produced is unavailable and contracts show; the opposite without `contract:read`; neither hides the entry) | "States" |

## Questions for the product owner

1. `GET /contracts` is paged: the frontend reads all pages of the safra to sum them. If the maximum `per_page` and the number of sale contracts per safra make this heavy, the sum should come from a backend field; today the rule says no backend change.
2. Does "Vendido em contrato" count closed contracts? The rule says "not removed", so this spec counts every contract listed, closed ones too.
