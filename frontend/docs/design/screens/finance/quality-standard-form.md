# Definir ou editar o padrão de classificação de um produto

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/comercial/contratos`. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Routes:** `/comercial/padroes-de-classificacao/novo` (define the standard of a product that has none) and `/comercial/padroes-de-classificacao/{produto_id}` (edit; also the read-only view) · **Layout:** App · **Users:** the owner and the member the owner trusts with it · **Permission to open:** `quality_standard:update` (new and edit), `quality_standard:read` (view); choosing the product needs `product:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/quality-standards.md` (QualityStandard, QualityItem, Usecases, Routes), `docs/product/features/sale-contract-quality-standard.md` (AC-1, AC-3, AC-4, AC-8, AC-10). Patterns: `design-system.md` 6.3, 6.12, 6.20 (a page: the count is below 6), 6.21 (`QualityItemsField`), 8, 9.

## Purpose

Write the standard of one grain as a list of items in order, and save it. A product has one standard; there is no "create": saving the list **sets** it, replacing what was there, and saving an empty list removes it. The same list editor (6.21) is used on a sale contract, so the trader finds the same thing there.

It is a **one-page form**: a product and a list of items (a big block) count 5, so there are no steps (6.20).

## Layout

```
+------------------------------------------------------------------+
| Padrões de classificação / Soja                                  |
|                                                                  |
| Padrão de classificação de Soja                                  |
|                                                                  |
| (i) Mudar o padrão vale para os contratos de venda novos. Os     |
|     contratos que já existem mantêm os itens deles.              |
|                                                                  |
| Produto                                                          |
| [ Soja  Grãos · Soja · kg                                  v ]   |
|                                                                  |
| Itens do padrão                                                  |
| ...QualityItemsField (6.21)...                                   |
| [ + Adicionar item ] [ Adicionar do laudo ]                      |
|                                                                  |
|                         [ Cancelar ] [ Salvar padrão ]           |
+------------------------------------------------------------------+
```

`max-w-3xl`. The new page opens with "Produto" and an empty list ("Nenhum item. Adicione os itens do laudo que os contratos de venda exigem."), with the buttons "Adicionar do laudo" (the usual items, ticked and added together) and "Adicionar item" (a blank row). In edit mode the title is "Padrão de classificação de {produto}", "Produto" is a `LabeledValue` with the line "O produto não muda.", and the `Alert` above shows. A button "Remover o padrão" (`outline`, destructive) sits in the `PageHeader` actions and opens the confirmation of `quality-standards.md`.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `ProductCombobox` (limited to grain), `QualityItemsField` (6.21, with its "Adicionar do laudo"), `Alert`, `FormActions`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `LabeledValue` (edit and read-only mode).

## Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Produto (new only) | `ProductCombobox` limited to grain (6.12), first line of each option "Grãos · Soja · kg" | yes | empty; autofocus | "Escolha o produto." · "Este produto já tem padrão." with the link "Abrir o padrão" (when the list of standards has it) · from the API: `product_not_grain` ("A lousa e os contratos são só para produtos da categoria Grão." says the module; the picker already limits to grain) | `product_id`, in the path |
| Itens do padrão | `QualityItemsField` (6.21): up to 50 rows | at least one, to save; an empty list on an existing standard removes it, which the screen does through "Remover o padrão" and not by saving an empty list | the current items (edit); none (new) | "Adicione pelo menos um item." · the messages of 6.21 per row | `items[]` (`name`, `limit: { kind, value, unit, allowed, text }`), the whole list in order |

A product that already has a standard cannot be "defined" again from the new page: it would replace the existing one without the person seeing it, so the page refuses it before sending, with the message and the link above.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the standard | `GET /quality-standards/{product_id}` (`finance_quality_standard_get`); a product without one answers 404 `not_found` |
| Open the page (new) | reads the standards to tell which products already have one | `GET /quality-standards?per_page=100` |
| Salvar padrão (submit; Enter outside the text fields; pending "Salvando…") | on 200: toast "Padrão salvo.", back to the list | `PATCH /quality-standards/{product_id}` `{ items }` (`finance_quality_standard_update`), the whole list in order |
| Remover o padrão (edit) | the confirmation of `quality-standards.md`; success: toast "Padrão removido." and back to the list | `PATCH /quality-standards/{product_id}` `{ items: [] }` |
| Cancelar | back to the list; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then a skeleton for the product and three skeleton rows |
| Submitting | "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`items`, or a row's field), and the row is focused |
| 422 `product_not_grain` | under "Produto": the API's message |
| 404 `not_found` (edit) | the not-found state (6.7), "Voltar para padrões" |
| 409 `conflict` | `Alert` destructive at the top with the API's message and "Atualizar" |
| Read-only (edit with only `quality_standard:read`) | the product and the items as text (6.21's read-only form), `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and only "Voltar" |
| A picker without permission | "Você não tem permissão para ver os produtos."; the submit stays disabled with an `Alert` (info) |
| No permission | `ForbiddenState` |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Responsive

360 px: one column; each item is a block with its fields stacked and its three buttons at 44 px (6.21); `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; the product picker opens as a bottom sheet (6.12).

## Accessibility

- Every field has a visible label. The list is a group named "Itens do padrão"; each row's inputs have hidden labels that name the row ("Nome do item 2", "Limite do item 2"); the move and remove buttons name their item (6.21).
- After a failed submit, focus goes to the first invalid control. After "Adicionar item", focus goes to the new row's name.

## Acceptance criteria covered

From `docs/product/features/sale-contract-quality-standard.md`:

| AC | Where |
|---|---|
| AC-1 (the soybean standard with Umidade máximo 14,00 %, Matérias estranhas e impurezas máximo 0,00 %, Ardidos e avariados (total) máximo 8,00 %, Insetos vivos não, and Tipo de produto Declarado Intacta, kept in that order) | the list editor: the three kinds of limit and the order buttons |
| AC-4 (a change in the standard leaves existing contracts as they are) | the `Alert` above the form |
| AC-8 (an item without a name, a name past 200 characters, a text past 10.000, a repeated name, a maximum below 0, a percentage above 100, more than 2 decimals, a text item without text, or more than 50 items is `invalid`; a product outside grain is `product_not_grain`) | the messages of 6.21 and the limit of 50 |
| AC-10 (read and update need their permissions) | the read-only mode and `ForbiddenState` |

## Open points

- The usual items of a laudo are one tap away in "Adicionar do laudo" (Q116, decided; 6.21), and a name can still be typed freely. "Declarado Intacta (soja)" from the user's list is read as the item "Tipo de produto" with the text "Declarado Intacta", as the laudo of soy and AC-1 have it; the product owner confirms.
