# Resíduo da limpeza

**Route:** `/estoque/residuo-da-limpeza` (API: `/residue-settings`) · **Layout:** App · **Users:** the owner (chooses); the office clerk or manager with `product:read` (reads) · **Permission to open:** owner or `product:read` · **Changing:** the owner only, in person · **Company kind:** grain merchant only

Rules: `backend/crates/inventory/docs/products-and-harvests.md` (Residue settings). Feature: `docs/product/features/inventory-reality.md` (AC-16 to AC-23a). Design: ADR 0046 D7.1. Patterns: `design-system.md` 6.3, 6.7, 6.12, 8.

## Purpose

For each grain product (Milho, Soja), say which existing product receives the residue of the cleaning (quirera). The page creates no product and moves no stock. Changing a choice leaves the old balance in the old product.

## Menu and page registration

- `src/lib/navigation.ts`, `NAV_ITEMS`: group `inventory` (Estoque), after "Produtos": label "Resíduo da limpeza", this route, icon `Recycle`, `kinds: ["grain_merchant"]`, `requires: "product:read"`. Update the list expected in `navigation.test.ts`.
- `src/app/(app)/estoque/residuo-da-limpeza/page.tsx`: wrapped in `KindGate` with `href` of the route, so a farm gets `NotAvailableState` and no API call is made.
- Screen: `src/features/inventory`.

## Layout

```
+------------------------------------------------------------------+
| Resíduo da limpeza                                               |
| Escolha o produto que recebe o resíduo da limpeza (quirera) de   |
| cada grão. O resíduo é o desconto de impureza inteiro e fica no  |
| estoque da companhia, mesmo quando o grão é de um parceiro.      |
| Escolha um produto só para o resíduo e não troque no meio da     |
| safra. Trocar o produto não move estoque: o saldo antigo         |
| continua no produto anterior.                                    |
|                                                                  |
| (i) O resíduo ainda não entra no estoque. A escolha fica         |
|     guardada para quando começar.                                |
|                                                                  |
| Na lista só aparecem produtos medidos em quilos que não são grão.|
|                                                                  |
| Produto do resíduo de Milho                                      |
| [ Resíduo de Milho                              v ] (x)          |
|                                                                  |
| Produto do resíduo de Soja                                       |
| [ Escolha o produto                             v ]              |
| Sem produto, o resíduo deste grão não é lançado.                 |
|                                                                  |
|                                        [ Cancelar ]  [ Salvar ]  |
+------------------------------------------------------------------+
```

One column, form width, one field per grain in the API's order (by name). Phone (360 px): fields full width, pickers `h-11` opening as a bottom `Sheet`; `FormActions` sticky at the bottom once something changed (`stickyWhenDirty`, `system/bottom-bar.md`).

The description names what the residue is and where it goes, not that it is being recorded, so it stays true before and after recording is switched on. While it is off, everyone who opens the page also sees, under the header, an `Alert` (info, `role="status"`): "O resíduo ainda não entra no estoque. A escolha fica guardada para quando começar." It is behind `RESIDUE_POSTING_ACTIVE` (`src/features/inventory/lib/residue-posting.ts`), `false` until the release that turns on `RESIDUE_ACTIVE` in `weighing`: both change together.

Above the owner's fields, one line in `muted-foreground` says what the pickers offer: "Na lista só aparecem produtos medidos em quilos que não são grão."

## Components

`PageHeader` (with the description), `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `ProductCombobox`, `FormActions`, `LabeledValue`, `Alert`, `Empty`, `Skeleton`, `Button`, `ConfirmDialog`, `ForbiddenState`, `NotAvailableState`.

## Fields

One per row of `GET /residue-settings` → `data[]`: `{ grain_product_id, grain_product_name, residue_product_id, residue_product_name }`.

| Label | Type | Required | Default | Helper | API field |
|---|---|---|---|---|---|
| Produto do resíduo de {grain_product_name} | `ProductCombobox` with `excludeCategories={['grain']}` and `unit="kilogram"`; clear button "Limpar produto do resíduo de {grão}" | no (empty = no residue for this grain), so the label ends with "(opcional)" (6.3) | the saved product, shown by `residue_product_name` | while empty: "Sem produto, o resíduo deste grão não é lançado." | `residue_product_id` (`null` when empty) |

**Options:** the company's products that are not removed, are measured in kg, and are not of the category Grãos (any other category). The same product may serve two grains. Picker states and texts are those of 6.12, including "Cadastrar produto" with `product:create`, which opens in another tab so the choices not saved yet stay.

**A chosen product removed or not in kg:** this does not happen to a saved choice. The API refuses to remove or purge a product while it is a residue product (the products list links here from that refusal, `products.md`), and a product's unit never changes. It can only happen between choosing and saving (see the errors below). Removing a grain product clears its choice and drops its field.

## Actions

| Action | What it does | Call |
|---|---|---|
| Salvar (owner) | disabled while nothing changed; sends only the changed rows, all or nothing | `PUT /residue-settings` with `[{ grain_product_id, residue_product_id, expected_residue_product_id }]` |
| Cancelar (owner) | with changes, `ConfirmDialog` "Descartar as alterações?" (6.3); then `/estoque/produtos` | none |
| A link, the menu, the browser's Back or another company (owner) | with changes, the same question first (`useLeaveGuard`); "Continuar editando" keeps what was chosen. While it is saving, "Sair antes de terminar de salvar?" (6.3), which closes by itself once it is saved | none |

`expected_residue_product_id` is the value the form was loaded with (`null` when empty). A background refetch must not replace it, or the fields being edited. No confirmation on save: the choice can be changed back and no stock moves.

## States and texts

| State | What the user sees |
|---|---|
| Loading | real header; 2 skeleton fields |
| Load error | `Alert` destructive with the API's message and "Tentar de novo" |
| Empty (no grain product) | `Empty`, icon `Package`, title "Nenhum produto de grão", text "Cadastre um produto de grão, como Milho ou Soja, para escolher o produto do resíduo dele.", button "Cadastrar produto" (only with `product:create`, to `/estoque/produtos/novo`); no `FormActions` |
| Read-only (not the owner) | `Alert` info "Você pode ver estes dados, mas não pode alterá-los. Só o dono da companhia pode alterar."; each grain as a `LabeledValue` "Produto do resíduo de {grão}" with the product's name, or "Nenhum: o resíduo deste grão não é lançado."; one outline button "Voltar" (to `/estoque/produtos`) |
| Saving | `fieldset` disabled; button "Salvando…" with `Spinner` |
| Saved | toast "Produto do resíduo salvo."; the form takes the values of the response and is clean again |
| No permission to open | `ForbiddenState` |
| Farm | `NotAvailableState` |

### Errors on save

The choices stay in the form in every case. `index` is the position of the row in the array sent.

| API answer | What the user sees |
|---|---|
| 409 `conflict` (someone else changed it, or a product changed at the same time) | `Alert` destructive above the fields: "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente." (the API's) and "Atualizar", which reads again and replaces the choices with the saved ones |
| 404 `not_found` with `index` (a product was removed) | the same `Alert` with "Registro não encontrado." and "Atualizar" |
| 404 `not_found` without `index` (not a grain merchant) | `NotAvailableState` |
| 422 `product_not_in_kilograms` | under the row's field: "O produto do resíduo precisa ser medido em quilos." |
| 422 `invalid`, `field` = `residue_product_id` | under the row's field, the API's message ("O produto do resíduo não pode ser um produto de grão." / "…não pode ser o próprio grão." / "…precisa ser desta companhia.") |
| 422 `invalid`, any other field ("Só produtos de grão têm produto do resíduo da limpeza.", "Este grão aparece mais de uma vez.", "Envie de 1 a 100 grãos por vez.") | the same `Alert` with the API's message and "Atualizar" |
| 403 `forbidden` | toast "Você não tem permissão para esta ação."; permissions are refreshed and the page becomes read-only |
| 400, 500 | toast with the API's message |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo." |

A field error takes focus.

## The report below the form

What the residue did in a period ("Movimento do resíduo"), for the owner or who has both `movement:read` and `stock_balance:read`: [residue-report.md](residue-report.md). It isn't drawn while the company has no grain product, and is read again after a save.

## Delta: the ticket page (`screens/weighing/ticket.md`)

After "Resíduo não lançado: …" (both `no_residue_product` and `residue_product_unavailable`), a `TextLink` "Abrir Resíduo da limpeza" to this route, shown with owner or `product:read`.

## Responsive, keyboard, accessibility, dark theme

- 360 px as above, no horizontal scroll; long product names truncate in the trigger, full name in `title`.
- Tab order: each picker and its clear button, then Cancelar, Salvar. The pickers follow 6.12 (arrows, Enter, Esc; result count announced). Enter on a closed picker opens it and does not submit.
- Each picker is named by its visible label, so two grains never sound alike; the helper and the error are linked by `aria-describedby`; an invalid field has `aria-invalid`.
- The conflict `Alert` has `role="alert"`; the saved toast is announced politely. After "Atualizar", focus goes to the page heading.
- Dark theme: semantic tokens only (`background`, `foreground`, `muted-foreground`, `destructive`, `border`); no color of its own. Errors have an icon and text, not color alone.

## Acceptance checks

1. A cerealista shows "Resíduo da limpeza" under Estoque; a farm does not, and its direct address shows "not available" with no call to `/residue-settings`.
2. A member without `product:read` has no menu item and gets `ForbiddenState`.
3. A member with `product:read`, owner excluded, sees the saved choices as text, with no picker and no Salvar.
4. The owner sees one field per grain product; the options hold no grain product, no removed one, and none measured in L or un.
5. Saving one changed grain sends only that row, with the loaded value as `expected_residue_product_id`, and shows "Produto do resíduo salvo.".
6. Clearing a field sends `residue_product_id: null`; the helper "Sem produto…" appears.
7. Changing a choice changes no balance and creates no movement or product.
8. With the setting changed elsewhere, Salvar shows the conflict `Alert`; "Atualizar" shows the saved value.
9. Each row of "Errors on save" shows its text in its place and keeps the choices.
10. No grain product: the empty state.
11. Keyboard only: choose, clear, and save. At 360 px and in the dark theme: everything readable, axe with no violation.
12. The ticket's "Resíduo não lançado" sentences link to this page.
