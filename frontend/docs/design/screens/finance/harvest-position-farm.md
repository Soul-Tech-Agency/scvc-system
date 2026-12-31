# Posição da safra (fazenda)

**Route:** `/comercial/posicao-da-safra` (the safra in `?safra={id}`) · **Layout:** App · **Users:** the farm's owner or manager (how much of the safra is produced, how much is already sold, what is left to sell, and how much of the farm's grain is at each linked cerealista) · **Permission to open:** owner, or any of `field_cost:read` (produced) and `contract:read` (sold); the safra picker needs `harvest:read`; the block "Saldo na cerealista" needs `stock_balance:read` and never decides who opens the page · **Company kinds:** `farm` only; a grain merchant's page is `harvest-position.md` (same route, chosen by the company's kind)
Rules: `backend/crates/finance/docs/harvest-position.md` ("The farm's harvest position"), `backend/crates/finance/docs/company-kinds.md`, `backend/crates/farming/docs/costs-and-yield.md` (harvest comparison), `backend/crates/finance/docs/contracts.md`, `backend/crates/party/docs/company-links.md`, `docs/adr/0002-company-links.md` (Decision 3, API slice 2). Feature specs: `docs/product/features/farm-vs-grain-merchant.md` (slice 2, AC-9 to AC-11), `docs/product/features/harvest-position-delivered.md` (#114), and `docs/product/features/farm-balance-at-grain-merchant.md` (slice 2, AC-9 to AC-15). Patterns: `design-system.md` 3.5, 6.2, 6.6, 6.7, 6.9, 7.1, 7.2.

## Purpose

The farm sells its harvest by contract. This page answers, for one safra: how much did I produce, how much did I already sell, how much is fixed, how much did I already deliver, how much is still to deliver and to sell, and how much of my grain is stored at the cerealista. It is read-only and has no backend of its own: the frontend composes three reads with the farm as the active company.

It is **not** the grain merchant's position: no purchases, average prices, margin, balances per owner, sobra técnica, or "Fechar safra". The only balance shown is the farm's own at a linked cerealista; nothing else of the cerealista appears.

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
| Saldo na cerealista                                                          |
| Grão desta fazenda que está guardado na cerealista, pelo saldo de hoje no    |
| estoque dela. Não muda o "A vender".                                         |
| +--------------------------------------------------------------------------+ |
| | Cerealista Central                                          50.000,00 sc | |
| | Safra na cerealista: Soja 25/26 (01/09/2025 a 31/08/2026)                | |
| |--------------------------------------------------------------------------| |
| | Armazém Dois                                                10.000,00 sc | |
| | Safras na cerealista:                                                    | |
| |   Soja 25/26 (01/09/2025 a 31/03/2026)                       7.000,00 sc | |
| |   Soja 25/26 tardia (01/01/2026 a 31/08/2026)                3.000,00 sc | |
| |--------------------------------------------------------------------------| |
| | Total                                                       60.000,00 sc | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Contratos de venda desta safra                            [ Ver contratos ]  |
| Comprador  Contrato              Quantidade    Entregue  A entregar  Fixado  |
| Empresa B  004/2026                5.000 sc    2.000 sc    3.000 sc  5.000 sc [Fixo]   |
| Empresa C  005/2026 [Encerrado]    3.000 sc    2.500 sc           —  1.000 sc [A fixar]|
+------------------------------------------------------------------------------+
```

Region order: `PageHeader`; filter bar (safra, refresh time, "Atualizar"); six figure cards; (when there is any) the line of the closed rest; the note on what "Entregue" counts; the block "Saldo na cerealista"; (when there is any) the `Alert` of excess; the table of the safra's sale contracts. `max-w-5xl`.

Components: `PageHeader`, `HarvestSelect` (any crop, no "Todas": a safra is required), six figure cards (the `surface` groups already on the page), `Quantity`, `Alert`, `Table` (no paging inside the page; the list is the safra's contracts), `StatusBadge`, `ContractStatusBadge`, `Badge`, `Button` (outline, link), `Skeleton`, `Empty`, `RequirePermission`. The balance block is a `section` with an `h2` and one bordered `ul` (`divide-y`): the same markup from 360 px to desktop, no card inside a card.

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

## Saldo na cerealista (#61 slice 2)

`GET /stock-balances/at-grain-merchants?harvest_id={safra}` (ADR 0002). Quantities arrive in grams; shown with `Quantity unit="sc"` (sacas of 60 kg, two decimals, rounded on screen only, AC-15). No link, button, filter, or action in this block: links are created and removed in "Dados da companhia".

- Heading: "Saldo na cerealista".
- Text under it: "Grão desta fazenda que está guardado na cerealista, pelo saldo de hoje no estoque dela. Não muda o \"A vender\"."
- The six cards, the closed rest, and the excess alert never include this balance.

### One line per link

The cerealista's name (`grain_merchant.name`) in `font-medium`, the line's `quantity` on the right; under them, in `text-sm text-muted-foreground`, the detail. On a narrow screen the number wraps below the name.

| `status` | Number | Detail text |
|---|---|---|
| `ok`, one harvest | the line's `quantity` | "Safra na cerealista: {safra} ({início} a {fim})" |
| `ok`, two or more | the line's `quantity` | "Safras na cerealista:" then one row per harvest: "{safra} ({início} a {fim})" with its `quantity` |
| `no_matching_harvest` | "0,00 sc" | "Sem safra correspondente em {cerealista}." (AC-13) |
| `forbidden` | none (no "—", no zero) | "Para ver o saldo em {cerealista}, peça acesso ao dono." (AC-10) |
| `partner_removed` | none | "O cadastro da fazenda na cerealista foi removido." (AC-7) |
| `document_mismatch` (P-3) | none | "O cadastro da fazenda nesta cerealista está com outro documento." |

A linked cerealista whose balance is zero in a matching harvest is an `ok` line: "0,00 sc".

### Total

Drawn only when there are two or more lines and at least one has a number (`ok` or `no_matching_harvest`). Value: the response's top `quantity` (AC-12).

- All lines have a number: "Total".
- Some line has none (`forbidden`, `partner_removed`, `document_mismatch`): "Total parcial", with the note "Não inclui as cerealistas sem saldo à mostra."

### Proposals awaiting the user

These are the safe default the screen is designed with. None is a decided rule, and the backend task must not treat them as one until the user answers.

| # | Proposal | What the screen does | What it asks of the API |
|---|---|---|---|
| P-1 | A balance below zero is shown as negative and summed as negative | The number with the minus sign (U+2212), `text-destructive`, the hidden word "negativo:" before it (as `inventory/negative-balance.md`); on the line also `Badge` `warning` with `TriangleAlert` "Saldo abaixo de zero" and the sentence "A cerealista registra mais saída do que entrada de grão desta fazenda. Confira com ela." The total keeps its own sign. A balance that reads 0,00 (less than 300 g below zero) isn't marked | nothing |
| P-2 | A cerealista harvest that overlaps two safras of the farm counts whole in both | Every cerealista harvest is named with its own dates, always (the screen does not detect the overlap), so the member sees that the same grain belongs to a period that goes beyond one safra | `starts_on` and `ends_on` on each item of `harvests` (each has `name`, `starts_on`, `ends_on`, and `quantity`, with no harvest id) |
| P-3 | When the partner's document no longer matches the farm's, the line says so, with no number (default, told to the user on 2026-12-31) | The cerealista's name and "O cadastro da fazenda nesta cerealista está com outro documento.", the same sentence of "Saídas na cerealista" and of the choice of a ticket | a line status `document_mismatch` with `quantity: null` and empty `harvests`, checked before any balance is read. The line must not just be left out: an empty `lines` would tell the owner to link a farm that is already linked |

## The table

"Contratos de venda desta safra": one row per contract, most recent first (the API's order). Columns: "Comprador" (`partner_name`, link to `/comercial/contratos/{id}` with `contract:read`; "Parceiro removido" when `null`), "Contrato" (`number`; "sem número" in `text-muted-foreground` when `null`; the badge "Encerrado" beside it when `status` is `closed`, none when open), "Quantidade" (`quantity`), "Entregue" (`delivered`), "A entregar" (`quantity` − `delivered`, never below 0; "—" on a closed contract, with the hidden text "contrato encerrado"), "Fixado" (`Quantity`, plus the badge "Fixo" when `pricing` is `fixed` and "A fixar" otherwise). The button "Ver contratos" goes to `/comercial/contratos?safra={id}`. The table has no totals row: the cards are the totals.

## Fields

| Field | Control | Default | Maps to |
|---|---|---|---|
| Safra | `HarvestSelect`, no "Todas" | `?safra`, else the latest safra | `harvest_id` in the three calls |

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open; change the safra; "Atualizar" | changes the URL, then the queries in parallel | `GET /farming/reports/harvest?harvest_id=` (only with `field_cost:read` or owner), `GET /contracts?kind=sale&harvest_id=` (only with `contract:read` or owner; read page by page until none is left), and `GET /stock-balances/at-grain-merchants?harvest_id=` (only with `stock_balance:read` or owner) |
| Link on the buyer or "Ver contratos" | navigation | none |

The three blocks load, fail, and are unavailable **on their own** (below). The page has no write action and no "Fechar safra". The balance's query key holds the active company and the safra, as every key of the page.

## States

| State | When | Behavior |
|---|---|---|
| Loading | first load | six `Skeleton` cards and a `Skeleton` table; the filter bar is already usable |
| Produced unavailable | the member lacks `field_cost:read` and is not owner | the card Produzido shows "—" and "Você não tem permissão para ver a produção.", A vender and the excess alert are not drawn (they depend on it); the contracts still show (AC-11) |
| Contracts unavailable | the member lacks `contract:read` and is not owner | the cards Vendido em contrato, Fixado, Entregue, and A entregar show "—" with "Você não tem permissão para ver os contratos."; A vender is not drawn (it depends on the contracts), nor the excess alert, the closed rest, and the note on "Entregue"; the table is not drawn; Produzido shows (AC-11) |
| Safras unavailable | the member lacks `harvest:read` and the URL has no `?safra=` | no safra can be picked or defaulted: instead of the cards, the balance, and the table (no endless `Skeleton`), the page shows `Alert` `info` "Você não tem permissão para ver as safras."; the picker is not drawn. With `?safra=` in the URL the page works normally (the picker still needs `harvest:read`) |
| Entry hidden | the member has neither `field_cost:read` nor `contract:read` | the sidebar entry is not drawn; by address, `ForbiddenState` (6.7) |
| Empty (no safra) | the farm has no safra | `Empty`: "Nenhuma safra cadastrada." with the button "Cadastrar safra" (needs `harvest:create`) |
| Empty (no contract) | the safra has no sale contract | below the balance block: "Nenhum contrato de venda nesta safra." and the button "Novo contrato" (needs `contract:create`, goes to `/comercial/contratos/novo`) |
| Error (one block) | a call failed | that block shows `Alert` `destructive`: "Não foi possível carregar a produção." or "Não foi possível carregar os contratos." with "Tentar de novo"; the other blocks stay |
| Success | loaded | the cards, the balance block, the alert when it applies, and the table; "Atualizado às {hh:mm}" is the time of the oldest read whose numbers are on screen, so it never moves forward while a card still shows old ones; a balance block in error has no numbers and doesn't count, and no time shows while the numbers are still the previous safra's |
| Not available | a grain merchant opens the farm version | not applicable: the route renders by `kind` |

### States of the balance block

| State | When | Behavior |
|---|---|---|
| Loading | owner, first load or new safra | heading, text, and one `Skeleton` row (`aria-hidden`). For a member who is not owner the block appears only with the answer, so it never flashes and vanishes |
| No link (also: the link was removed, AC-6) | `lines` is empty | owner: heading and "Vincule a fazenda ao cadastro dela na cerealista para ver o saldo." with a second line "Quem cria o vínculo é o dono da cerealista, em \"Dados da companhia\"." No button, no link. Other members: the block is not drawn (AC-11) |
| Farm's record removed in the cerealista | `partner_removed` | the line's text (above) |
| No balance | `ok` with zero, or `no_matching_harvest` | "0,00 sc" with the line's detail |
| No access to the cerealista | `forbidden` | the line's text; the other lines and blocks show |
| No permission in the farm | no `stock_balance:read` and not owner; or the call answers 403 | heading and "Você não tem permissão para ver o saldo na cerealista." Without the permission the call is not made; on a 403 any number already on screen is removed |
| Error | the call failed | heading and `Alert` `destructive` "Não foi possível carregar o saldo na cerealista." with "Tentar de novo"; the cards and the contracts stay |
| Farm's record with another document in the cerealista | `document_mismatch` (P-3) | the line's text (above) |

## Responsive and accessibility

- The cards, in the same order at every width:

| Width | Cards | Contracts |
|---|---|---|
| 1440 px and 1024 px (from `lg`) | three per row: the harvest, then the contracts | the table, six columns; the badges wrap under the number when the column is narrow |
| 768 px (from `sm`) | two per row: Produzido and Vendido em contrato; A vender and Fixado; Entregue and A entregar | the list below: six columns don't fit beside the icon rail |
| 360 px | one column, full width | a list of stacked rows: "Empresa C · 005/2026 [Encerrado]", then "Quantidade", "Entregue", "A entregar", and "Fixado" as labeled lines |

- Balance block at 360 px: full width; names and safra texts wrap and are never truncated; a number never breaks from its "sc"; no horizontal scroll. "Tentar de novo" is 44 px high.
- The six cards are a `dl`-like group with an `aria-label` "Resumo da safra"; each figure's full reading is "Produzido: 12.000 sacas". After a refresh or a change of safra, a visually hidden `role="status"` says "Posição da safra atualizada.", once, after the three reads end.
- Balance block: `section aria-labelledby` its `h2`, after the cards, the closed rest, and the note in reading order. The lines are a `ul`; each `li` reads the cerealista, then the quantity (with a hidden " sacas" after "sc"), then the detail. The safras of a line are a nested `ul`. The total is a paragraph after the list, label and value together.
- Keyboard: the block adds no focusable element except "Tentar de novo" in the error state.
- Dark theme: theme tokens only (`border`, `text-muted-foreground`, `text-destructive`, the `warning` badge); nothing new.
- Negative values and the badge "Saldo abaixo de zero" never depend on color (P-1).
- The excess alert is plain text with an icon, reachable in reading order right before the table; it is not announced on load except by `role="status"`.
- Contrast and focus follow `system/accessibility.md`; the badges "Fixo", "A fixar", and "Encerrado" carry an icon and text. The closed rest and the note are plain text, in reading order right after the cards, not live regions.

## Acceptance criteria covered

`farm-vs-grain-merchant.md`:

| Criterion | Where |
|---|---|
| AC-9 (12.000 produced; 5.000 fixed + 3.000 with 1.000 fixed → Vendido 8.000, Fixado 6.000, A vender 4.000; no purchases, prices, sobra, or "Fechar safra") | "The figures", "Purpose" |
| AC-10 (contracts above the production show "Vendido acima do produzido: {n} sacas") | "The figures", Excess |
| AC-11 (without `field_cost:read` the produced is unavailable and contracts show; the opposite without `contract:read`; neither hides the entry) | "States" |

`harvest-position-delivered.md`:

| Criterion | Where |
|---|---|
| #114 AC-1, AC-2, AC-3, AC-6, AC-7 (Entregue and A entregar) | "The figures" |
| #114 AC-4 (columns, badge, "—", labeled lines on the phone) | "The table", "Responsive and accessibility" |
| #114 AC-5 (without `contract:read`) | "States" |
| #114 AC-8 (the note), AC-9 (the closed rest) | "The figures" |

`farm-balance-at-grain-merchant.md`:

| Criterion | Where |
|---|---|
| AC-6, AC-7 (removed link; removed record) | "States of the balance block" |
| AC-9 (sacas, cerealista name, harvest name) | "One line per link" |
| AC-10 (no access to the cerealista; the rest shows) | `forbidden` |
| AC-11 (no link: owner only) | "No link" |
| AC-12 (one line each and the total) | "Total" |
| AC-13 (no matching safra, 0) | `no_matching_harvest` |
| AC-14 (only the linked partner's quantity) | "Purpose": names, safras, and quantities only |
| AC-15 (sacas of 60 kg, rounded on screen) | "Saldo na cerealista" |

## Questions for the product owner

1. `GET /contracts` is paged: the frontend reads all pages of the safra to sum them. If the maximum `per_page` and the number of sale contracts per safra make this heavy, the sum should come from a backend field; today the rule says no backend change.
2. ~~Does "Vendido em contrato" count closed contracts?~~ Yes, with their whole quantity; the undelivered part is shown apart as "Encerrado sem entregar" and never returns to "A vender" (user, 2026-12-27, #114).
3. P-1, P-2, and P-3 above.
