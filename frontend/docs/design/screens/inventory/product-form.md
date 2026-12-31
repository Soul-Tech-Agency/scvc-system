# Cadastrar ou editar produto

**Routes:** `/estoque/produtos/novo` (register) and `/estoque/produtos/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the office clerk and the owner · **Permission to open:** `product:create` (new), `product:read` (view), `product:update` (edit), `product:delete` (remove)

Rules: `backend/crates/inventory/docs/products-and-harvests.md` (Product entity and invariants, ProductCategory, MeasurementUnit, Product usecases), `backend/crates/inventory/docs/product-categories.md`. Patterns: `design-system.md` 6.3, 6.5, 6.12, 8, 9.

## Purpose

Register a product with the fewest choices that identify it: its category, its type inside the category, its unit, and a name. The category, the type, and the unit **cannot be changed after the product exists** (stock and costs are kept in that unit), so the form asks for them first and says so; only the name and, for a seed in kg, the weight of its package can be edited later.

A clerk registers many products in a row (the opening stock), so the form offers "Salvar e cadastrar outro", which keeps the category.

## Layout

```
+------------------------------------------------------------------+
| Produtos / Novo produto                                          |
|                                                                  |
| Novo produto                          [ Remover produto ] (edit) |
|                                                                  |
| Categoria                                                        |
| [ Combustíveis                                        v ]        |
| Tipo                                                             |
| [ Diesel S10                                          v ]        |
| Unidade                                                          |
| Litro (L). O combustível define a unidade.                       |
| Quilos por embalagem (saco ou big bag) (opcional)   (seed in kg) |
| [ 20            ] kg                                             |
| Nome                                                             |
| [ Diesel S10________________________________ ]                   |
| Como o produto aparece nas listas e nos movimentos.              |
|                                                                  |
| Categoria, tipo e unidade não poderão ser alterados depois.      |
|                                                                  |
|     [ Cancelar ] [ Salvar e cadastrar outro ] [ Cadastrar produto ] |
+------------------------------------------------------------------+
```

`max-w-2xl`. In edit mode the title is the product's name; "Categoria", "Tipo", and "Unidade" are `LabeledValue`s (no inputs), a line under them says "Categoria, tipo e unidade não podem ser alterados." and only "Nome" and, for a seed in kg, "Quilos por embalagem" under it are fields; "Remover produto" is an `outline` destructive button in the `PageHeader` actions (owner or `product:delete`); the third footer button does not exist.

Why the name comes last: the category and the type suggest the name ("Diesel S10"), so the clerk usually only confirms it.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, a combobox (`Popover` + `Command`) for the category and another for the type (`CategoryCombobox`, `SubcategoryCombobox`, local to the module, they search the bundled table), `RadioGroup` (unit), `QuantityInput` (the weight of the package), `FormActions`, `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Spinner`, `LabeledValue` (edit and read-only mode), `Quantity` (read-only mode).

## The categories

The 14 categories, as the API stores them, their words, and the units each allows. The sub-items of each category, with their words and (for fuel) their unit, are the tables of `backend/crates/inventory/docs/product-categories.md`; the app bundles them in `src/lib/product-categories.ts` (Q16). A code that is not in the bundle is shown as its code and can not be chosen.

| `category` | Categoria | Label of the type field | Allowed units |
|---|---|---|---|
| `grain` | Grãos | Cultura | kg |
| `seed` | Sementes | Cultura | kg or un |
| `fertilizer` | Fertilizantes | Tipo | any |
| `soil_amendment` | Corretivos de solo | Tipo | any |
| `agrochemical` | Defensivos agrícolas | Tipo | any |
| `biological` | Biológicos e inoculantes | Tipo | any |
| `animal_feed` | Rações e nutrição animal | Tipo | any |
| `veterinary` | Saúde animal | Tipo | any |
| `fuel` | Combustíveis | Combustível | the sub-item's: L for diesel, gasoline, ethanol, aviation gasoline, ARLA 32; kg for GLP, lenha, cavaco, pellet, casca de arroz; any for Outros |
| `lubricant` | Lubrificantes | Tipo | any |
| `packaging` | Embalagens | Tipo | any |
| `parts` | Peças e manutenção | Tipo | any |
| `ppe` | EPI | Tipo | any |
| `other` | Outros | none: the field is not shown | any |

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Categoria | combobox, searchable | none | yes | empty; autofocus (new) | "Escolha a categoria." | `category` |
| Tipo (label by category: "Cultura", "Combustível", or "Tipo") | combobox, searchable; disabled until a category is chosen; absent for Outros | none | yes, except Outros | empty | "Escolha o tipo." · "Escolha a cultura." · "Escolha o combustível." | `subcategory` (omitted for Outros) |
| Unidade | by what the category and the type allow: one allowed, a fixed line of text, selected ("Quilograma (kg). Grãos são sempre em quilos." · "Litro (L). O combustível define a unidade."); several allowed, a `RadioGroup` with "Quilograma (kg)", "Litro (L)", and "Unidade (un)" (only the allowed ones) | none | yes | the only allowed unit; no default when there are several (the choice can not be changed later) | "Escolha a unidade." | `unit` (`kilogram`, `liter`, `unit`) |
| Quilos por embalagem (saco ou big bag) (opcional); only for Sementes in kg | `QuantityInput`, kg | up to 3 decimals | no | empty | "Informe um peso maior que zero, ou deixe em branco." · "Use até 3 casas decimais." | `package_grams` (whole grams, or `null`) |
| Nome | text | none | yes | the suggestion: the type's word up to the first " (" ("Soja", "Diesel S10", "UAN"), put in while the clerk has not typed in the field; none for Outros | "Informe o nome." | `name` |

- The placeholders, search labels, empty texts, and counts of the category and type comboboxes are in the table of local pickers in `design-system.md` 6.12 (for example "Escolha a categoria", "Buscar categoria", "Nenhuma categoria encontrada."). The type field takes the word of its label: "Tipo", "Cultura", or "Combustível".
- Changing the category or the type after the unit was chosen clears the unit if the new combination does not allow it, and puts a suggested name only if the clerk did not type one.
- "Quilos por embalagem" appears only while the category is Sementes and the unit is kg. Its helper is "Por enquanto só fica guardado: a compra e o estoque continuam em quilos." until the purchase is typed by the package, and then "Serve para digitar a compra em embalagens. O estoque continua em quilos."; on edit it adds "Mudar este peso não altera saldos, compras nem recebimentos já salvos.". While it is hidden nothing of it is sent. A seed registered before the field existed shows it empty, and nothing asks for it.
- For Grãos, a line under the unit says "O estoque de grãos também aparece em sacas (sc) de 60 kg." so the clerk knows the saca view exists.
- The name must be unique in the company (the API refuses a duplicate).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the product | `GET /products/{id}` (`inventory_product_get`); 404 `not_found` also for a removed product |
| Cadastrar produto (submit; Enter) | on 201: toast "Produto cadastrado.", back to `/estoque/produtos` | `POST /products` `{ name, category, subcategory?, unit, package_grams? }` (`inventory_product_register`; `subcategory` absent only for `other`, `unit` is `kilogram`, `liter`, or `unit`, `package_grams` absent when empty or hidden) → 201 with the product |
| Salvar e cadastrar outro (new only) | saves, toast "Produto cadastrado.", clears the form but the category, focus on "Tipo" | `POST /products` |
| Salvar (edit) | sends only what changed; toast "Alterações salvas."; back to the list | `PATCH /products/{id}` `{ name?, package_grams? }` (`inventory_product_update`; a missing field keeps its value and `package_grams: null`, sent when the field is emptied, clears the weight; `category`, `subcategory`, and `unit` answer 400 `bad_request`; a change that changes nothing writes nothing) |
| Remover produto (edit) | the `simple` confirmation of `products.md`; success toast "Produto removido." and back to the list | `DELETE /products/{id}` (`inventory_product_remove`) |
| Cancelar | back to `/estoque/produtos`; with unsaved changes, asks "Descartar as alterações?" | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the values and the name |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`category`, `subcategory`, `unit`, `package_grams`, `name`: for example a sub-item of another category, or a unit the category does not allow); a field not in the form goes to an `Alert` at the top |
| 409 `product_name_in_use` (register and update; the 409 has no `field`) | under "Nome", with the focus on it: the API's message, "Já existe um produto com este nome nesta companhia." |
| 409 `conflict` (two requests at the same time, or the product was changed at the same time) | `Alert` destructive at the top with the API's message and the button "Atualizar", which reads the product again |
| Not found (edit) | the not-found state (6.7), "Voltar para produtos" |
| Read-only (edit without `product:update`) | all fields as `LabeledValue`s ("Quilos por embalagem" of a seed in kg under "Nome": "20 kg" or "—"), `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and no buttons except "Voltar" and, for a member with `product:delete`, "Remover produto" in the header: removing is a separate permission, so a member who may remove but not rename still sees the button (and the same confirmation) |
| Removal refused (a balance is not zero) | inside the confirmation, as in `products.md` |
| No permission | `ForbiddenState` |
| Error loading | `Alert` destructive with "Tentar de novo" |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; the unit radios are 44 px rows; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; "Salvar e cadastrar outro" moves to an `outline` button under the title. The combobox lists open as a bottom `Sheet` with the search at the top (6.12), which matters for the 42 crops.

## Accessibility

- Every field has a visible label; the unit group is a `fieldset` with the legend "Unidade" and its error is read with the group. A fixed unit is plain text inside the same `fieldset`, so it is read as part of the form.
- The comboboxes are `combobox` with a listbox, arrow keys, and type-ahead; the disabled "Tipo" has its reason in text ("Escolha a categoria primeiro.").
- When the choice of the category or the unit shows or hides "Quilos por embalagem", a polite status says "Campos da embalagem mostrados" or "Campos da embalagem ocultos". The field follows the unit radios in the tab order, and its unit is in the label.
- The permanence of the category, type, and unit is stated in text before submit (the line above the buttons), not only after.
- After "Salvar e cadastrar outro" focus lands on "Tipo" and a polite status says "Produto cadastrado. Formulário limpo, categoria mantida."

## Acceptance criteria covered

AC-42 and AC-45 of [farm-input-receipt](../../../../../docs/product/features/farm-input-receipt.md) (the weight of a seed's package). The rest has no feature spec; derived: the name is unique in the company; every category but Outros carries a sub-item; the unit must be one the category or sub-item allows; category, sub-item, and unit can not change; only the name and the weight of the package are updated.

## Open points

- The table of categories, sub-items, allowed units, and the 42 crops is bundled with the app in `src/lib/product-categories.ts`, shared with `ProductCombobox` and not part of `features/inventory` (Q16, decided in `design-system.md` 14.1); the API has no route for it and is the authority on what it accepts.
- Whether "Outros" under a category (for example "Outros fertilizantes") needs a free description is not in the docs; the name does that job.
