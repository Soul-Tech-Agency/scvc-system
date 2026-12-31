# Safras

**Route:** `/estoque/safras` · **Layout:** App · **Users:** the owner or manager, the office clerk, the farm manager (to find the harvest and see its costs); read-only for anyone with only `harvest:read` · **Permission to open:** owner or `harvest:read`

Rules: `backend/crates/inventory/docs/products-and-harvests.md` (Harvest entity and invariant, Harvests, Harvest usecases). Feature: `docs/product/features/fields.md` (AC-5, the safra's type). Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 7.4, 8.

## Purpose

See the company's harvests (safras) and open, remove, or register one. A harvest belongs to one crop, may have a type, and has a period (for example, "Soja 2025/26", 01/09/2025 to 30/04/2026). Grain stock is kept per harvest, and the cost of fertilizer, diesel, and other supplies is counted per harvest, so this list is also the way into each harvest's costs.

**The type of the safra** ("Tipo"): a crop can have more than one safra in a year, and corn has several kinds: 1ª safra (verão), 2ª safra (safrinha), and 3ª safra (inverno). The type is optional, is set when the safra is registered or edited (`harvest-form.md`), and lets two safras of the same crop and different types overlap in time ("Milho verão 2025/26" and "Milho safrinha 2026"). A safra registered before the type existed has none and shows "—". On a farm the type also tells apart the plantios of a talhão in two safras of the same crop (`screens/farming/`).

The newest harvest comes first (the API orders by `starts_on`, latest first), so the one the company is working in is on top without any filter.

## Layout

```
+------------------------------------------------------------------------------+
| Safras                                                    [ + Nova safra ]   |
| 6 safras                                                                     |
|                                                                              |
| [ Cultura: Todas v ]  [ Vigente em: __/__/____ [cal] ]   Limpar filtros      |
| +--------------------------------------------------------------------------+ |
| | Nome              Cultura  Tipo                 Situação      Início   Fim  [..] | |
| |--------------------------------------------------------------------------| |
| | Soja 2025/26      Soja     —                    [Em andamento] 01/09/2025 30/04/2026 [..] | |
| | Milho safrinha 2026 Milho  2ª safra (safrinha)  [Em andamento] 01/01/2026 31/08/2026 [..] | |
| | Milho verão 2025/26 Milho  1ª safra (verão)     [Em andamento] 01/09/2025 31/07/2026 [..] | |
| | Soja 2024/25      Soja     —                                   01/09/2024 30/04/2025 [..] | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Phone (360 px): the filters stacked; list rows: the name as a link with the badge "Em andamento", the crop, the type when there is one ("Milho · 2ª safra (safrinha)"), and the period ("01/01/2026 a 31/08/2026") below in `text-muted-foreground`, the actions button at the top right.

## Components

`PageHeader`, `FilterBar` (a combobox, `DateInput`, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `Badge` (`success`), `DateTime` (date only), `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label / placeholder | Options | URL | API parameter |
|---|---|---|---|---|
| Cultura | the trigger shows "Cultura: Todas" | Todas as culturas; the 42 crops of `product-categories.md` (the list in `lib/product-categories.ts`) (a searchable combobox) | `cultura` (the API's value, `soybean`) | `crop` |
| Vigente em | label "Vigente em"; `DateInput` (7.5); hint "dd/mm/aaaa" | a date: lists the harvests whose period contains it; empty means all | `vigente_em` (`yyyy-MM-dd`) | `date` (a date without time, `yyyy-MM-dd`) |

No default filter. A change goes back to page 1.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | a link to `/estoque/safras/{id}` | left | `name` |
| Cultura | the crop in words | left | `crop` |
| Tipo | "1ª safra (verão)", "2ª safra (safrinha)", or "3ª safra (inverno)" as plain text; "—" with the hidden text "não informado" when the safra has none. Hidden below 768 px (it joins the second line of the list item) | left | `season` (`first`, `second`, `third`, or `null`) |
| Situação | the `success` badge "Em andamento" (icon `CircleDot`) when today, in Brasília time, is inside the period; the `warning` badge "Desatualizado" (icon `TriangleAlert`, title "O estoque da safra mudou depois do fechamento.") when its closing in force is `outdated`, for who reads the closings; empty otherwise | left | derived from `starts_on`, `ends_on`; the closings' `outdated` |
| Início | date | right, `tabular-nums` | `starts_on` |
| Fim | date | right, `tabular-nums` | `ends_on` |
| (Ações) | `MoreHorizontal` menu | right | — |

"Em andamento" is only a reading of the dates. A closed harvest shows it in its row actions and on its page.

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Editar (or "Ver" without `harvest:update`) | always | goes to `/estoque/safras/{id}` |
| Ver custos | always (it needs `harvest:read`, which the list already needs) | goes to `/estoque/safras/{id}/custos` |
| Fechar safra | grain merchant, owner or `harvest_closing:create` with `finance_report:read` (the form reads the preview), and the closings were read and none is in force | goes to `/comercial/fechamentos-de-safra/novo?safra={id}` (`screens/finance/harvest-closing-form.md`) |
| Ver o fechamento | grain merchant, owner or `finance_report:read`, and the harvest has a closing in force (`GET /harvest-closings?status=closed`, every page) | goes to `/comercial/fechamentos-de-safra/{closing_id}` (`screens/finance/harvest-closing.md`) |
| Ver talhões da safra | the active company is a farm, and owner or `field_cost:read` | goes to `/lavoura/comparacao?safra={id}` (what each talhão cost and produced in the safra; `screens/farming/harvest-comparison.md`) |
| Ver saldos | owner or `stock_balance:read` | goes to `/estoque/saldos?safra={id}` |
| Ver movimentos | owner or `movement:read` | goes to `/estoque/movimentos?safra={id}` |
| Ver contratos | owner or `contract:read` | goes to `/comercial/contratos?safra={id}&situacao=todos` (the contracts of the harvest, open and closed; `screens/finance/contracts.md`) |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=harvest&registro={id}` |
| Remover | owner or `harvest:delete` | `ConfirmDialog` then `DELETE /harvests/{id}` (`inventory_harvest_remove`) → 200 with the harvest, removed |

**Remover confirmation (`simple`):** title "Remover a safra {nome}?"; text "Ela sai da lista de safras. A safra precisa estar sem estoque. Os movimentos já registrados continuam no histórico. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Safra removida." and the list reloads. If the API refuses with 422 `harvest_has_stock` ("A safra ainda tem estoque. Zere os saldos dela antes de remover."), its message appears in an `Alert` inside the dialog, which stays open, with the line "Zere o estoque desta safra e tente de novo." and the link "Ver saldos da safra" (with `stock_balance:read`). A 404 `not_found` (already removed) closes the dialog and reads the list again; a 409 `conflict` is a toast.

## Actions

| Action | What it does | Call |
|---|---|---|
| Nova safra (`harvest:create`) | goes to `/estoque/safras/nova` | none |
| Saídas antigas e a safra (the owner of a grain merchant; `outline`, before "Nova safra"; in "Mais ações" on a phone) | goes to `/estoque/safras/saidas-antigas` (`old-exits.md`) | none |
| Filter, page | change the URL, then the query | `GET /harvests?page=&per_page=&crop=&date=` (`inventory_harvest_list`) → `{ data: [{ id, name, crop, season, starts_on, ends_on, created_at, deleted_at }], meta }`, latest `starts_on` first. A 422 `invalid` for a crop the API does not know is a toast |
| Limpar filtros | clears `cultura` and `vigente_em`, goes to page 1 | same list call |

Purging a harvest (owner only, only for one no movement ever used) has no screen (Q11).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 6 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no harvest yet | `Empty` with icon `Sprout`, title "Nenhuma safra cadastrada", text "Cadastre cada safra da companhia, com a cultura e o período. O estoque de grãos é guardado por safra, e o custo dos insumos também.", button "Cadastrar safra" (only with `harvest:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma safra corresponde à cultura ou à data escolhida. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Removing | the dialog's confirm button "Removendo…" |
| Success | toast "Safra removida." |

## Responsive

360 px as above; the primary button "Nova safra" goes under the title, full width. The pager is shown only past 20 harvests (6.1).

## Accessibility

- Table `caption` "Lista de safras"; the first column is the link; "Situação" is a word in a badge with an icon; the dates are real text; "Tipo" is a word, never an icon or a color.
- The `DateInput` is labelled "Vigente em" and accepts typing; its error is "Data inválida. Use dd/mm/aaaa."
- The result count is announced politely after a filter changes; focus after a removal goes to the page heading.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-5** (safras of the same crop and different types are kept although their periods cross: the list shows both, each with its type), **AC-32** (the existing safras have no type: "—"). Derived: `list` is ordered by `starts_on DESC, id DESC` and filters by `crop` and by a date (the harvests that contain it); removed harvests are not listed; removing is blocked while any balance of the harvest is not zero (`harvest_has_stock`).

## Open points

- The date parameter is `date`, confirmed in `openapi.json`; the list has no `search`.
- Sorting is not offered: the API's order is fixed.
- The list has no filter by type: the API's list filters are `crop` and a date (`backend/crates/inventory/docs/products-and-harvests.md`, Harvest usecases). With few safras per crop a filter would not pay for itself; if it is wanted, it is a new `season` parameter in the API first.
- `season` is in the API once the type is built (`inventory`'s task); until the generated types have it, the column reads "—" for every row.

## Who reads the reports and not the harvests (grain merchant)

A member with `finance_report:read` and without `harvest:read` opens the same address and menu entry and sees only the closings (`GET /harvest-closings`, newest first, paginated): Safra (link to the closing), "Fechada em" and Situação ("Em vigor" or "Reaberto", with "Parcial" and "Desatualizado"). Empty: "Nenhuma safra fechada", "Os fechamentos de safra da companhia aparecem aqui.". No filter and no action.
