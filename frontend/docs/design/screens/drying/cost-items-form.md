# O que entra no custo da secagem

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/`, the home of each person. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/secagem/custo/o-que-entra` · **Layout:** App · **Users:** the cerealista's owner or manager (sets once, revisits when a bill changes) · **Permission to open:** owner or `drying_cost:read` (view); changing needs `drying_cost:update`; the picker of categories needs `category:read` · **Company kind:** grain merchant only

Rules: `backend/crates/drying/docs/drying-cost.md` (DryingCostItem, Usecases: cost items get / update, Errors), `backend/crates/finance/docs/categories-and-report.md` (Category). Feature: `docs/product/features/drying-cost.md` (D2, D6, D7; AC-1). Contract: `GET /drying/cost-items`, `PUT /drying/cost-items` (`drying_cost_items_get`, `drying_cost_items_update`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.3, 6.4, 6.5, 6.12, 8, 9; the list editor follows `quality items` (6.21) for the order buttons.

## Purpose

Say which expenses are the cost of drying and cleaning, and how much of each. The owner picks **expense categories** from `finance` (Lenha, Energia, Água, Salários da secagem, Manutenção…) and gives each a **percentage** from 1 to 100: Energia at 80% when part of the energy bill is not the dryer's; a dryer with its own meter can have its own category at 100%. The firewood is bought "em metro" (the metro estéreo), so its bills go in a category such as "Lenha"; the dryer staff's pay goes in a category such as "Salários da secagem", where the employees' payments can be recorded.

The list is saved **as a whole** (it replaces the old one) and its order is the order the report shows. It starts empty. An empty list is allowed: it clears the cost.

The page does not create categories: they are `finance`'s, in "Categorias". A missing one is created there, in another tab, without losing what is typed here.

## Layout

```
+------------------------------------------------------------------+
| Custo da secagem / O que entra no custo                          |
|                                                                  |
| O que entra no custo da secagem                                  |
| Escolha as categorias de despesa que são gasto de secar e limpar |
| e quanto de cada uma é do secador.                               |
|                                                                  |
| Categorias                                                       |
| 1  Lenha                              Percentual                 |
|                                       [ 100 ] %   [^] [v] [lixeira] |
| 2  Energia                            [  80 ] %   [^] [v] [lixeira] |
| 3  Água                               [ 100 ] %   [^] [v] [lixeira] |
| 4  Salários da secagem                [ 100 ] %   [^] [v] [lixeira] |
| [ + Adicionar categorias ]                                       |
| Use menos de 100% quando parte da conta não é do secador. Exemplo|
| 80% da energia.                                                  |
|                                                                  |
|                                  [ Cancelar ] [ Salvar ]         |
+------------------------------------------------------------------+
```

`max-w-2xl`. Each row is the position, the category's name (text), the percentage field with its "%" suffix, and the three icon buttons of 6.21 (`Subir`, `Descer`, `Remover`). Phone (360 px): each row is a block headed by the position and the category's name; the percentage field full width at 44 px; the three buttons in a row below at 44 px; "Adicionar categorias" full width; `FormActions` is a sticky bar with "Cancelar" and "Salvar".

"Adicionar categorias" opens a `Popover` (a bottom `Sheet` on phones, 6.12) titled "Adicionar categorias", with the hidden description "Marque as categorias de despesa que entram no custo da secagem.", a search "Buscar categoria", and a `Command` list of the **expense** categories (`GET /categories?kind=expense&per_page=100`) with a `Checkbox` each; a category already in the list is shown disabled with "Já está no custo". The footer has "Cancelar" and "Adicionar {n} categorias" ("Adicionar 1 categoria"; disabled while none is ticked). On "Adicionar" the ticked categories are appended at **100%**, in the order of the list, focus goes to the percentage of the first new row, and a polite status says "{n} categorias adicionadas." The popover ends with the line "Não achou a categoria? Cadastre em Categorias." (a link to `/financeiro/categorias` that opens in another tab, with the hidden text "abre em outra aba", for a member with `category:create`); a category created there appears the next time the list is opened (a "Atualizar" `link` button reads it again).

## Components

`PageHeader` with `Breadcrumb`, `FieldSet`, `PercentInput` (with whole numbers only, see Fields), `Button` (`outline`, `ghost` icons), `Popover` / `Sheet` with `Command` and `Checkbox`, `FormActions`, `ConfirmDialog` (`simple`), `LabeledValue`, `Alert`, `Empty`-like line, `Skeleton`, `Spinner`, `RequirePermission`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Percentual (each row) | `PercentInput` with the suffix "%", **whole numbers only** (the module keeps `share` as an integer): no decimals, no minus sign, `inputMode="numeric"`; hidden label "Percentual de {categoria}" | yes | 100 | "Informe um percentual entre 1 e 100." (empty, 0, above 100, or with decimals; also the API's message) | `items[].share` |
| (the category of each row) | not a field: it is chosen in "Adicionar categorias" and removed with the row's button | — | — | "Só categorias de despesa entram no custo da secagem." and "Esta categoria já está no custo." come from the API under that row | `items[].category_id` |

- **The list** has at most 50 rows: at 50, "Adicionar categorias" is disabled and the text beside it says "No máximo 50 categorias."
- **Order buttons** (`Subir`, `Descer`, `Remover`) work as in 6.21: icon buttons named "Subir a categoria Energia", "Descer a categoria Energia", "Remover a categoria Energia", with a `Tooltip` on desktop; the first cannot go up and the last cannot go down (disabled); removing sends focus to the next row, or to "Adicionar categorias" when it was the last; a polite status says "Energia movida para a posição 1 de 4." No confirmation to remove a row: it is quick to add again.
- **A category removed in `finance`** stays in the saved list with its name `null` and nothing to count. Its row reads "Categoria removida" in `text-muted-foreground` with `AlertCircle` in `text-warning` and the line "Ela foi removida no financeiro e não conta mais. Ao salvar, ela sai da lista."; its percentage is read-only. The form leaves it out of the `PUT`.
- **Empty list:** a line of `text-muted-foreground`: "Nenhuma categoria. Adicione as que entram no custo." The button "Salvar" works: see the confirmation.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the list in order, with the categories' names | `GET /drying/cost-items` (`drying_cost_items_get`) → `{ data: [{ category_id, category_name, share }] }` |
| Adicionar categorias | the popover above | `GET /categories?kind=expense&per_page=100` (`finance_category_list`; needs `category:read`) |
| Salvar (submit; Enter) | replaces the list; on 200: toast "Alterações salvas.", back to `/secagem/custo` | `PUT /drying/cost-items` with `{ items: [{ category_id, share }] }` in the order shown (`drying_cost_items_update`); removed categories are left out |
| Cancelar | back to `/secagem/custo`; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |

**Confirmation when the list is saved empty (`simple`):** title "Tirar tudo do custo da secagem?"; text "O custo da secagem passa a ser R$ 0,00 até você escolher categorias de novo."; buttons "Voltar" and "Salvar sem categorias". Success: toast "Alterações salvas."

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real title, then skeleton rows (3) |
| Submitting | "Salvando…" with `Spinner` on the button; the form disabled |
| 422 `invalid` on `items.<i>.share` | the API's message under that row's percentage: "Informe um percentual entre 1 e 100." |
| 422 `invalid` on `items.<i>.category_id` | under that row: "Só categorias de despesa entram no custo da secagem." or "Esta categoria já está no custo."; focus on the row's remove button |
| 422 `invalid` for more than 50 items | `Alert` destructive at the top with the API's message |
| 404 `not_found` (a category was removed meanwhile; no `field`) | `Alert` destructive at the top with the API's message and "Atualizar categorias", which reads the list and the categories again (section 9) |
| 409 `conflict` (two people saving the list at the same time) | toast with the API's message; the page reads the list again and the person saves again |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| The picker without permission (`category:read`) | the button "Adicionar categorias" is replaced by "Você não tem permissão para ver as categorias."; the rows already in the list can still be edited |
| Read-only (no `drying_cost:update`) | the list as `LabeledValue`s ("Lenha" · "100%"), an `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and only "Voltar" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Success | the toast above |

## Responsive

360 px as above. The popover is a bottom sheet with the search at the top and a footer with two buttons.

## Accessibility

- A `fieldset` with the legend "Categorias"; every percentage has a hidden label that names its row ("Percentual de Energia"); the icon buttons are named as above; the order and addition statuses are polite.
- The "%" suffix is part of the field's accessible name through the hidden label. The error of a row is tied to its field.
- The link that opens in another tab says so in its accessible name ("Categorias, abre em outra aba").

## Acceptance criteria covered

`docs/product/features/drying-cost.md`: **AC-1** (Lenha 100%, Energia 80%, Água 100%, and Salários da secagem 100% are saved in that order; a percentage outside 1 to 100: "Informe um percentual entre 1 e 100."; an income category: "Só categorias de despesa entram no custo da secagem."; a category twice: "Esta categoria já está no custo."), **AC-20** (`drying_cost:read`, `:update`), **AC-21** (the change is audited by the API).

## Open points

- Whether the picker should offer to create a category without leaving the page (a dialog like `screens/finance/categories.md`) is a smaller step than the link to another tab; the link keeps `drying` free of `finance`'s dialogs, and a category is created once.
- `PercentInput` takes up to 2 decimals for a tax rate (7.3); here the module's `share` is whole, so the field uses the "whole numbers" option of `PercentInput` (7.3, `decimals={0}`).
