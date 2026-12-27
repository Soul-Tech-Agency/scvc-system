# Cadastrar ou editar talhão

**Routes:** `/lavoura/talhoes/novo` (register) and `/lavoura/talhoes/{id}` (edit, with the talhão's plantios; also the read-only view) · **Layout:** App · **Users:** the farm manager, the owner, the office clerk · **Permission to open:** owner or `field:create` (new), `field:read` (view), `field:update` (edit); removing needs `field:delete`; the plantios need `field:create`, `field:update`, `field:delete` · **Company kind:** farm only

Rules: `backend/crates/farming/docs/fields-and-plantings.md` (Field, Planting, Area, Usecases, Errors). Feature: `docs/product/features/fields.md` (slice 1: AC-1 to AC-3, AC-6 to AC-9). Contract: `/fields` and `/plantings` (`farming_field_register`, `farming_field_get`, `farming_field_update`, `farming_field_remove`, `farming_planting_list`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.3, 6.5, 6.12, 7.2, 8, 9.

## Purpose

Register a talhão: its name, its area, and, when the farm has more than one fazenda, its propriedade. Three questions, so it is one page (6.20). The edit page is the same form plus a second section, **Plantios do talhão**: in which safras this talhão is planted, with the area planted in each. A talhão has no cost or yield of its own: they are per plantio, so the plantio is the door to them (`planting.md`).

The area is typed in the unit the person thinks in (hectare, alqueire paulista, or alqueire mineiro) and the screen says at once what it means in the three. It is kept in hectares (as square meters) whichever unit was typed.

## Layout

New talhão (desktop):

```
+------------------------------------------------------------------+
| Talhões / Novo talhão                                            |
|                                                                  |
| Novo talhão                                                      |
|                                                                  |
| Propriedade (opcional)                                           |
| [ Sem propriedade                                          v ]   |
| Só use se a fazenda tem mais de uma propriedade.                 |
| Nome                                                             |
| [ Talhão A______________________________ ]                       |
| Como o talhão aparece nas listas. Exemplo: Talhão A.             |
| Área                                                             |
| [ 100,00 ] [ alq. paulista v ]                                   |
| = 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro          |
|                                                                  |
|        [ Cancelar ] [ Salvar e cadastrar outro ] [ Cadastrar talhão ] |
+------------------------------------------------------------------+
```

Edit (desktop), `max-w-3xl`:

```
+------------------------------------------------------------------------------+
| Talhões / Talhão A                                         [ Remover talhão ]|
|                                                                              |
| Talhão A                                                                     |
|                                                                              |
| Dados do talhão                                                              |
|   Propriedade   [ Paraúna v ]                                                |
|   Nome          [ Talhão A_________ ]                                        |
|   Área          [ 100 ] [ alq. paulista v ]                                  |
|                 = 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro      |
|   Mudar a área do talhão não muda a área plantada dos plantios que ele já tem. |
|                                             [ Cancelar ] [ Salvar ]          |
|------------------------------------------------------------------------------|
| Plantios do talhão                                  [ + Adicionar plantio ]  |
| O que este talhão tem em cada safra. Os custos e a colheita são de cada      |
| plantio.                                                                     |
| +--------------------------------------------------------------------------+ |
| | Safra                    Área plantada            Plantio em  Cultivar [..] | |
| |--------------------------------------------------------------------------| |
| | Milho safrinha 2026            242,00 ha          —           —        [..] | |
| | Milho · 2ª safra (safrinha)    100,00 alq. paulista · 50,00 alq. mineiro  | |
| | Soja 2025/26                   242,00 ha          20/09/2025  BMX Desafio [..] | |
| | Soja                           100,00 alq. paulista · 50,00 alq. mineiro  | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

The two sections follow the Settings template (3.5): each has its own `h2`; the first has its own "Salvar", the second applies at once through its dialog. The sections are separated by a `Separator`, not by cards.

Phone (360 px): one column; the fields full width at 44 px; the area value and its unit side by side (the value takes the free width, the unit select 9 rem); the echo line wraps. `FormActions` is a sticky bottom bar with "Cancelar" and the primary button; "Salvar e cadastrar outro" is an `outline` button at the end of the content, full width at 44 px. The plantios are list items: the safra as the link, the crop and the type below, then "242,00 ha" with "100,00 alq. paulista · 50,00 alq. mineiro" under it, "Plantio em 20/09/2025 · BMX Desafio" last, and the actions button at the top right. "Adicionar plantio" is full width under the section's title.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, `PropertySelect` (a `Select` over the propriedades, local to `features/farming`), `AreaInput` (see "The area field"), `FormActions`, `Separator`, `DataTable`-less `Table` for the plantios (a talhão has a handful of plantios: no pager), `Badge`, `Area`, `DropdownMenu`, `Dialog` (`PlantingDialog`, `planting-dialog.md`, and the propriedade's, `properties.md`), `ConfirmDialog` (`simple`), `LabeledValue`, `Alert`, `Empty`, `Skeleton`, `Spinner`, `RequirePermission`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Propriedade (opcional) | `PropertySelect`: the first option "Sem propriedade", then the propriedades by name (`GET /properties?per_page=100`), and, last, "Cadastrar propriedade" (only with `field:create`; opens the propriedade's dialog on this page and selects the new one when it is saved). Helper "Só use se a fazenda tem mais de uma propriedade." | no | "Sem propriedade", or the URL's `propriedade` (the list passes the one it is filtered by); the current one (edit) | none | `property_id` (`null` for none) |
| Nome | `Input`, text, autofocus (new), max 200 characters, `autocomplete="off"`; helper "Como o talhão aparece nas listas. Exemplo: Talhão A." | yes | empty; the current name (edit) | "Informe o nome do talhão." · "O nome deve ter no máximo 200 caracteres." · from the API: `field_name_in_use` | `name` |
| Área | `AreaInput`: a decimal value and a unit `Select` (see below) | yes | empty, unit "alq. paulista" (new); the stored area in "alq. paulista" when it is a whole number of hundredths of an alqueire, else in "ha", no trailing zeros (edit; see the area field) | "Informe a área do talhão." · "A área deve ser maior que zero." · "Use até 4 casas decimais em hectares." · "Use até 2 casas decimais em alqueires." · "Área grande demais. Confira o número." | `area_m2` (integer, square meters) |

- The name is unique among the talhões not removed **of the same propriedade** (or, with none, among those without one), without regard to case: "talhão a" is the same name as "Talhão A". "Talhão A" can exist in Paraúna and in Santa Rita. The check is the API's (409 `field_name_in_use`, no `field`); its message goes under "Nome", with the focus on it.
- The label of the area field's unit control is "Unidade da área" (hidden label; the visible text is the unit).

### The area field (`AreaInput` and `Area`)

The farm thinks in alqueires and the system keeps hectares, so one component takes any of the three and shows all three. It lives in `components/shared` because the plantio, the application, and later the finance forms use it. Its behavior is written once, in **7.13** (the three units and their size, the input that opens in alq. paulista, the echo line, the stored area opened for editing, the display `Area`, and the messages); this form adds only:

- **The default unit is alq. paulista** (decided by the user, Q150: the team talks in alqueires; the system keeps hectares and the echo line shows all three units). The same default holds in every `AreaInput` of the app (the plantio, the application's areas).
- **The echo line shows the effect of a unit change at once** ("100" in alq. paulista becomes "100" in ha: 100,00 ha).
- 100 alqueires paulistas, 242 ha, and 50 alqueires mineiros are the same 2.420.000 m² (AC-1).
- The message of the empty field is this form's: "Informe a área do talhão." (other screens say "Informe a área.").

### Plantios do talhão (edit only)

A table of the talhão's plantios from `GET /plantings?field_id={id}` (`farming_planting_list`), newest safra first (the API's order), no pager (`per_page=100`).

| Column | Content | Alignment | API field |
|---|---|---|---|
| Safra | `harvest_name` as a link to `/lavoura/plantios/{id}`; below it, in `text-muted-foreground`, the crop in words and the type when the safra has one ("Milho · 2ª safra (safrinha)"). A `harvest_name` that came `null` reads "Safra removida" with no link | left | `harvest_name`, `crop`, `season` |
| Área plantada | `Area` (`stacked`) | right, `tabular-nums` | `planted_area_m2` |
| Plantio em | the date, "—" when none | right, `tabular-nums` | `planted_on` |
| Cultivar | the text, "—" when none | left | `cultivar` |
| (Ações) | `MoreHorizontal` menu named "Ações do plantio {safra}" | right | — |

Row actions: **Ver custos e colheita** (always; goes to `/lavoura/plantios/{id}`), **Editar plantio** (owner or `field:update`; opens `PlantingDialog`), **Ver histórico** (owner or `change_record:read`; `/auditoria/alteracoes?entidade=planting&registro={id}`), and, after a `Separator`, **Remover plantio** (owner or `field:delete`; the confirmation in `planting-dialog.md`).

The section's button **Adicionar plantio** (`outline`, `Plus`; owner or `field:create`) opens `PlantingDialog` with this talhão chosen. Empty: a line of `text-muted-foreground`, "Este talhão ainda não está em nenhuma safra.", with the same button as a `link`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the talhão and its plantios | `GET /fields/{id}` (`farming_field_get`) and `GET /plantings?field_id={id}&per_page=100`; 404 `not_found` is the not-found state (also for a removed talhão) |
| Cadastrar talhão (submit; Enter) | on 201: toast "Talhão cadastrado.", back to `/lavoura/talhoes` | `POST /fields` `{ name, area_m2, property_id? }` (`farming_field_register`) → 201 with the talhão |
| Salvar e cadastrar outro | registers, shows the toast, **keeps the propriedade and the unit**, clears the name and the area, and puts focus on "Nome" | `POST /fields` |
| Salvar (edit) | sends only the fields that changed; toast "Alterações salvas."; the page reads the talhão again and stays | `PATCH /fields/{id}` `{ name?, area_m2?, property_id? }` (`farming_field_update`); `property_id: null` clears the propriedade; an unknown field is a 400 `bad_request`. The plantios keep their planted area |
| Remover talhão (edit, `field:delete`) | the confirmation of `fields.md`; success toast "Talhão removido." and back to the list | `DELETE /fields/{id}` (`farming_field_remove`) |
| Adicionar plantio, Editar plantio, Remover plantio | `planting-dialog.md` | `POST /plantings`, `PATCH /plantings/{id}`, `DELETE /plantings/{id}` |
| Cancelar | back to `/lavoura/talhoes`; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the fields and 3 skeleton rows for the plantios |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 409 `field_name_in_use` | `FieldError` under "Nome", focus on it: the API's message, "Já existe um talhão com este nome nesta propriedade." |
| 422 `invalid` | the API's message under the field in `field` (`name`, `area_m2` under "Área", `property_id` under "Propriedade"); a field not in the form goes to an `Alert` at the top |
| 404 `not_found` on save, with no `field` (the propriedade was removed meanwhile) | `Alert` destructive at the top with the API's message and "Atualizar propriedades", which reads the list again and clears the choice (section 9) |
| 409 `conflict` | toast with the API's message; in edit, `Alert` destructive at the top with the API's message and "Atualizar", which reads the talhão again |
| Not found (edit) | the not-found state (6.7), "Voltar para talhões" |
| Read-only (edit without `field:update`) | `LabeledValue`s (the area as `Area` `full`), `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", the plantios table without buttons except "Ver custos e colheita", and the removal in the header for a member with `field:delete` |
| No propriedade registered | the field "Propriedade" shows only "Sem propriedade" and "Cadastrar propriedade" (if allowed) |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| No permission | `ForbiddenState` |
| Not available (grain merchant) | `NotAvailableState` |
| Success | the toasts above |

## Responsive

As described under Layout. The unit select is at least 44 px high on phones and its list opens under the field. The plantios table becomes list items below 768 px. The `PlantingDialog` is full width with a stacked footer (6.4).

## Accessibility

- Every field has a visible label; the area's unit `Select` has the hidden label "Unidade da área"; the echo line, the helper under "Nome", and the helper under "Propriedade" are tied to their controls by `aria-describedby`.
- The echo line is a polite live text ("= 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro"), limited to once a second; it never replaces the field's error.
- The plantios table has a visually hidden `caption` "Plantios do talhão {nome}", `th scope="col"`, and an actions column with the hidden header "Ações".
- After "Salvar e cadastrar outro" focus lands on "Nome" and a polite status says "Talhão cadastrado. Formulário limpo."
- A change of the unit is announced politely ("Unidade da área: alqueire paulista. Agora são 242,00 ha.") so a screen reader user hears the meaning change.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-1** (100 alqueires paulistas, 242 ha, or 50 alqueires mineiros keep the same 2.420.000 m²; the echo and the lists say "242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro"), **AC-2** (area of zero or below: "A área deve ser maior que zero." (7.13), the screen's text where the AC still says "Informe a área do talhão."; name empty, with a control character, or past 200 characters: "O nome deve ter no máximo 200 caracteres."), **AC-3** (409 `field_name_in_use` under the name; the same name in another propriedade or with none is accepted), **AC-6** and **AC-7** (the plantios section adds a plantio per safra; one per safra), **AC-8** (the helper says the plantios keep their area), **AC-9** (a removed talhão leaves the lists), **AC-29** (`field:*`).

## Open points

- The unit chosen is not remembered between forms (the browser keeps only the draft of step forms and the active company, `frontend/CLAUDE.md`). The default is "alq. paulista" for everyone (decided); a company setting for the default unit does not exist in the module and is not needed.
- The name rule "unique within the propriedade" means that moving a talhão to another propriedade can answer 409 `field_name_in_use` on save; the message is the same and goes under "Nome".
- `GET /properties` for the select is read with `per_page=100`; a farm with more than 100 propriedades is out of scope.
