# Produtos

**Route:** `/estoque/produtos` · **Layout:** App · **Users:** the office clerk (registers what the company keeps or uses), the owner or manager; read-only for anyone with only `product:read` · **Permission to open:** owner or `product:read`

Rules: `backend/crates/inventory/docs/products-and-harvests.md` (Product entity and invariants, Value objects, Product usecases), `backend/crates/inventory/docs/product-categories.md` (the sub-item lists). Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 8.

## Purpose

Find a product fast, and open, remove, or register one. A product is anything the company keeps in stock or uses: grain, seed, fertilizer, defensivos, fuel, parts, packaging. Each has a category, a type inside the category (the "sub-item": soja, ureia, diesel S10), and a unit (kg, L, un; "un" is whole or "aceita decimais", both shown "un") that never change after the product is registered (whole and decimal "un" can change until the first movement, see `product-form.md`). The list is the home of the area's registry; the stock itself is in `stock-balances.md`.

## Layout

```
+------------------------------------------------------------------------------+
| Produtos                                                  [ + Novo produto ] |
| 58 produtos                                                                  |
|                                                                              |
| [ (lupa) Buscar por nome            (x) ] [ Categoria: Todas v ] [ Tipo: Todos v ] |
| +--------------------------------------------------------------------------+ |
| | Nome                Categoria        Tipo            Unidade        [..]  | |
| |--------------------------------------------------------------------------| |
| | Soja                Grãos            Soja            kg             [..]  | |
| | Diesel S10          Combustíveis     Diesel S10      L              [..]  | |
| | Ureia 46%           Fertilizantes    Ureia           kg             [..]  | |
| | Óleo de motor 15W40 Lubrificantes    Óleo de motor   L              [..]  | |
| +--------------------------------------------------------------------------+ |
| 1–20 de 58        Linhas por página [20 v]       < Anterior 1 2 3 Próxima >  |
+------------------------------------------------------------------------------+
```

Phone (360 px): search full width; "Categoria" and "Tipo" below it, stacked (two filters stay inline); then list rows: the name as a link, "Categoria · Tipo" below in `text-muted-foreground`, the unit at the end, the actions button at the top right.

## Components

`PageHeader`, `FilterBar` (`SearchInput`, two comboboxes, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label / placeholder | Options | URL | API parameter |
|---|---|---|---|---|
| Search | placeholder "Buscar por nome"; hidden label "Buscar produtos" | free text, 300 ms debounce | `busca` | `search` |
| Categoria | the trigger shows "Categoria: Todas" | Todas as categorias; the 14 categories of the table in `product-form.md` (a searchable combobox) | `categoria` (the API's value, `fuel`) | `category` |
| Tipo | the trigger shows "Tipo: Todos"; the label is "Cultura" for Grãos and Sementes | Todos os tipos; the sub-items of the chosen category (searchable). Disabled until a category is chosen, with the hint "Escolha uma categoria." | `tipo` (the API's value, `diesel_s10`) | `subcategory` |

The default view is every product, newest first (the API's order), 20 per page. Changing the category clears "Tipo". A change in the search or a filter goes back to page 1.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | a link to `/estoque/produtos/{id}` | left | `name` |
| Categoria | the category in words (the "Business term" column of `product-form.md`) | left | `category` |
| Tipo | the sub-item in words; "—" for Outros | left | `subcategory` |
| Unidade | "kg", "L", or "un", with the full word in `title` ("quilograma", "litro", "unidade"; for a fractional product "unidade (aceita decimais)", so the two can be told apart by hover and by screen readers) | left | `unit` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Editar (or "Ver" without `product:update`) | always | goes to `/estoque/produtos/{id}` |
| Ver saldos | owner or `stock_balance:read` | goes to `/estoque/saldos?produto={id}` |
| Ver movimentos | owner or `movement:read` | goes to `/estoque/movimentos?produto={id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=product&registro={id}` |
| Remover | owner or `product:delete` | `ConfirmDialog` then `DELETE /products/{id}` (`inventory_product_remove`) → 200 with the product, removed |

**Remover confirmation (`simple`):** title "Remover o produto {nome}?"; text "Ele sai da lista de produtos. O estoque dele precisa estar zerado. Os movimentos já registrados continuam no histórico. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Produto removido." and the list reloads. If the API refuses because a balance is not zero, it answers 422 `product_has_stock` ("O produto ainda tem estoque. Zere os saldos dele antes de remover."): the message shows as an `Alert` inside the dialog, which stays open, with the line "Zere o estoque do produto com uma saída, uma perda ou um ajuste, e tente de novo." and the link "Ver saldos do produto" (with `stock_balance:read`). A 404 `not_found` (already removed) closes the dialog and reads the list again; a 409 `conflict` is a toast.

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo produto (`product:create`) | goes to `/estoque/produtos/novo` | none |
| Search, filter, page | change the URL, then the query | `GET /products?page=&per_page=&search=&category=&subcategory=` (`inventory_product_list`) → `{ data: [{ id, name, category, subcategory, unit, created_at, deleted_at }], meta }`, newest first; `search` matches the name without accents or case. A 422 `invalid` for a category or sub-item the API does not know is a toast |
| Limpar filtros | clears `busca`, `categoria`, and `tipo`, goes to page 1 | same list call |

Purging a product (owner only, only for one that is in no movement) has no screen: the foundation never says "apagar" (Q11).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no product yet | `Empty` with icon `Package`, title "Nenhum produto cadastrado", text "Cadastre o que a companhia guarda ou usa: grãos, sementes, adubo, defensivos, combustível, peças. Sem produto não há como registrar estoque.", button "Cadastrar produto" (only with `product:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum produto corresponde à busca ou aos filtros escolhidos. Confira o que você digitou ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Removing | the dialog's confirm button "Removendo…" |
| Success | toast "Produto removido." |

## Responsive

360 px as above; the primary button "Novo produto" goes under the title, full width. From 768 px all columns show; between 768 and 1023 px "Tipo" goes under "Categoria" in the same cell.

## Accessibility

- The search is a labelled `search` region; the two comboboxes are labelled "Categoria" and "Tipo"; the disabled "Tipo" explains itself with its hint (not only a tooltip).
- Table `caption` "Lista de produtos"; the first column is the link; the actions column header is the hidden text "Ações"; each menu button is named "Ações de {nome}".
- The result count is announced politely after a filter changes ("12 produtos encontrados"). Focus after a removal goes to the page heading.

## Acceptance criteria covered

None (no feature spec). Derived: `list` filters `category`, `subcategory`, and `search` (by name); removed products are not listed; removing is blocked while any balance is not zero.

## Open points

- The category and sub-item labels and the unit rules come from a table bundled with the app in `src/lib/product-categories.ts`, shared with `ProductCombobox` (Q16, decided in `design-system.md` 14.1); the API only validates what it receives.
- Sorting is not offered: the API's order is fixed.
