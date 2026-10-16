# Dados fiscais dos produtos

**Route:** `/fiscal/produtos` · **Layout:** App · **Users:** the owner and whoever prepares the products for invoicing (the clerk who registers products, the accountant's contact); read-only for anyone with only `product_tax:read` · **Permission to open:** owner or `product_tax:read`; "Editar dados fiscais" needs `product_tax:update`; listing the products that still have no NCM needs `product:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/tax-rules.md` (ProductTax, Usecases: product tax get / list / update, Routes), `backend/crates/fiscal/docs/issuing.md` (Issuing a note for a sale: `product_without_ncm`). Contract: `src/infra/http/product_tax.rs` (`fiscal_product_tax_list`, `fiscal_product_tax_get`, `fiscal_product_tax_update`) and `inventory_product_list`. Patterns: `design-system.md` 6.1, 6.2, 6.4, 6.9 (fiscal), 7.11, 8.

## Purpose

A product can be on a note only if it has an **NCM** (the 8-digit code of the goods) and the unit that goes on the note. The stock owns the products; `fiscal` adds only this data (`ProductTax`). The page lists the company's products with their fiscal data and **shows first the ones that are missing it**, because a sale of a product without an NCM is refused when the note is issued (`product_without_ncm`).

One job: give each product its NCM. The NCM is the accountant's; the page offers no list of codes and no suggestion.

The API's list of fiscal data holds **only the products that have it**, so the products that are missing it come from the stock's product list and the page joins the two on the screen (see "What changed to fit the API").

## Layout

```
+------------------------------------------------------------------------------+
| Dados fiscais dos produtos                                                   |
| 12 produtos · 3 sem NCM                                                      |
| O NCM e a unidade que saem na nota. Sem NCM, uma venda do produto não       |
| recebe nota fiscal.                                                          |
|                                                                              |
| [ (lupa) Buscar por nome            (x) ]  [ Dados fiscais: Todos v ]        |
| +--------------------------------------------------------------------------+ |
| | Produto                      NCM            Unidade na nota           [..]| |
| |--------------------------------------------------------------------------| |
| | Milho                        [Sem NCM]      —                         [..]| |
| | Grãos · Milho                                                            | |
| | Soja                         1201.90.00     KG                        [..]| |
| | Grãos · Soja                                                             | |
| +--------------------------------------------------------------------------+ |
| 1–12 de 12                                                                   |
+------------------------------------------------------------------------------+
```

(The NCM above is only a shape.) The products without NCM come first, then the others by name: the screen orders them, because the API's list has no such order. Phone (360 px): list rows with the name, "Categoria · Tipo" below, the NCM or the badge "Sem NCM", and the actions button at the top right.

## Components

`PageHeader`, `FilterBar` (`SearchInput`, `Select`), `DataTable` with `mobileRow` and the pager (the paging is made on the screen), `Badge` (6.9, fiscal), `Ncm` (7.11), `DropdownMenu`, `Dialog`, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## How the list is built

Two reads, both small by nature (a company has dozens of products, and only some have fiscal data), made together when the page opens and kept for 30 seconds:

1. `GET /products` (`inventory_product_list`), every page at `per_page=100` until the total is reached: the product's `id`, `name`, `category`, `subcategory`. Needs `product:read`.
2. `GET /product-taxes` (`fiscal_product_tax_list`), every page at `per_page=100`: `product_id`, `ncm`, `unit`, and the product's names.

A row is a product with its `ncm` and `unit` when step 2 has the `product_id`, and the badge "Sem NCM" when it does not. Search, the filter, the order, and the pager work on this joined list, on the screen (a small list, no round trip per keystroke). If the company has more than 1.000 products, the page stops reading at 1.000 and shows an `Alert` (info): "A lista mostra os primeiros 1.000 produtos. Use a busca para achar os outros." and the search then asks the stock (`search`) instead of filtering what was read. **Without `product:read`** the page lists only step 2, and an `Alert` (info) says "Você não tem permissão para ver os produtos, então a lista mostra só os que já têm dados fiscais."

A fiscal-data entry whose product the stock no longer finds (`product_name` is `null`) is shown with the name "Produto removido" and no link, and cannot be edited.

## Filters

| Control | Label | Options | URL | Done by |
|---|---|---|---|---|
| Busca | `SearchInput`, label hidden "Buscar produto", placeholder "Buscar por nome" | the standard search of 6.2; without accents or capitals | `busca` | the screen, on the joined list |
| Dados fiscais | "Dados fiscais: Todos" | Todos; Sem NCM (`false`); Com NCM (`true`) | `fiscal` (`true` or `false`) | the screen |

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | the name as a link to `/estoque/produtos/{id}` (with `product:read`; plain text otherwise); below, "Categoria · Tipo" in `text-muted-foreground` (the labels of the bundled catalog, `lib/product-categories.ts`; an unknown code is shown as the code) | left | `product_name`, `category`, `subcategory` |
| NCM | `Ncm`, "1201.90.00"; the badge "Sem NCM" (`warning`) when the product has none | left, `tabular-nums` | `ncm` |
| Unidade na nota | the commercial unit ("KG"); "—" when there is no fiscal data | left | `unit` |
| (Ações) | `MoreHorizontal` menu | right | — |

The menu button is named "Ações de {produto}".

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Editar dados fiscais (or "Informar NCM" for a product without it) | owner or `product_tax:update` | opens the dialog below |
| Ver produto | owner or `product:read` | goes to `/estoque/produtos/{id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=product_tax&registro={id}` |

There is no removal: the module has no such usecase.

## Dialog: Dados fiscais

```
+--------------------------------------------------------------+
| Dados fiscais de Milho                                  [x]  |
| O que sai na nota quando este produto é vendido.             |
|                                                              |
| NCM                                                          |
| [ ____.__.__ ]                                               |
| Os 8 números que o seu contador informa para este produto.   |
|                                                              |
| Unidade na nota                                              |
| [ KG ]                                                       |
| A nota leva a quantidade em quilos. Mude só se o seu         |
| contador pedir.                                              |
|                                                              |
|                         [ Cancelar ] [ Salvar ]              |
+--------------------------------------------------------------+
```

`sm:max-w-md`.

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| NCM | `NcmInput` (7.11): 8 digits shown as `0000.00.00`, `inputMode="numeric"` | yes (the API requires it the first time) | the current value; empty | "Informe o NCM." · "NCM inválido. Use 8 números." | `ncm` |
| Unidade na nota | text, uppercase, `max-w-32`, 1 to 6 characters (the API's range) | yes | the current value, or "KG" | "Informe a unidade da nota." · "A unidade na nota deve ter de 1 a 6 caracteres." (the API's own message) | `unit` |

The unit starts as "KG", the module's default. The quantity of a note is in kilograms, so another unit is a choice for the accountant; the helper says so and the screen does not validate the unit against a list (Q52).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list | builds the list as described above | `GET /products?page=&per_page=100` and `GET /product-taxes?page=&per_page=100` |
| Salvar (the dialog) | creates or changes the data; on 200 the dialog closes, toast "Alterações salvas.", the row updates | `PATCH /product-taxes/{product_id}` `{ ncm, unit }` (`fiscal_product_tax_update`; it is a `PATCH`, not a `PUT`; any other field is a 400) |

## What the response carries

As built: a fiscal-data item is `product_id`, `product_name`, `category`, `subcategory` (the three `null` once the stock no longer finds the product), `ncm`, `unit` (Q49 answered).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 8 skeleton rows (5 list items on a phone) |
| Loaded | as in the layout; the description counts "{n} produtos · {k} sem NCM" |
| All have NCM | the description reads "{n} produtos" and no count of what is missing |
| Empty, nothing yet | `Empty` with `Package`, title "Nenhum produto cadastrado", text "Os produtos do estoque aparecem aqui para receber o NCM.", and, with `product:create`, the button "Cadastrar produto" (`/estoque/produtos/novo`) |
| Empty, filtered | `Empty` with `SearchX`, title "Nada encontrado", text "Nenhum produto corresponde à busca ou ao filtro.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| 422 `invalid` | the API's message under the field in `field` |
| 404 `not_found` (the product was removed) | `Alert` destructive inside the dialog with the API's message; the list reloads |
| 502 `gateway_error` (the stock could not be read) | on the list: the error state; on a save: toast with the API's message |
| Saving | "Salvando…" on the button; the fields disabled |
| Success | the toast above |

## Responsive

360 px as above; the dialog is full width with a stacked footer and the NCM field has `inputMode="numeric"`.

## Accessibility

- Table `caption` "Dados fiscais dos produtos"; "Sem NCM" is a word in a badge with an icon, not a color.
- The dialog's focus starts on "NCM" and returns to the actions button; the helpers are tied to the fields with `aria-describedby`.

## Acceptance criteria covered

None (no feature spec). Derived from the module: a product's fiscal data is its NCM (8 digits) and its commercial unit (default KG); it is created or changed by the same usecase; a sale of a product without an NCM is refused when the note is issued (`product_without_ncm`), which this page lets the owner fix before.

## What changed to fit the API

The earlier version assumed `GET /product-taxes` listed every product, with `search` and a filter for the ones with no data, and that the update was a `PUT`. The API lists only the products that have data (ordered by product id, no parameters but the page) and updates with a `PATCH`. So the page joins the stock's product list with it, on the screen, and puts "Sem NCM" first itself. Q78 in `design-system.md`, 14.2, asks the API for the join.

## Open points

- Whether the API should list the products without data (and take `search` and a filter), so the screen does not have to read the whole catalogue (Q78).
- Whether the unit can differ from KG when the note carries the quantity in kilograms (Q52).
