# Dados fiscais dos produtos

**Route:** `/fiscal/produtos` · **Layout:** App · **Users:** the owner and whoever prepares the products for invoicing (the clerk who registers products, the accountant's contact); read-only for anyone with only `product_tax:read` · **Permission to open:** owner or `product_tax:read`; "Editar dados fiscais" needs `product_tax:update` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/CLAUDE.md` (ProductTax, Issuing a note for a sale: `product_without_ncm`, Usecases: product tax get / list / update). Patterns: `design-system.md` 6.1, 6.2, 6.4, 6.9 (fiscal), 7.11, 8.

## Purpose

A product can be on a note only if it has an **NCM** (the 8-digit code of the goods) and the unit that goes on the note. The stock owns the products; `fiscal` adds only this data (`ProductTax`). The page lists the company's products with their fiscal data and **shows first the ones that are missing it**, because a sale of a product without an NCM is refused when the note is issued (`product_without_ncm`).

One job: give each product its NCM. The NCM is the accountant's; the page offers no list of codes and no suggestion.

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

(The NCM above is only a shape.) The products without NCM come first: the order is the API's, which puts them at the top (Q50). Phone (360 px): list rows with the name, "Categoria · Tipo" below, the NCM or the badge "Sem NCM", and the actions button at the top right.

## Components

`PageHeader`, `FilterBar` (`SearchInput`, `Select`), `DataTable` with `mobileRow` and the pager, `Badge` (6.9, fiscal), `Ncm` (7.11), `DropdownMenu`, `Dialog`, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Busca | `SearchInput`, label hidden "Buscar produto", placeholder "Buscar por nome" | the standard search of 6.2 | `busca` | `search` (assumed, Q50) |
| Dados fiscais | "Dados fiscais: Todos" | Todos; Sem NCM (`false`); Com NCM (`true`) | `fiscal` (`true` or `false`) | `configured` (assumed) |

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | the name as a link to `/estoque/produtos/{id}` (with `product:read`; plain text otherwise); below, "Categoria · Tipo" in `text-muted-foreground` | left | `product.name`, `product.category`, `product.subcategory` (Q49) |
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
| NCM | `NcmInput` (7.11): 8 digits shown as `0000.00.00`, `inputMode="numeric"` | yes | the current value; empty | "Informe o NCM." · "NCM inválido. Use 8 números." | `ncm` |
| Unidade na nota | text, uppercase, `max-w-32` | yes | the current value, or "KG" | "Informe a unidade da nota." | `unit` |

The unit starts as "KG", the module's default. The quantity of a note is in kilograms, so another unit is a choice for the accountant; the helper says so and the screen does not validate the unit against a list (Q52).

## Actions

Routes follow the API's standard and are assumed until `openapi.json` has them.

| Action | What it does | Call |
|---|---|---|
| Open the list | loads the products with their fiscal data | `GET /product-taxes?page=1&per_page=20&search=&configured=` (fiscal, product tax list; assumed to list every product of the company, Q50) |
| Salvar (the dialog) | creates or changes the data; on 200 the dialog closes, toast "Alterações salvas.", the row updates | `PUT /product-taxes/{product_id}` `{ ncm, unit }` (fiscal, product tax update; assumed) |

## What the response must carry

Designed with the recommended option of Q49 and Q50.

| Part | Needed |
|---|---|
| Item | `product: { id, name, category, subcategory, unit }` and `tax: { ncm, unit }` or null, for every product of the company |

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
| Saving | "Salvando…" on the button; the fields disabled |
| Success | the toast above |

## Responsive

360 px as above; the dialog is full width with a stacked footer and the NCM field has `inputMode="numeric"`.

## Accessibility

- Table `caption` "Dados fiscais dos produtos"; "Sem NCM" is a word in a badge with an icon, not a color.
- The dialog's focus starts on "NCM" and returns to the actions button; the helpers are tied to the fields with `aria-describedby`.

## Acceptance criteria covered

None (no feature spec). Derived from the module: a product's fiscal data is its NCM (8 digits) and its commercial unit (default KG); it is created or changed by the same usecase; a sale of a product without an NCM is refused when the note is issued (`product_without_ncm`), which this page lets the owner fix before.

## Open points

- Whether the product list includes the products that have no fiscal data yet, its parameters, and the embedded product (Q49, Q50).
- Whether the unit can differ from KG when the note carries the quantity in kilograms (Q52).
