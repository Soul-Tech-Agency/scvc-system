# Talhões

**Route:** `/lavoura/talhoes` · **Layout:** App · **Users:** the farm manager and the owner (the farm's plots), the office clerk · **Permission to open:** owner or `field:read`; the actions need `field:create`, `field:update`, `field:delete` · **Company kind:** farm only (a grain merchant gets the "not available" state, 6.7)

Rules: `backend/crates/farming/docs/fields-and-plantings.md` (Field, Area, Field usecases, Routes, Errors). Feature: `docs/product/features/fields.md` (slice 1: AC-1 to AC-4, AC-9). Contract: the module's routes (`/fields`), with the operation ids `farming_field_*`; the module is not in `backend/openapi.json` yet, so the names follow the module's pattern and are confirmed when the backend is built. Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1, 6.2, 6.5, 6.6, 7.10, 8. Area units: 7.13.

## Purpose

The registry of the farm's plots. Every application, every colheita, and every expense of the farm is tied to a talhão in a safra, so the farm registers its talhões once, with the area, and then says what each one has in each safra (`field-form.md`, "Plantios do talhão").

The area is kept in hectares and shown in the three units the farm uses: hectare, alqueire paulista ("alqueirinho", 2,42 ha), and alqueire mineiro ("alqueirão", 4,84 ha). The list reads "242,00 ha" with "100,00 alq. paulista · 50,00 alq. mineiro" under it.

The page is the first of two sibling pages, "Talhões" and "Propriedades" (`properties.md`), joined by a `SectionNav`. A propriedade (a fazenda) is optional: a farm with one fazenda needs none.

## Layout

Desktop:

```
+------------------------------------------------------------------------------+
| Talhões                                               [ + Novo talhão ]      |
| 24 talhões                                                                   |
| As áreas da fazenda. Cada aplicação, colheita e despesa é ligada a um talhão |
| numa safra.                                                                  |
|                                                                              |
| Talhões | Propriedades                                                       |
|                                                                              |
| [ (lupa) Buscar pelo nome (x) ] [ Propriedade: Todas v ]      Limpar filtros |
| +--------------------------------------------------------------------------+ |
| | Talhão            Propriedade        Área                           [..] | |
| |--------------------------------------------------------------------------| |
| | Talhão A          Paraúna                                    242,00 ha   | |
| |                                  100,00 alq. paulista · 50,00 alq. mineiro | |
| | Talhão B          Paraúna                                    121,00 ha   | |
| |                                   50,00 alq. paulista · 25,00 alq. mineiro | |
| | Baixada           Sem propriedade                              9,68 ha   | |
| |                                    4,00 alq. paulista · 2,00 alq. mineiro  | |
| +--------------------------------------------------------------------------+ |
| 1–20 de 24      Linhas por página [20 v]               < Anterior 1 2 Próxima > |
+------------------------------------------------------------------------------+
```

Phone (360 px): the search and "Propriedade" inline (2 filters); each talhão is a list item: the name as the link, the actions button at the top right, "Paraúna" below in `text-muted-foreground`, then the area ("242,00 ha") and under it "100,00 alq. paulista · 50,00 alq. mineiro" in `text-muted-foreground`. The primary button "Novo talhão" goes under the title, full width.

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`SearchInput`, `Select`, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `Area` (the display of an area, `components/shared`, 7.13), `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is every talhão, in the API's order (the propriedade's name with those without one first, then the talhão's name), 20 per page.

| Control | Label / placeholder | Options | URL | API parameter |
|---|---|---|---|---|
| Search | placeholder "Buscar pelo nome"; hidden label "Buscar talhões" | free text, 300 ms debounce | `busca` | `search` |
| Propriedade | "Propriedade: Todas". **Shown only when the company has at least one propriedade** (read once with `GET /properties?per_page=100`) | Todas as propriedades; "Sem propriedade"; the propriedades by name | `propriedade` (the id, or `sem`) | `property_id`; `without_property=true` for "Sem propriedade" |

A change goes back to page 1. "Limpar filtros" clears both.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Talhão | the name as a link to `/lavoura/talhoes/{id}` | left | `name` |
| Propriedade | the propriedade's name; "Sem propriedade" in `text-muted-foreground` when none. Hidden below 768 px (it joins the item's second line) | left | `property_name` |
| Área | `Area` (full variant): "242,00 ha" and under it, in `text-muted-foreground`, "100,00 alq. paulista · 50,00 alq. mineiro" | right, `tabular-nums` | `area_m2` (square meters; the screen converts) |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Editar (or "Ver" without `field:update`) | always | goes to `/lavoura/talhoes/{id}` |
| Ver aplicações | owner or `field_application:read` | goes to `/lavoura/aplicacoes?talhao={id}` |
| Ver colheitas | owner or `field_harvest:read` | goes to `/lavoura/colheitas?talhao={id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=field&registro={id}` |
| Remover | owner or `field:delete`; after a `Separator`, `text-destructive` | the confirmation below |

The menu button is named "Ações do talhão {nome}".

**Remover confirmation (`simple`):** title "Remover o talhão {nome}?"; text "Ele sai da lista de talhões e não aceita mais plantio, aplicação nem colheita. O que já foi registrado nele continua no histórico e nos custos. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Talhão removido." and the list reloads. A 404 `not_found` (already removed) closes the dialog and reads the list again; any other error is a toast. Purging a talhão (owner only, only one without plantios) has no screen, as for the harvests (Q11).

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo talhão (`field:create`) | goes to `/lavoura/talhoes/novo`; with a propriedade chosen in the filter, `?propriedade={id}` so the form starts with it | none |
| Open the list; search; filter; page | changes the URL, then the query | `GET /fields?page=&per_page=&search=&property_id=&without_property=` (`farming_field_list`) → `{ data: [{ id, name, property_id, property_name, area_m2, created_at, deleted_at }], meta }` |
| Remover | the confirmation above | `DELETE /fields/{id}` (`farming_field_remove`) |
| Limpar filtros | clears `busca` and `propriedade` | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the `SectionNav`, and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no talhão yet | `Empty` with icon `LandPlot`, title "Nenhum talhão cadastrado", text "Cadastre os talhões da fazenda com a área de cada um. Depois, cada aplicação e cada colheita é ligada a um talhão, e você vê quanto cada um gastou e produziu.", button "Cadastrar talhão" (only with `field:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum talhão corresponde à busca ou à propriedade escolhida. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (grain merchant) | `NotAvailableState` |
| Removing | the dialog's confirm button "Removendo…" |
| Success | toast "Talhão removido." |

## Responsive

360 px as above. From 768 px the table shows its columns; the "Propriedade" column is hidden between 768 and 1023 px only if the table does not fit without scrolling. The pager is shown only past 20 talhões (6.1).

## Accessibility

- Table `caption` "Lista de talhões"; the first column is the link; the area is real text with its units ("242,00 ha"), and "alq." has `title`/`abbr` "alqueire" the first time it appears on the page (section 10).
- The `SectionNav` is a `nav` named "Páginas de talhões e propriedades"; the current link has `aria-current="page"`.
- The result count is announced politely after a filter changes; focus after a removal goes to the page heading.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-1** (the list shows "242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro"), **AC-3** (the filter by propriedade; talhões with the same name in different propriedades are listed), **AC-4** (a grain merchant gets `NotAvailableState`; the menu has no Lavoura), **AC-9** (a removed talhão leaves the list), **AC-29** (`field:read`).

## Open points

- The `without_property=true` parameter and the `search` of `GET /fields` are in `backend/crates/farming/docs/fields-and-plantings.md` (Usecases). The list does not tell how many plantios a talhão has; the page of the talhão does.
- The list shows no total area: the API paginates and gives no totals, and a sum of one page would mislead. The safra's total area is in `harvest-comparison.md`.
