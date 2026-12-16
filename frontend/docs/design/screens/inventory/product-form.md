# Cadastrar ou editar produto

**Routes:** `/estoque/produtos/novo` (register) and `/estoque/produtos/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the office clerk and the owner · **Permission to open:** `product:create` (new), `product:read` (view), `product:update` (edit), `product:delete` (remove)

Rules: `backend/crates/inventory/docs/products-and-harvests.md` (Product entity and invariants, ProductCategory, MeasurementUnit, Product usecases), `backend/crates/inventory/docs/product-categories.md`. Patterns: `design-system.md` 6.3, 6.5, 6.12, 8, 9.

## Purpose

Register a product with the fewest choices that identify it: its category, its type inside the category, its unit, and a name. The category, the type, and the unit **cannot be changed after the product exists** (stock and costs are kept in that unit), so the form asks for them first and says so; only the name can be edited later. One exception (#144): a product in "un" can switch between whole and "aceita decimais" until it has its first movement.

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
| Nome                                                             |
| [ Diesel S10________________________________ ]                   |
| Como o produto aparece nas listas e nos movimentos.              |
|                                                                  |
| Categoria, tipo e unidade não poderão ser alterados depois.      |
|                                                                  |
|     [ Cancelar ] [ Salvar e cadastrar outro ] [ Cadastrar produto ] |
+------------------------------------------------------------------+
```

`max-w-2xl`. In edit mode the title is the product's name; "Categoria", "Tipo", and "Unidade" are `LabeledValue`s (no inputs), a line under them says "Categoria, tipo e unidade não podem ser alterados." and only "Nome" is a field (exception for "un" without movements and the locked state: see Fields, "The unit of a product with movements"); "Remover produto" is an `outline` destructive button in the `PageHeader` actions (owner or `product:delete`); the third footer button does not exist.

Why the name comes last: the category and the type suggest the name ("Diesel S10"), so the clerk usually only confirms it.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, a combobox (`Popover` + `Command`) for the category and another for the type (`CategoryCombobox`, `SubcategoryCombobox`, local to the module, they search the bundled table), `RadioGroup` (unit), `FormActions`, `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Spinner`, `LabeledValue` (edit and read-only mode).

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
| Unidade | by what the category and the type allow: one allowed, a fixed line of text, selected ("Quilograma (kg). Grãos são sempre em quilos." · "Litro (L). O combustível define a unidade."); several allowed, a `RadioGroup` with "Quilograma (kg)", "Litro (L)", "Unidade (un)", and "Unidade (aceita decimais)" (only the allowed ones; the last two when units are allowed, #144) | none | yes | the only allowed unit; no default when there are several (the choice of kg or L can not be changed later; whole or decimal can, until the product has a movement: see "The unit of a product with movements") | "Escolha a unidade." | `unit` (`kilogram`, `liter`, `unit`, and the fractional unit, whose API name waits for Q-0 (frac)) |
| Nome | text | none | yes | the suggestion: the type's word up to the first " (" ("Soja", "Diesel S10", "UAN"), put in while the clerk has not typed in the field; none for Outros | "Informe o nome." | `name` |

- The placeholders, search labels, empty texts, and counts of the category and type comboboxes are in the table of local pickers in `design-system.md` 6.12 (for example "Escolha a categoria", "Buscar categoria", "Nenhuma categoria encontrada."). The type field takes the word of its label: "Tipo", "Cultura", or "Combustível".
- Changing the category or the type after the unit was chosen clears the unit if the new combination does not allow it, and puts a suggested name only if the clerk did not type one.
- For Grãos, a line under the unit says "O estoque de grãos também aparece em sacas (sc) de 60 kg." so the clerk knows the saca view exists.
- The name must be unique in the company (the API refuses a duplicate).
- **Unit options for "un" (#144).** Under the two radios a helper in `text-muted-foreground` explains the difference in one line each, shown under the option it describes: under "Unidade (un)": "Só números inteiros, como 12 peças." (U-2); under "Unidade (aceita decimais)": "Aceita frações, como 4,57 sacos de semente. Até 3 casas decimais." (U-3). Both options are shown as "un" everywhere else in the system (7.2). The "sc" of grain is never offered here.
- **The unit of a product with movements (AC-4).** The two "un" options are not the same as changing kg or L: whole and decimal can still be changed in edit mode **while the product has no movement line**.
  - Edit mode, product in "un" or "Unidade (aceita decimais)" with no movement: "Unidade" is the same `RadioGroup` with the two options and the current one selected, and "Salvar" sends the new unit with the name. The line "Categoria, tipo e unidade não podem ser alterados." becomes "Categoria e tipo não podem ser alterados. A unidade pode mudar entre inteira e com decimais até o primeiro movimento." (U-4).
  - Edit mode, product with movements: "Unidade" is a `LabeledValue` ("Unidade (aceita decimais)" or "Unidade (un)") with an `Alert` info under it, `Lock` icon, the text "O produto já tem movimentos: a unidade não muda mais. Para passar a aceitar decimais, crie um produto novo e migre o saldo." (U-1, proposed; the same text as the API's `product_unit_locked`). The `Alert` is for the whole-number product only; a fractional product with movements has the `LabeledValue` and the line "A unidade não muda mais porque o produto já tem movimentos." (U-5). The link "Criar produto novo" (`link`, opens `/estoque/produtos/novo`) is in the `Alert` for a member with `product:create`; the migration of the balance is S3 and is not designed here.
  - kg and L products, and grain: unchanged, always `LabeledValue`.
  - **How the screen knows there are movements:** the product's answer has no such flag today. Proposed: the API adds a read-only flag (name per Q-0 (frac) and the Architect) so the screen can show the locked state at once; without it, the radios are shown and the 409 `product_unit_locked` is handled as below. Question Q-D1.
  - `409 product_unit_locked` on "Salvar" (a movement appeared after the page opened, or no flag): the radio goes back to the saved value, the locked `Alert` above appears, and the focus moves to it; nothing is saved, not even the name (the request is one).
  - Read-only (no `product:update`): `LabeledValue` only, no `Alert` (the person can not change it anyway).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the product | `GET /products/{id}` (`inventory_product_get`); 404 `not_found` also for a removed product |
| Cadastrar produto (submit; Enter) | on 201: toast "Produto cadastrado.", back to `/estoque/produtos` | `POST /products` `{ name, category, subcategory?, unit }` (`inventory_product_register`; `subcategory` absent only for `other`, `unit` is `kilogram`, `liter`, or `unit`) → 201 with the product |
| Salvar e cadastrar outro (new only) | saves, toast "Produto cadastrado.", clears the form but the category, focus on "Tipo" | `POST /products` |
| Salvar (edit) | sends the name, and the unit only when the person changed it between the two "un" options (#144); toast "Alterações salvas."; back to the list | `PATCH /products/{id}` `{ name }` or `{ name, unit }` (`inventory_product_update`; today `UpdateProductBody` has only `name` and a `unit` answers 400 `bad_request`: the `unit` field and `product_unit_locked` are new and wait for the API's form, Q-0 (frac); `category` and `subcategory` stay refused; a change that changes nothing writes nothing) |
| Remover produto (edit) | the `simple` confirmation of `products.md`; success toast "Produto removido." and back to the list | `DELETE /products/{id}` (`inventory_product_remove`) |
| Cancelar | back to `/estoque/produtos`; with unsaved changes, asks "Descartar as alterações?" | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the values and the name |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`category`, `subcategory`, `unit`, `name`: for example a sub-item of another category, or a unit the category does not allow); a field not in the form goes to an `Alert` at the top |
| 409 `product_name_in_use` (register and update; the 409 has no `field`) | under "Nome", with the focus on it: the API's message, "Já existe um produto com este nome nesta companhia." |
| 409 `product_unit_locked` (edit, unit changed) | the locked `Alert` of "The unit of a product with movements"; the API's message is the text U-1 |
| 409 `conflict` (two requests at the same time, or the product was changed at the same time) | `Alert` destructive at the top with the API's message and the button "Atualizar", which reads the product again |
| Not found (edit) | the not-found state (6.7), "Voltar para produtos" |
| Read-only (edit without `product:update`) | all fields as `LabeledValue`s, `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and no buttons except "Voltar" and, for a member with `product:delete`, "Remover produto" in the header: removing is a separate permission, so a member who may remove but not rename still sees the button (and the same confirmation) |
| Removal refused (a balance is not zero) | inside the confirmation, as in `products.md` |
| No permission | `ForbiddenState` |
| Error loading | `Alert` destructive with "Tentar de novo" |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; the unit radios are 44 px rows; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; "Salvar e cadastrar outro" moves to an `outline` button under the title. The combobox lists open as a bottom `Sheet` with the search at the top (6.12), which matters for the 42 crops.

## Accessibility

- Every field has a visible label; the unit group is a `fieldset` with the legend "Unidade" and its error is read with the group. A fixed unit is plain text inside the same `fieldset`, so it is read as part of the form.
- The comboboxes are `combobox` with a listbox, arrow keys, and type-ahead; the disabled "Tipo" has its reason in text ("Escolha a categoria primeiro.").
- The permanence of the category, type, and unit is stated in text before submit (the line above the buttons), not only after. For a new product with "un" allowed the line adds: "Depois do primeiro movimento, a unidade (inteira ou com decimais) não muda mais." (U-6).
- The locked `Alert` is `role="status"` text with an icon, not color alone; the helper lines under the "un" options are tied to their radio with `aria-describedby`.
- After "Salvar e cadastrar outro" focus lands on "Tipo" and a polite status says "Produto cadastrado. Formulário limpo, categoria mantida."

## Acceptance criteria covered

#144 (`docs/product/features/fractional-unit-quantities.md`): AC-2 (the unit list offers "un" and "Unidade (aceita decimais)") and AC-4 (the locked unit and its text). Otherwise none. Derived: the name is unique in the company; every category but Outros carries a sub-item; the unit must be one the category or sub-item allows; category, sub-item, and unit can not change; only the name is updated.

## Open points

- Q-D1 (#144): how the screen learns that a product has movements (a flag on the product, or only the 409). Contradiction 4 of the spec (the unit's lock loosens for whole and decimal) still waits for the user's confirmation.
- The table of categories, sub-items, allowed units, and the 42 crops is bundled with the app in `src/lib/product-categories.ts`, shared with `ProductCombobox` and not part of `features/inventory` (Q16, decided in `design-system.md` 14.1); the API has no route for it and is the authority on what it accepts.
- Whether "Outros" under a category (for example "Outros fertilizantes") needs a free description is not in the docs; the name does that job.
