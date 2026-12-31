# Movimentos

**Route:** `/estoque/movimentos` · **Layout:** App · **Users:** the office clerk (registers and checks), the owner or manager (follows what moved), the farm manager (confirms what was registered); read-only for anyone with only `movement:read` · **Permission to open:** owner or `movement:read`

Rules: `backend/crates/inventory/docs/movements.md` (Movement, MovementLine, Value objects: MovementKind, MovementOrigin, TransferPurpose; Movement usecases), `backend/crates/inventory/docs/products-and-harvests.md` (Harvests), `backend/crates/inventory/docs/transfers-and-reversals.md` (Reversing a movement; Transfer between companies). Patterns: `design-system.md` 6.1, 6.2 (period), 6.9 (movement kinds), 6.12, 7.2, 8.

## Purpose

The stock's ledger: every entry, exit, transfer, adjustment, loss, and reversal, with the product, whose stock it was, the harvest, the quantity, where it came from (typed by hand, a scale ticket, a purchase, a purchase of supplies, an application on a talhão, a harvest closing, a reversal), and when. A movement is never edited or deleted: a mistake is fixed with a new movement or a reversal, so this list is also the trail of how a balance got to be what it is.

It answers "what happened to the stock of this product?" and is the target of the links in the balances, products, harvests, and costs pages.

## Layout

```
+------------------------------------------------------------------------------+
| Movimentos                                         [ + Registrar movimento ] |
| 87 movimentos                                                                |
| Tudo o que entrou, saiu ou mudou de dono no estoque. Um movimento não é      |
| editado nem apagado: um erro se corrige com um novo movimento ou um estorno. |
|                                                                              |
| [ Período: Últimos 30 dias v ] [ Tipo: Todos v ] [ Produto: Todos v ]        |
| [ Dono: Todos v ] [ Safra: Todas v ] [ Usado na safra: Todas v ]  Limpar filtros |
| +--------------------------------------------------------------------------+ |
| | Produto     Tipo           Dono                  Safra       Origem   Quantidade   Quando | |
| |--------------------------------------------------------------------------| |
| | Diesel S10  [Saída]        Estoque da companhia  Usado em Soja 2025/26  Manual   −1.200 L  14/10/2026 14:30 | |
| | Soja        [Entrada]      João da Silva         Soja 2025/26  Ticket   +12.500 kg  14/10/2026 09:12 | |
| | Soja        [Transferência] João da Silva → Estoque da companhia  Soja 2025/26  Compra  8.000 kg  13/10/2026 16:40 | |
| | Ureia 46%   [Entrada]      Estoque da companhia  —             Compra de insumo  +5.000 kg  12/10/2026 11:05 | |
| +--------------------------------------------------------------------------+ |
| 1–20 de 87       Linhas por página [20 v]         < Anterior 1 2 3 4 Próxima > |
+------------------------------------------------------------------------------+
```

Phone (360 px): the period, "Tipo", and "Produto" are inside a "Filtros" sheet along with the others (six filters); each row is a list item: the product as a link and the kind badge on the first line, the quantity (signed) at the right, "Dono · Safra" and the date below in `text-muted-foreground`, then the origin, and "Motivo: …" on the last line when there is a reason (cut at two lines; the product's link opens the movement, with the whole text).

## Components

`PageHeader`, `FilterBar` (`PeriodFilter`, `Select`, `ProductCombobox`, `PartnerCombobox`, `HarvestSelect`, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `Badge` (movement kinds, 6.9; "Estornado"), `Quantity`, `DateTime`, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the last 30 days, newest registered first (the API's order), 20 per page.

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Últimos 30 dias" | the presets of 6.2; default Últimos 30 dias | `periodo`, `de`, `ate` | `from`, `to` on `occurred_at` (ISO 8601 with offset, both optional, both included; 6.2) |
| Tipo | "Tipo: Todos" | Todos; Entrada (`entry`), Saída (`exit`), Transferência (`transfer`), Ajuste (`adjustment`), Perda (`loss`), Estorno (`reversal`) | `tipo` (the API's value) | `kind` |
| Produto | "Produto: Todos" | `ProductCombobox` with the first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Dono | "Dono: Todos" | `PartnerCombobox` with "Todos os donos" and "Estoque da companhia" first; matches a movement with a line of that owner | `dono` (an id, or `companhia`) | `owner_id`, or `company_stock=true` for "Estoque da companhia" (never both; Q17) |
| Safra | "Safra: Todas" | `HarvestSelect` with "Todas as safras" and "Sem safra"; matches a movement with a line in that harvest | `safra` (an id, or `sem-safra`) | `harvest_id`, or `without_harvest=true` for "Sem safra" (never both; Q17) |
| Usado na safra | "Usado na safra: Todas" | `HarvestSelect`; the harvest an exit or loss of a supply was used in | `usada_na_safra` (an id) | `used_in_harvest_id` |
| (chip) Origem | "Origem: Ticket" (or "Compra", "Compra de insumo", "Aplicação no talhão", "Fechamento de safra", "Estorno", "Manual") with an `X` | none; it appears only when the page is opened from a record that has movements (a ticket, a purchase) | `origem`, `origem_id` | `origin`, `origin_id` |

A change in a filter goes back to page 1. "Limpar filtros" clears every filter and the chip, and puts the period back to Últimos 30 dias. A page opened with `origem_id` has no period (the whole history of that record), as in 6.2.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | `product_name` as a link to `/estoque/movimentos/{id}`. The row reads **the first line that belongs to the active company** (its `company_id` is the active one): in a transfer between companies the origin line comes first, and for the destination company it is the other company's line, which has no product, owner, or harvest (ids and names `null`) and no unit | left | the line's `product_id`, `product_name` |
| Tipo | the kind `Badge` (6.9); for a movement already reversed (`reversed_by_id` is not `null`), the extra badge "Estornado"; under them, when the movement has a reason, "Motivo: {motivo}" in `text-sm text-muted-foreground`, cut at two lines (`line-clamp-2`), with the whole text in its `title`, read whole by a screen reader and shown whole on the movement's page; nothing when there is none | left | `kind`, `reversed_by_id` (Q21, decided), `reason` |
| Dono | see below | left | the lines' `owner_id`, `owner_name`, `counterparty_name` |
| Safra | see below | left | the lines' `harvest_id`, `harvest_name`, `used_in_harvest_name` |
| Origem | plain text: "Manual", "Ticket", "Compra", "Compra de insumo", "Aplicação no talhão", "Fechamento de safra", "Estorno"; "Ticket" is a link to `/balanca/tickets/{origin_id}` for a member with `ticket:read`; "Compra" is a link to `/comercial/compras/{origin_id}` for a member with `purchase:read`; "Compra de insumo" is a link to `/financeiro/compras-de-insumos/{origin_id}` for a member with `input_purchase:read`; "Aplicação no talhão" is a link to `/lavoura/aplicacoes/{origin_id}` for a member with `field_application:read`; "Fechamento de safra" is a link to `/comercial/fechamentos-de-safra/{origin_id}` for a member with `finance_report:read` | left | `origin`, `origin_id` |
| Quantidade | `Quantity` in the product's unit, signed by the first line: "+12.500 kg" for what enters, "−1.200 L" for what leaves; a transfer shows the quantity moved with no sign. A grain quantity is only in kg here; the saca view is in the detail. The unit is the line's `unit` | right, `tabular-nums` | the line's `quantity` (an integer in the smallest unit, signed by the API: positive adds, negative takes out) and `unit` |
| Quando | `DateTime` (`occurred_at`) | right, `tabular-nums` | `occurred_at` |

**Dono and Safra by kind of movement:**

| Movement | Dono | Safra |
|---|---|---|
| Entrada, saída, ajuste, perda | `owner_name`; "Estoque da companhia" when `owner_id` is `null`; "Parceiro removido" when `owner_id` is set and `owner_name` is `null` | grain: `harvest_name` or "Sem safra" (`harvest_id` `null`); another product: "Usado em {used_in_harvest_name}" for an exit or loss that says it, otherwise "—" |
| Transferência in the company | "{de} → {para}" (the names as above) | the name when both lines share a harvest, "{a} → {b}" when they differ, "—" for a product that is not grain |
| Transferência to another company | the active company's side by its names, the other side by its company's name (`company_name`), or "Outra companhia" when it is `null` (that company was removed): "{dono} → {companhia}" from the origin company, "{companhia} → {dono}" from the destination | the active company's side as above, the other side "—" (hidden text "não informado"), since "Dono" already names the company: "{safra} → —" or "— → {safra}"; "—" alone for a product that is not grain |
| Estorno | the owners of its lines, like the movement it reverses | as above |

The list has no actions column: the first column is the link, and the detail has the actions (`movement.md`). The order is the API's.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar movimento (`stock_entry_exit:create`) | goes to `/estoque/movimentos/novo` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /movements?page=&per_page=&kind=&product_id=&owner_id=&company_stock=&harvest_id=&without_harvest=&used_in_harvest_id=&origin=&origin_id=&from=&to=` (`inventory_movement_list`) → `{ data, meta }`, each movement with its `lines`, newest registered first (`created_at`, then `id`). `product_id`, the owner, and the harvest match one same line of the active company; `origin_id` needs `origin` (`manual`, `ticket`, `purchase`, `input_purchase`, `field_application`, `harvest_closing`, `reversal`; the filter `origem` takes the same values); a 400 `bad_request` for an unknown kind or a time without its offset, a 422 `invalid` for filters that exclude each other |
| Limpar filtros | as above | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty (default filters) | `Empty` with icon `ArrowLeftRight`, title "Nenhum movimento neste período", text "Cada entrada, saída, transferência, ajuste ou perda do estoque aparece aqui. Escolha um período maior para ver mais.", buttons "Mudar o período" and (only with `stock_entry_exit:create`) "Registrar movimento" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum movimento corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os produtos." (and the same for partners and harvests) |

## Responsive

360 px as above; the primary button "Registrar movimento" goes under the title, full width. From 768 px the table shows all columns; between 768 and 1023 px "Origem" goes under "Tipo" in the same cell.

## Accessibility

- Table `caption` "Movimentos de estoque"; the first column is the link; the sign of a quantity is written ("+" and "−", U+2212), and the kind is a word in a badge with an icon, never color alone.
- The result count is announced politely after a filter changes; the filter controls are labelled by their visible names.
- "Estornado" is a word in a badge, also read in the row.
- The chip "Origem: …" has a button named "Remover o filtro: origem"; after it is removed, focus goes to the page heading.

## Acceptance criteria covered

EST E14 (the reason shows in the list, for whoever has `movement:read`, as on the movement's page). Derived: `list` returns the movements with a line in the active company (so a transfer between companies shows in both) with its lines; filters `product_id`, `owner_id`, `harvest_id`, `kind`, `used_in_harvest_id`, `origin` with `origin_id`, and a period by `occurred_at`; movements are never edited or deleted.

## Open points

- Names and units with each line (Q15), the filters for the company's own stock and "sem safra" (Q17), the optional period (Q22), and the reversed mark (`reversed_by_id`, Q21) were answered by the API (`design-system.md`, 14.1). The period parameters are `from` and `to`, confirmed.
- A line of another company (a transfer between companies) has `null` product, owner, and harvest (ids and names) and unit, and its company's name in `company_name`; the list reads the line of the active company and shows that name for the other side in "Dono" ("Outra companhia" when it is `null`) and "—" in "Safra".
- The ticket in "Origem: Ticket" links to the ticket page (`screens/weighing/ticket.md`); without `ticket:read`, or for a company that is not a grain merchant, it stays plain text. "Compra" and "Compra de insumo" link to the finance pages (`screens/finance/purchase.md`, `input-purchase.md`) in the same way, and the page of a purchase of supplies links back to this list with the chip "Origem" (`origem=input_purchase&origem_id={id}`).
- An application's exits (origin "Aplicação no talhão", one Saída per item) and a harvest closing's sobra (origin "Fechamento de safra", an Ajuste that increases the company's own stock) are written by the system and cannot be reversed; `movement.md` says how each is undone. Their links go to `screens/farming/application.md` and `screens/finance/harvest-closing.md`; without the permission to read the target each stays plain text.
