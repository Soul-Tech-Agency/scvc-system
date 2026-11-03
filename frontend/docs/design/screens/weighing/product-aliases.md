# Produtos da balança

**Route:** `/balanca/codigos/produtos` · **Layout:** App · **Users:** the office clerk, the owner or manager (sets up a new scale); read-only for anyone with only `product_alias:read` · **Permission to open:** owner or `product_alias:read`; linking needs `product_alias:update` · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/docs/linking.md` (ProductAlias, Usecases: ProductAlias get / list / update, Linking scale codes to the system), `backend/crates/weighing/docs/stock.md` (Stock), `backend/crates/weighing/docs/integration.md` (Ports: `ProductCatalog`), `backend/crates/inventory/docs/products-and-harvests.md` (Product, MeasurementUnit). Routes: the module's Routes section and its `utoipa` annotations (`backend/crates/weighing/src/infra/http/product_alias.rs`). Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1, 6.2, 6.6, 6.9, 6.12, 7.10, 8. The dialog that links is `link-alias-dialog.md`. The page follows `participant-aliases.md`; what differs is written here.

## Purpose

The scale software has its own list of products, each with a code: "MILHO" code 2, "MILHO EM GRAO" code 3. The system creates a *product code* the first time a ticket brings one. This list is where each code is told which product of the stock it is.

A ticket whose product code has no link cannot enter the stock, so **every code without a link is a blocker**; the default view is exactly that queue. Two codes for the same product (the operator writes it two ways) are two codes, both linked to the same product.

A code can also be marked **"Não vai ao estoque"** (firewood by the metro, `docs/product/features/firewood-by-the-metro.md` AC-5 and AC-6): it counts as resolved, not as a blocker, and its tickets are "Fora do estoque" (`patterns-badges.md`, `skipped`) with no alert. A code is either linked to a product or marked, never both.

Only products measured in kilograms can be linked, because the scale weighs in kilograms. The list does not create, rename, or remove a code: only the scale creates them.

## Layout

```
+------------------------------------------------------------------------------+
| Produtos da balança                                                          |
| 2 códigos sem vínculo                                                        |
| Cada produto cadastrado na balança tem um código. Vincule cada código ao     |
| produto do estoque. Dois códigos do mesmo produto são dois vínculos para o   |
| mesmo produto.                                                               |
|                                                                              |
| Participantes | Produtos | Descontos                                         |
|                                                                              |
| [ (lupa) Buscar pelo nome ou código na balança (x) ] [ Vínculo: Sem vínculo v ] |
| [ Balança: Todas v ] [ Produto: Todos v ]   Limpar filtros                   |
| +--------------------------------------------------------------------------+ |
| | Na balança            Balança             Vínculo                  [..]  | |
| |--------------------------------------------------------------------------| |
| | MILHO EM GRAO         Balança da matriz   [Sem vínculo]                  | |
| | código 3                                  [ Vincular ]             [..]  | |
| | SOJA                  Balança da matriz   Soja                           | |
| | código 1                                  [ Trocar vínculo ]       [..]  | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

The count follows the view ("2 códigos sem vínculo", "9 códigos", "1 código"); the pager appears only past 20 rows. Phone (360 px): the search and "Vínculo" inline, the other two filters in a "Filtros" sheet; each code is a list item: the name on the first line, "código 3 · Balança da matriz" below in `text-muted-foreground`, the link below that (the linked product's name, or the badge "Sem vínculo"), the button full width at 44 px, and the actions button at the top right.

## Components

`PageHeader` (no primary button), `SectionNav`, `FilterBar` (`SearchInput`, `Select`, `ProductCombobox`, "Limpar filtros", the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (link, 6.9), `DropdownMenu`, `Button`, `LinkAliasDialog` (`link-alias-dialog.md`), `ConfirmDialog` (`simple`, the undo), `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Filters

The default view is the codes without a link, in the API's order, 20 per page.

| Control | Label / placeholder | Options | URL | API parameter |
|---|---|---|---|---|
| Search | placeholder "Buscar pelo nome ou código na balança"; hidden label "Buscar produtos"; matches part of the name or of the scale's code (`external_id`), without accents, capitals, or punctuation ("prd087" finds "PRD-087") (Q70) | free text, 300 ms debounce | `busca` | `search` |
| Vínculo | "Vínculo: Sem vínculo" | Sem vínculo (`false`, the default; `linked=false`); Vinculados a produto (`true`; `linked=true&no_stock=false`); Não vão ao estoque (`sem-estoque`; `no_stock=true`, `linked` not sent); Todos (`todos`: nothing sent). **One control, no separate "Estoque" select**: the API counts a marked code as linked, so a second select next to the default "Sem vínculo" would answer "Nada encontrado" for "Não vão ao estoque" | `vinculado` | `linked`, `no_stock` |
| Balança | "Balança: Todas" | Todas as balanças; the company's scales by name. **Shown only when the member may read scales and the company has two or more** | `balanca` (the id) | `scale_id` |
| Produto | "Produto: Todos" | `ProductCombobox`, first option "Todos os produtos"; the codes linked to that stock product | `produto` (the id) | `product_id` |

A change goes back to page 1; "Limpar filtros" puts the default back. Choosing a product sets "Vínculo" to "Vinculados a produto" for the person (otherwise the result would always be empty).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Na balança | the name as the scale last sent it, plain text; below, "código {código}" in `text-muted-foreground`. A code the scale sent without a name reads "Código 3" in `text-muted-foreground` and has no second line (7.10) | left | `name`, `external_id` |
| Balança | the scale's name | left | `scale_name` |
| Vínculo | a linked code: the product's name (`product_name`) as a link to `/estoque/produtos/{product_id}` (plain text without `product:read`), with the inline button "Trocar vínculo" (`ghost`, `sm`); a marked code: the badge "Não vai ao estoque" (`outline`, icon `PackageX`: the neutral family of "Fora do estoque" with another icon, because one is the code's mark and the other a ticket's state) and **no inline button** (linking is refused while the mark exists; "Desmarcar" is in the menu); if `product_name` is `null` with `product_id` set the product was removed: "Produto removido" in `text-muted-foreground`, no link. An unlinked code: the badge "Sem vínculo" (`warning`, `Link2Off`) with the inline button "Vincular" (`outline`, `sm`). The inline buttons need `product_alias:update`. There is no "Categoria · Tipo · unidade" line under the name, though the API now gives `product_category`, `product_subcategory`, and `product_unit` with the code (Q69): the list shows the name alone, as built (Q94 asks whether to add the line) | left | `product_id`, `product_name`, `product_category`, `product_subcategory`, `product_unit` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Vincular / Trocar vínculo | owner or `product_alias:update` | opens `link-alias-dialog.md` |
| Desfazer vínculo | owner or `product_alias:update`, and the code is linked | the `simple` confirmation of `link-alias-dialog.md` |
| Marcar «não vai ao estoque» | owner or `product_alias:update`, and code not marked. Disabled with the reason "Desfaça o vínculo antes." while it is linked | `ConfirmDialog` (default variant): title "Marcar «{nome}» como «não vai ao estoque»?" ("…o código {código}…" without a name); text "Os tickets deste código que esperam vínculo passam a «Fora do estoque», sem alerta, e ficam de fora do total de sacas; o peso líquido deles é mantido. Os próximos tickets chegam assim também. Os que já foram lançados no estoque não mudam."; buttons "Marcar" and "Cancelar"; toast "Código marcado como não vai ao estoque." |
| Desmarcar «não vai ao estoque» | same permission, and code marked; first item of a marked code's menu ("Vincular" is not offered) | same dialog: title "Desmarcar «{nome}» de «não vai ao estoque»?"; text "Os próximos tickets deste código voltam a esperar um vínculo. Os que já ficaram «Fora do estoque» continuam como estão."; buttons "Desmarcar" and "Cancelar"; toast "Marca «não vai ao estoque» removida." |
| Ver tickets | owner or `ticket:read` | goes to `/balanca/tickets?produto_balanca={id}&periodo=todos` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=product_alias&registro={id}` |

The menu button is named "Ações de {nome} (código {código})".

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; search; filter; page | changes the URL, then the query | `GET /product-aliases?page=&per_page=&search=&linked=&no_stock=&scale_id=&product_id=` (`weighing_product_alias_list`) → `{ data: ProductAliasData[], meta }`, newest code first (`created_at DESC, id DESC`); an item is `id`, `scale_id`, `scale_name`, `external_id`, `name`, `product_id`, `product_name`, `product_category`, `product_subcategory`, `product_unit`, `no_stock`, `created_at` |
| Limpar filtros | as above | same list call |
| Vincular, Trocar vínculo, Desfazer vínculo, Marcar, Desmarcar | as in the dialog's spec (the mark: the row actions above); the list is fetched again after each | `PATCH /product-aliases/{id}` (`weighing_product_alias_update`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the `SectionNav`, and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, default ("Sem vínculo") | `Empty` with icon `Link2`, title "Nenhum código sem vínculo", text "Todos os produtos que a balança já enviou estão vinculados. Quando chegar um novo, ele aparece aqui.", button "Ver todos os códigos" |
| Empty, no code at all | `Empty` with icon `Link2`, title "Nenhum produto ainda", text "Os produtos aparecem aqui quando chega o primeiro ticket que os usa. Só a balança cria os códigos; aqui você vincula cada um a um produto do estoque." |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum código corresponde à busca ou aos filtros escolhidos. Confira o que você digitou ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os produtos."; the others keep working |
| 422 `no_stock_with_product` (marking a linked code, or linking a marked one, changed in another tab) | the API's message in the dialog's `Alert`; the list is fetched again and the dialog stays open |
| Success of a row action | the toast of the dialog and the refreshed list |

## Responsive

360 px as above. From 768 px the table shows all columns; between 768 and 1023 px "Balança" goes under the name in the first column.

## Accessibility

- Table `caption` "Códigos de produtos da balança"; the actions column header is the hidden text "Ações"; the `SectionNav` is a `nav` with an `aria-label`.
- The link status is a word in a badge with an icon; the inline button's name says which code ("Vincular o código 3, MILHO EM GRAO").
- The result count is announced politely after a filter changes. Focus after an action that makes a row leave the list goes to the page heading; marking or unmarking makes the row leave when the code no longer fits the chosen "Vínculo" (marking leaves "Sem vínculo"; unmarking leaves "Não vão ao estoque").
- The mark is a word with an icon in a badge, never color alone; the menu is "Ações de {nome} (código {código})".

## Acceptance criteria covered

AC-5 and AC-6 of `firewood-by-the-metro.md` (the mark and what it does to the tickets; the sweep is the API's). Derived from `weighing`: `list` filters `scale_id`, linked or unlinked, `product_id`, and a search by name; `update` links the code to a product of the company measured in kilograms (`product_not_in_kilograms` otherwise) or unlinks it, and changes nothing else; a ticket is complete for the stock only when its product code is linked or marked "não vai ao estoque"; aliases are created only by the scale.

## Open points

- Nothing here is assumed any more: the route, the parameters (`linked`, `scale_id`, `product_id`, `search`), and the fields are the module's own (Q24 and Q33 are in 14.1). The module is in `backend/openapi.json`.
- The linked product's category, type, and unit come with the code now (Q69, answered in 14.1), and the list does not show them (Q94). The search matches the code too (Q70, answered in 14.1).
