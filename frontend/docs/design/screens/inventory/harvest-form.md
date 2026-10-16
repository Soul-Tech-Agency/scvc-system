# Cadastrar ou editar safra

**Routes:** `/estoque/safras/nova` (register) and `/estoque/safras/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the owner, the manager, and the office clerk · **Permission to open:** `harvest:create` (new), `harvest:read` (view), `harvest:update` (edit), `harvest:delete` (remove)

Rules: `backend/crates/inventory/docs/products-and-harvests.md` (Harvest entity and invariant, Harvests, Harvest usecases), `backend/crates/inventory/docs/product-categories.md` (Crop). Patterns: `design-system.md` 6.3, 6.5, 7.5, 8, 9.

## Purpose

Register a harvest: its crop, its period, and a name. Grain is stocked per harvest and supplies are costed per harvest, so a harvest has to exist before the first ticket or movement of that crop falls in it. The crop can not be changed afterwards; the name and the dates can.

Two harvests of the same crop can not overlap in time; harvests of different crops can.

## Layout

```
+------------------------------------------------------------------+
| Safras / Nova safra                                              |
|                                                                  |
| Nova safra                              [ Remover safra ] (edit) |
|                                                                  |
| Cultura                                                          |
| [ Soja                                                v ]        |
| Início                       Fim                                 |
| [ 01/09/2025 ] [cal]         [ 30/04/2026 ] [cal]                |
| Safras da mesma cultura não podem se sobrepor. Culturas          |
| diferentes podem.                                                |
| Nome                                                             |
| [ Soja 2025/26______________________________ ]                   |
| Como a safra aparece nas listas e nos movimentos.                |
|                                                                  |
| A cultura não poderá ser alterada depois.                        |
|                                                                  |
|                          [ Cancelar ] [ Cadastrar safra ]        |
+------------------------------------------------------------------+
```

`max-w-2xl`. "Início" and "Fim" share a row from 768 px. In edit mode the title is the harvest's name, "Cultura" is a `LabeledValue` with the line "A cultura não pode ser alterada.", the name and the dates are fields, and the helper "Mudar as datas não move o estoque que já está na safra." sits under them; "Remover safra" is an `outline` destructive button in the `PageHeader` actions (owner or `harvest:delete`).

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, `DateInput`, a combobox for the crop (`CropCombobox`, local to the module, it searches the bundled list), `FormActions`, `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Spinner`, `LabeledValue`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Cultura | combobox, searchable (the 42 crops, in words, from `lib/product-categories.ts`) | none | yes | empty; autofocus (new) | "Escolha a cultura." | `crop` (the API's value, `soybean`) |
| Início | `DateInput` | `dd/mm/aaaa` | yes | empty | "Informe a data de início." · "Data inválida. Use dd/mm/aaaa." | `starts_on` (`yyyy-MM-dd`) |
| Fim | `DateInput` | `dd/mm/aaaa` | yes | empty | "Informe a data final." · "Data inválida. Use dd/mm/aaaa." · "A data final não pode ser antes da inicial." | `ends_on` (`yyyy-MM-dd`) |
| Nome | text | none | yes | the suggestion "{cultura} {ano}/{ano seguinte}" ("Soja 2025/26") when the start and end years differ, "{cultura} {ano}" ("Milho 2025") when they are the same, put in while the clerk has not typed in the field; the crop's word is cut at the first " (" | "Informe o nome." | `name` |

- The crop combobox has the texts of the local pickers in `design-system.md` 6.12: placeholder "Escolha a cultura", search label "Buscar cultura", empty text "Nenhuma cultura encontrada.", count "1 cultura" / "42 culturas".
- The name must be unique in the company among the harvests not removed.
- A period that crosses another harvest of the same crop is refused by the API (`harvest_overlap`); its message goes under the dates, and both date fields are marked invalid (see the states).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the harvest | `GET /harvests/{id}` (`inventory_harvest_get`); 404 `not_found` also for a removed harvest |
| Cadastrar safra (submit; Enter) | on 201: toast "Safra cadastrada.", back to `/estoque/safras` | `POST /harvests` `{ name, crop, starts_on, ends_on }` (`inventory_harvest_register`) → 201 with the harvest |
| Salvar (edit) | sends only the fields that changed; toast "Alterações salvas."; back to the list | `PATCH /harvests/{id}` `{ name?, starts_on?, ends_on? }` (`inventory_harvest_update`); `crop` or any other field is a 400 `bad_request`. Changing the dates does not move stock already in the harvest |
| Remover safra (edit) | the `simple` confirmation of `harvests.md`; success toast "Safra removida." and back to the list | `DELETE /harvests/{id}` (`inventory_harvest_remove`) |
| Cancelar | back to `/estoque/safras`; with unsaved changes, asks "Descartar as alterações?" | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the fields |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `harvest_overlap` (register and update) | `FieldError` under the row of dates: the API's message, which names the harvest in the way ("O período se sobrepõe ao da safra {nome}, da mesma cultura."); both dates `aria-invalid`; focus on "Início" |
| 422 `invalid` | the API's message under the field in `field` (`name`, `crop`, `starts_on`, `ends_on`) |
| 409 `harvest_name_in_use` (register and update; the 409 has no `field`) | under "Nome", with the focus on it: the API's message, "Já existe uma safra com este nome nesta companhia." |
| 409 `conflict` (two requests at the same time, or the harvest was changed at the same time) | `Alert` destructive at the top with the API's message and the button "Atualizar", which reads the harvest again |
| Not found (edit) | the not-found state (6.7), "Voltar para safras" |
| Read-only (edit without `harvest:update`) | `LabeledValue`s, `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and no buttons except "Voltar" and, for a member with `harvest:delete`, "Remover safra" in the header (removing is a separate permission, so a member who may remove but not edit still sees the button and the same confirmation) |
| Removal refused (`harvest_has_stock`) | inside the confirmation, as in `harvests.md` |
| No permission | `ForbiddenState` |
| Error loading | `Alert` destructive with "Tentar de novo" |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; "Início" and "Fim" stacked; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side.

## Accessibility

- Every field has a visible label; the two dates are in one `fieldset` with the legend "Período da safra" so the shared error is read with both; the overlap rule is in the helper text, tied by `aria-describedby`.
- `DateInput` fields accept typing and have a calendar button named "Escolher a data de início" and "Escolher a data final".
- After a refused overlap focus goes to "Início".

## Acceptance criteria covered

None (no feature spec). Derived: the name is unique among harvests not removed; the end is not before the start; harvests of the same crop never overlap (`harvest_overlap`); the crop can not change; changing the dates does not move stock already in the harvest.

## Open points

- The message of `harvest_overlap` names the harvest in the way, as a string (the error has no id), so the screen shows the text and no link. The `harvest_overlap` check also has the database's exclusion constraint behind it, whose failure arrives as a generic 409 `conflict`.
