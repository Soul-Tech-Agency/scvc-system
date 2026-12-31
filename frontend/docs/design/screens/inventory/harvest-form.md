# Cadastrar ou editar safra

**Routes:** `/estoque/safras/nova` (register) and `/estoque/safras/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the owner, the manager, and the office clerk · **Permission to open:** `harvest:create` (new), `harvest:read` (view), `harvest:update` (edit), `harvest:delete` (remove)

Rules: `backend/crates/inventory/docs/products-and-harvests.md` (Harvest entity and invariant, HarvestSeason, Harvests, Harvest usecases, Errors), `backend/crates/inventory/docs/product-categories.md` (Crop). Feature: `docs/product/features/fields.md` (F5, AC-5). Patterns: `design-system.md` 6.3, 6.5, 7.5, 8, 9.

## Purpose

Register a harvest: its crop, its type when the crop has more than one in a year, its period, and a name. Grain is stocked per harvest and supplies are costed per harvest, so a harvest has to exist before the first ticket or movement of that crop falls in it. The crop can not be changed afterwards; the name, the dates, and the type can.

Two harvests of the **same crop and the same type** can not overlap in time. Harvests of different crops can, and so can harvests of the same crop and different types ("Milho verão 2025/26" and "Milho safrinha 2026"): a farm plants corn more than once a year. Harvests without a type count as the same type among themselves, so the old rule holds for every harvest that has none.

## Layout

```
+------------------------------------------------------------------+
| Safras / Nova safra                                              |
|                                                                  |
| Nova safra                              [ Remover safra ] (edit) |
|                                                                  |
| Cultura                                                          |
| [ Milho                                               v ]        |
| Tipo da safra (opcional)                                         |
| ( ) Sem tipo  ( ) 1ª safra (verão)  (•) 2ª safra (safrinha)      |
| ( ) 3ª safra (inverno)                                           |
| Use quando a mesma cultura tem mais de uma safra no ano, como o  |
| milho.                                                           |
| Início                       Fim                                 |
| [ 01/01/2026 ] [cal]         [ 31/08/2026 ] [cal]                |
| Safras da mesma cultura e do mesmo tipo não podem se sobrepor.   |
| Culturas ou tipos diferentes podem.                              |
| Nome                                                             |
| [ Milho safrinha 2026_______________________ ]                   |
| Como a safra aparece nas listas e nos movimentos.                |
|                                                                  |
| A cultura não poderá ser alterada depois.                        |
|                                                                  |
|                          [ Cancelar ] [ Cadastrar safra ]        |
+------------------------------------------------------------------+
```

`max-w-2xl`. The form has 5 questions (crop, type, start, end, name), so it stays one page (6.20: a new record with 5 or fewer questions). "Início" and "Fim" share a row from 768 px. The four type options are one `RadioGroup` in a `fieldset`; from 768 px they sit in a row that wraps, below it they stack, 44 px high each. In edit mode the title is the harvest's name, "Cultura" is a `LabeledValue` with the line "A cultura não pode ser alterada.", the type, the name, and the dates are fields, and the helper "Mudar as datas não move o estoque que já está na safra." sits under them; "Remover safra" is an `outline` destructive button in the `PageHeader` actions (owner or `harvest:delete`).

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `FieldSet`, `RadioGroup`, `Input`, `DateInput`, a combobox for the crop (`CropCombobox`, local to the module, it searches the bundled list), `FormActions`, `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Spinner`, `LabeledValue`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Cultura | combobox, searchable (the 42 crops, in words, from `lib/product-categories.ts`) | none | yes | empty; autofocus (new) | "Escolha a cultura." | `crop` (the API's value, `soybean`) |
| Tipo da safra (opcional) | `RadioGroup` in a `FieldSet` with the legend "Tipo da safra (opcional)": "Sem tipo", "1ª safra (verão)", "2ª safra (safrinha)", "3ª safra (inverno)" | none | no | "Sem tipo" (new); the current type (edit) | none | `season` (`first`, `second`, `third`; "Sem tipo" sends nothing when registering and `null` when it clears a type in edit) |
| Início | `DateInput` | `dd/mm/aaaa` | yes | empty | "Informe a data de início." · "Data inválida. Use dd/mm/aaaa." | `starts_on` (`yyyy-MM-dd`) |
| Fim | `DateInput` | `dd/mm/aaaa` | yes | empty | "Informe a data final." · "Data inválida. Use dd/mm/aaaa." · "A data final não pode ser antes da inicial." | `ends_on` (`yyyy-MM-dd`) |
| Nome | text | none | yes | the suggestion below, put in while the clerk has not typed in the field | "Informe o nome." | `name` |

- **The name suggestion.** Without a type: "{cultura} {ano}/{ano seguinte}" ("Soja 2025/26") when the start and end years differ, "{cultura} {ano}" ("Milho 2025") when they are the same, as before. With a type, the type's word goes after the crop: "1ª safra" is "verão", "2ª safra" is "safrinha", "3ª safra" is "inverno" ("Milho verão 2025/26", "Milho safrinha 2026"). The crop's word is cut at the first " (". The suggestion follows the crop, the type, and the dates until the clerk types in "Nome"; clearing "Nome" brings it back.
- The crop combobox has the texts of the local pickers in `design-system.md` 6.12: placeholder "Escolha a cultura", search label "Buscar cultura", empty text "Nenhuma cultura encontrada.", count "1 cultura" / "42 culturas".
- The type is the same list for every crop (`HarvestSeason`); the screen does not restrict it to corn. The helper under the options is "Use quando a mesma cultura tem mais de uma safra no ano, como o milho." and is tied to the group by `aria-describedby`.
- The name must be unique in the company among the harvests not removed.
- A period that crosses another harvest of the same crop and the same type is refused by the API (`harvest_overlap`); its message goes under the dates, and both date fields are marked invalid (see the states). Changing the type in edit can also cause or clear an overlap: the API checks it on save.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the harvest | `GET /harvests/{id}` (`inventory_harvest_get`); 404 `not_found` also for a removed harvest |
| Cadastrar safra (submit; Enter) | on 201: toast "Safra cadastrada.", back to `/estoque/safras` | `POST /harvests` `{ name, crop, season?, starts_on, ends_on }` (`inventory_harvest_register`) → 201 with the harvest |
| Salvar (edit) | sends only the fields that changed; toast "Alterações salvas."; back to the list | `PATCH /harvests/{id}` `{ name?, season?, starts_on?, ends_on? }` (`inventory_harvest_update`); `season: null` clears the type; `crop` or any other field is a 400 `bad_request`. Changing the dates does not move stock already in the harvest |
| Remover safra (edit) | the `simple` confirmation of `harvests.md`; success toast "Safra removida." and back to the list | `DELETE /harvests/{id}` (`inventory_harvest_remove`) |
| Cancelar | back to `/estoque/safras`; with unsaved changes, asks "Descartar as alterações?" | none |

## The closing (edit, grain merchant only)

Read with `GET /harvest-closings?harvest_id={id}&per_page=1`, only by the owner or with `finance_report:read`.

| Situation | What the page shows |
|---|---|
| No closing in force | "Fechar safra" (`outline`, in the header) for the owner or `harvest_closing:create` with `finance_report:read`, to `/comercial/fechamentos-de-safra/novo?safra={id}` |
| A closing in force | `Alert` info "Safra fechada em {dd/MM/yyyy}", the badge "Parcial" when it is partial, the badge "Desatualizado" when it is outdated, "O fechamento guarda os números da safra nesse dia.", and "Ver o fechamento" |
| Closed and reopened before | "Esta safra já foi fechada e reaberta antes." with "Ver o histórico de fechamentos", and "Fechar safra" as above |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the fields |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `harvest_overlap` (register and update) | `FieldError` under the row of dates: the API's message, which names the harvest in the way ("O período se sobrepõe ao da safra {nome}, da mesma cultura e do mesmo tipo."); both dates `aria-invalid`; focus on "Início" |
| 422 `invalid` | the API's message under the field in `field` (`name`, `crop`, `season`, `starts_on`, `ends_on`) |
| 409 `harvest_name_in_use` (register and update; the 409 has no `field`) | under "Nome", with the focus on it: the API's message, "Já existe uma safra com este nome nesta companhia." |
| 409 `conflict` (two requests at the same time, or the harvest was changed at the same time) | `Alert` destructive at the top with the API's message and the button "Atualizar", which reads the harvest again |
| Not found (edit) | the not-found state (6.7), "Voltar para safras" |
| Read-only (edit without `harvest:update`) | `LabeledValue`s ("Tipo da safra": the type in words or "—"), `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and no buttons except "Voltar" and, for a member with `harvest:delete`, "Remover safra" in the header (removing is a separate permission, so a member who may remove but not edit still sees the button and the same confirmation) |
| Removal refused (`harvest_has_stock`) | inside the confirmation, as in `harvests.md` |
| No permission | `ForbiddenState` |
| Error loading | `Alert` destructive with "Tentar de novo" |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; the four type options stacked at 44 px; "Início" and "Fim" stacked; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side.

## Accessibility

- Every field has a visible label; the type is a `fieldset` with a legend and real radios; the two dates are in one `fieldset` with the legend "Período da safra" so the shared error is read with both; the overlap rule is in the helper text, tied by `aria-describedby`.
- `DateInput` fields accept typing and have a calendar button named "Escolher a data de início" and "Escolher a data final".
- After a refused overlap focus goes to "Início".
- When the name suggestion changes because the crop, the type, or the dates changed, a polite status says "Nome sugerido: {nome}." (only while the field is still the suggestion).

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-5** (a corn safra of the 1ª safra and another of the 2ª safra are kept although their periods cross; another 2ª safra of the same crop crossing one answers `harvest_overlap` with "…da mesma cultura e do mesmo tipo."; safras without a type keep the old rule among themselves), **AC-32** (an existing safra has no type and keeps its rule). Derived from the inventory rules: the name is unique among harvests not removed; the end is not before the start; the crop can not change; the type can be set or cleared at any time; changing the dates does not move stock already in the harvest.

## Open points

- The message of `harvest_overlap` names the harvest in the way, as a string (the error has no id), so the screen shows the text and no link. The `harvest_overlap` check also has the database's exclusion constraint behind it, whose failure arrives as a generic 409 `conflict`.
- `season` is added to the API by `inventory`'s task of the safra's type (slice 1 of the fields feature); this spec is built after it, with the types regenerated.
- The name suggestion with the type's word ("Milho safrinha 2026") follows the examples of the feature spec; it is only a suggestion and the clerk can type any name.
- A derived rule, confirmed by the user (Q139, 14.1; `fields.md`, Notes for the team): when safras of different types of the same crop contain the date of an inbound ticket, the ticket goes to the one that started last, and the clerk can choose another on the ticket. This form does not change that; the ticket specs show it.
- 6.20 lists this form with 4 questions; with the type it has 5 and stays one page. The count is revisited with Q109 as the other short forms are.
