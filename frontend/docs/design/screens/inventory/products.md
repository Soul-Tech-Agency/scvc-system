# Products (produtos)

## Purpose, users, route

- **Purpose:** the catalog of what the company keeps in stock or uses: grain, seeds, fertilizer, fuel, parts, and so on. Every movement, balance, ticket link, and purchase picks a product from here.
- **Users:** the office clerk and the owner (register, rename, remove); scale operator and farm manager only read (`product:read`).
- **Route:** `/estoque/produtos` (assumed, A2). Menu: Estoque > Produtos, for the owner or `product:read`. Both company kinds.
- **API:** `GET /products?page&per_page&category&subcategory&search`, `POST /products`, `GET /products/{id}`, `PATCH /products/{id}` (only `name`), `DELETE /products/{id}`. `POST /products/{id}/purge` exists and is **not offered** (Q22).
- `ProductData`: `id`, `name`, `category`, `subcategory` (null only for `other`), `unit` (`kilogram`, `liter`, `unit`), `created_at`, `deleted_at`.
- **Gap (Q20):** the API has no catalog of categories, sub-items, and allowed units. The form needs it (see "Category table"). Until the API serves it, the frontend keeps a static table, `lib/product-categories.ts` (shared with harvests and balances), built from `backend/crates/inventory/docs/product-categories.md` (pt-BR names are in that file's third column). Q20.

## Layout

```
Produtos                                              [+ Cadastrar produto]
+-----------------------------------------------------------------------+
| [Buscar por nome  /] [Categoria v] [Tipo v] [Limpar filtros]          |
+-----------------------------------------------------------------------+
| Nome              Categoria        Tipo            Unidade        [..]|
| Soja              Grãos            Soja            Quilo (kg)         |
| Diesel S10        Combustíveis     Diesel S10      Litro (L)          |
| Ureia 46%         Fertilizantes    Ureia           Quilo (kg)         |
| Silo bolsa 60 m   Embalagens       Silo bolsa      Unidade (un)       |
+-----------------------------------------------------------------------+
| 1-20 de 38                      [20 v] por página       [<] 1 2 [>]   |
+-----------------------------------------------------------------------+
```

- **Components:** `PageHeader`, `DataTable`, `Input` (search), `Select` (Categoria), `Combobox` (Tipo, the sub-item list of the chosen category; disabled until a category is chosen), `Badge variant="secondary"` for Categoria (text only), `ResponsiveDialog` for the form, `ConfirmDialog`, `Empty`, `Skeleton`.
- **Columns:** Nome (first cell is the link that opens the form in edit mode), Categoria, Tipo (the sub-item: "Cultura" for grain and seed, "Tipo" otherwise; `–` for Outros), Unidade, row actions. Order is the API's (newest first, see Q21).
- **Filters** (URL, names as the API): `search` (by name; 300 ms; 2 characters; `/` focuses it), `category`, `subcategory`. No default filter. "Limpar filtros" when any is set. Changing `category` clears `subcategory`.
- **Row actions** (`DropdownMenu`, "Ações de {nome}"): "Editar" (`product:update`), "Ver saldo" (link to `/estoque/saldos?product_id=`, `stock_balance:read`), "Ver movimentos" (link to `/estoque/movimentos?product_id=`, `movement:read`), "Excluir" (`product:delete`, destructive, last).
- **`base`:** cards with name, `Categoria · Tipo`, unit.
- **`md`:** the full table fits (4 columns); Tipo stays.
- **Keyboard:** `n` opens "Cadastrar produto"; `j`/`k`, arrows, Enter as in 5.1.

## Form: register and edit (`ResponsiveDialog`, `Dialog` 28rem on `lg`, bottom `Drawer` on `base`)

```
Cadastrar produto
Nome              [                                  ]
Categoria         [Escolha a categoria              v]
Cultura           [Escolha a cultura                v]     (label: Cultura | Tipo)
Como é contado    (o) Quilo (kg)   ( ) Unidade (un)
                  Não pode ser alterado depois de criado.
[Cancelar]  [Cadastrar e adicionar outro]  [ Cadastrar produto ]
```

### Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome | `Input`, trimmed | yes | empty | "Informe o nome." | `name` |
| Categoria | `Select` of the 14 categories (table below), searchable `Combobox` is not needed | yes | none | "Escolha a categoria." | `category` |
| Cultura (Grãos, Sementes) or Tipo (the others) | `Combobox` with the category's sub-item list; hidden for Outros | yes, except Outros | none | "Escolha a cultura." / "Escolha o tipo." | `subcategory` |
| Como é contado | `RadioGroup` with the allowed units; a single allowed unit is shown as read-only text with the lock icon | yes | the only allowed unit; else none | "Escolha como o produto é contado." | `unit` |

Rules shown by the form (from the module doc; the API is the authority):

- Changing the category clears the sub-item and re-evaluates the units.
- Allowed units: Grãos kg only; Sementes kg or un; Combustíveis follow the sub-item (liter for diesel, gasoline, ethanol, ARLA; kg for GLP, lenha, cavaco, pellet, casca de arroz; any for Outros); all other categories any unit. When only one is allowed it is preselected and locked.
- Category, sub-item, and unit are **locked on edit** (read-only text with the lock icon and "Não pode ser alterado depois de criado.", 5.2). Edit only changes Nome.
- Help under Nome: "Use o nome que você reconhece no dia a dia. Ex.: Ureia 46%." No limits invented.
- The form is exported to `components/shared/` as `ProductFormDialog`, so product comboboxes elsewhere can offer "Cadastrar produto" (movement form, purchases).

### Category table (pt-BR labels; stored value in parentheses)

| Categoria | Sub-item label | Units |
|---|---|---|
| Grãos (`grain`) | Cultura | kg |
| Sementes (`seed`) | Cultura | kg, un |
| Fertilizantes (`fertilizer`) | Tipo | kg, L, un |
| Corretivos de solo (`soil_amendment`) | Tipo | any |
| Defensivos agrícolas (`agrochemical`) | Tipo | any |
| Biológicos e inoculantes (`biological`) | Tipo | any |
| Rações e nutrição animal (`animal_feed`) | Tipo | any |
| Saúde animal (`veterinary`) | Tipo | any |
| Combustíveis (`fuel`) | Tipo | by sub-item |
| Lubrificantes (`lubricant`) | Tipo | any |
| Embalagens (`packaging`) | Tipo | any |
| Peças e manutenção (`parts`) | Tipo | any |
| EPI (`ppe`) | Tipo | any |
| Outros (`other`) | none | any |

Unit labels: `kilogram` "Quilo (kg)", `liter` "Litro (L)", `unit` "Unidade (un)". Sub-item labels: third column of `product-categories.md`.

## Actions

| Action | What it does |
|---|---|
| Cadastrar produto (Enter) | `POST /products` `{name, category, subcategory, unit}`. 201: toast "Produto cadastrado.", dialog closes, list refetches, new row highlighted 2 s. |
| Cadastrar e adicionar outro | same call; dialog stays, name cleared, category/sub-item/unit kept, focus on Nome. |
| Salvar (edit) | `PATCH /products/{id}` `{name}`. Toast "Produto salvo." |
| Excluir | `ConfirmDialog` level 1: "Excluir o produto {nome}?" / "Ele deixa de aparecer nas listas e nas novas operações. O histórico de movimentos continua." (**proposed copy**) / "Cancelar", "Excluir". `DELETE /products/{id}`. Toast "Produto excluído." |

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` `name`, `category`, `subcategory`, `unit` | under the field |
| 422 `name_in_use` | under Nome: "Já existe um produto com este nome." (text from the API) |
| 422 `product_has_stock` (remove) | toast: "O produto ainda tem saldo em estoque." and the row action "Ver saldo" is the next step; the confirm dialog closes |
| 409 `conflict` | `Alert` in the dialog with "Recarregar" |
| 403, 404 | toast with the message; list refetches on 404 |

## States

| State | Text |
|---|---|
| Loading | table skeleton, 8 rows; card skeletons on `base` |
| Empty, never had | `Empty` icon `Package`, "Nenhum produto ainda", "Cadastre os produtos que você guarda ou usa para controlar o estoque.", "Cadastrar produto" (only with `product:create`) |
| Empty, filtered | "Nada encontrado" / "Nenhum resultado para os filtros escolhidos." / "Limpar filtros" |
| Error | `ErrorState` with "Tentar de novo" |
| No permission | "Você não tem acesso a esta tela" |

## Responsive and accessibility

- 360 px: bottom `Drawer`, 48 px controls, units as 44 px radio rows, stacked actions with the primary first.
- The sub-item `Combobox` has 40+ options for crops: it is searchable, with `aria-label` "Cultura", and typing filters ("soj" finds Soja).
- Disabled sub-item filter says why: `aria-describedby` "Escolha uma categoria primeiro."
- Locked fields are text with `Lock` icon and `sr-only` "bloqueado".
- Table caption "Produtos".

## Acceptance criteria covered

No feature spec. Follows `crates/inventory/CLAUDE.md` (Product entity and usecases): name unique in the company; category, sub-item, and unit fixed after creation; unit limited by category or sub-item; remove blocked while any balance is not zero.

## Questions

Q20 (category catalog endpoint), Q21 (list order), Q22 (purge), A1 (button visibility).
