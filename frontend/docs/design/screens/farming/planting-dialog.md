# Adicionar, editar e remover plantio (diálogos)

**Route:** none (dialogs opened from the talhão's page `/lavoura/talhoes/{id}`, from the safra's comparison `/lavoura/comparacao`, and from the plantio's page `/lavoura/plantios/{id}`) · **Layout:** App · **Users:** the farm manager and the owner · **Permission to open:** owner or `field:create` (add), `field:update` (edit), `field:delete` (remove) · **Company kind:** farm only

Rules: `backend/crates/farming/docs/fields-and-plantings.md` (Planting, Planting usecases, Errors). Feature: `docs/product/features/fields.md` (F5, AC-6 to AC-9). Contract: `/plantings` (`farming_planting_register`, `_update`, `_remove`). Patterns: `design-system.md` 6.4, 6.5, 6.12, 7.5, 8, 9. The area field is 7.13.

## Purpose

A plantio is a talhão in a safra: "Talhão A em Soja 2025/26". It gives the crop (and its type) from the safra, and holds the area really planted, the planting date, and the cultivar. Applications, colheitas, and expenses point to it, so a talhão's costs and yield are always per safra.

One crop per talhão per safra: a talhão split between two crops is registered as two talhões. A talhão in two safras of different crops or types (Soja 2025/26, then Milho safrinha 2026) has two plantios.

The dialog is short on purpose: at most four fields, because one of "Safra" and "Talhão" is always already known from where it was opened.

## Layout

Opened from the talhão's page (the talhão is known):

```
+--------------------------------------------------------------+
| Adicionar plantio                                       [x]  |
| Talhão A · Paraúna · 242,00 ha                               |
|                                                              |
| Safra                                                        |
| [ Escolha a safra                                       v ]  |
| Área plantada                                                |
| [ 100 ] [ alq. paulista v ]                                  |
| = 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro      |
| Começa com a área do talhão. Diminua se plantou só uma parte.|
| Data do plantio (opcional)                                   |
| [ __/__/____ ] [cal]                                         |
| Cultivar (opcional)                                          |
| [ Exemplo: Brasmax Desafio ]                                 |
|                                                              |
|                             [ Cancelar ] [ Adicionar plantio ]|
+--------------------------------------------------------------+
```

Opened from the comparison of a safra (the safra is known): the description line names the safra ("Soja 2025/26 · 01/09/2025 a 30/04/2026") and the first field is "Talhão" (`FieldCombobox`) instead of "Safra". Opened from a plantio's page to edit: no "Safra" and no "Talhão"; the description line names both ("Talhão A em Soja 2025/26") and the fields are the area, the date, and the cultivar.

`sm:max-w-lg` (a dialog with a form). Phone: full width, footer stacked with the confirm on top (6.4).

## Components

`Dialog`, `FieldGroup`, `Field`, `HarvestSelect` (6.12), `FieldCombobox` (a combobox over the talhões, local to `features/farming`: `GET /fields?search=`, each option the name and below it the propriedade and the area), `AreaInput`, `DateInput`, `Input`, `LabeledValue`, `Alert`, `ConfirmDialog` (`simple`, the removal), `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Safra | `HarvestSelect` of any crop (needs `harvest:read`). The safras the talhão already has are shown disabled with the second line "Já tem plantio" (known from the talhão's plantios). A safra's option also shows its type | yes (add, from a talhão) | the safra in progress when there is exactly one, else the one that started last | "Escolha a safra." · from the API: `planting_exists` | `harvest_id` |
| Talhão | `FieldCombobox` (needs `field:read`) | yes (add, from a safra) | empty; autofocus | "Escolha o talhão." · from the API: `planting_exists`, `field_removed` | `field_id` |
| Área plantada | `AreaInput` | yes | the talhão's area (add); the plantio's (edit); in "alq. paulista", or in "ha" when the area is not a whole number of hundredths of an alqueire (7.13). While the talhão is not chosen yet, empty, with the unit "alq. paulista" | "Informe a área plantada." · "A área deve ser maior que zero." · "A área plantada não pode passar da área do talhão." (also the API's message) · the decimal messages of `field-form.md` | `planted_area_m2` |
| Data do plantio (opcional) | `DateInput` | no | empty; the current date (edit) | "Data inválida. Use dd/mm/aaaa." | `planted_on` (`yyyy-MM-dd`) |
| Cultivar (opcional) | `Input`, text, max 200 characters, `autocomplete="off"`, placeholder "Exemplo: Brasmax Desafio" | no | empty; the current text (edit) | "Use no máximo 200 caracteres." | `cultivar` |

- **The planted area starts as the talhão's and follows it** until the person types in the field: choosing another talhão (from the comparison) refills it. Its limit is the talhão's area; the comparison is on the screen, the API has the last word (`invalid` on `planted_area_m2`).
- **Crop and type come from the safra** and are not typed. After "Safra" is chosen, a line under it says "Soja" or "Milho · 2ª safra (safrinha)" (`text-muted-foreground`).
- **Each crop has its own safra.** When adding, the description says "Cada cultura tem a própria safra. Para duas culturas no mesmo talhão, adicione um plantio em cada safra." (a proposal).
- **More than the talhão's area at the same time** (FAZ-01, 2026-12-29): when the talhão's plantios whose safras share a day add up, with this one, to more than its area, an `Alert` warning (`role="status"`) under "Área plantada" says "As culturas deste talhão somam {200,00 alq. paulista} no mesmo período, mais que a área dele ({100,00 alq. paulista}). Se uma vem depois da outra, pode salvar." (a proposal). It never blocks: one crop may follow the other. The plantios come from `GET /plantings?field_id=`; without `field:read`, or if they cannot be read, there is no warning. A plantio above the talhão's area by itself keeps its error.
- **In edit** only the area, the date, and the cultivar change; the talhão and the safra cannot (`PATCH` with either answers 400 `bad_request`). The description line says so: "O talhão e a safra não podem ser trocados. Para isso, remova o plantio e adicione outro."
- Changing the talhão's own area later does not change a plantio's planted area, nor the figures computed from it (AC-8).

## Actions

| Action | What it does | Call |
|---|---|---|
| Adicionar plantio (`field:create`) | on 201: the dialog closes, toast "Plantio adicionado.", and the page that opened it reads again (the talhão's plantios, or the comparison) | `POST /plantings` `{ field_id, harvest_id, planted_area_m2?, planted_on?, cultivar? }` (`farming_planting_register`) → 201 with the plantio (`field_name`, `property_name`, `harvest_name`, `crop`, `season`, `starts_on`, `ends_on`) |
| Salvar (edit, `field:update`) | on 200: closes, toast "Alterações salvas." and the page reads again | `PATCH /plantings/{id}` with only the fields that changed (`farming_planting_update`) |
| Remover plantio (`field:delete`) | the confirmation below; on success the toast "Plantio removido." and the page that opened it reads again (from the plantio's own page, goes to the talhão's page) | `DELETE /plantings/{id}` (`farming_planting_remove`) |
| Cancelar, Esc, the close button | closes with no question (what was typed is short) | none |

**Remover confirmation (`simple`):** title "Remover o plantio de {talhão} em {safra}?"; text "Ele sai das listas e dos relatórios. Só é possível se ele nunca teve aplicação nem colheita e não tem despesa. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". If the API refuses with 422 `planting_in_use`, its message ("O plantio já tem aplicações, colheitas ou despesas e não pode ser removido.") shows in an `Alert` inside the dialog, which stays open, with two lines and the link "Ver o plantio" (to `/lavoura/plantios/{id}`, hidden when the dialog was opened there): "Se ele já teve aplicação ou colheita, não pode mais ser removido: as canceladas e as removidas também contam, porque continuam no histórico." and "Se ele só tem despesas, pode ser removido depois que o talhão for tirado de cada uma, na edição da conta ou do lançamento." Canceling an application or removing a colheita never frees the plantio, and neither can be undone, so the dialog never suggests it. A 404 `not_found` (already removed) closes the dialog and reads the page again.

## States and texts

| State | What the user sees |
|---|---|
| Loading (the talhão or the safra of the preset) | a `Skeleton` in the description line; the form is usable once the area is known, or once its first reading failed (the API still checks the limit) |
| The talhão's area read again with the dialog open | nothing changes: the dialog stays open with what was typed |
| Submitting | "Adicionando…" or "Salvando…" on the button; the form disabled |
| 409 `planting_exists` | `FieldError` under the field that is not known (the "Safra" from a talhão, the "Talhão" from a safra): the API's message, "O talhão já tem plantio nesta safra." |
| 422 `invalid` | the API's message under the field in `field`; a field not in the form goes to an `Alert` in the dialog |
| 422 `field_removed` | `Alert` destructive inside the dialog with the API's message, "Este talhão foi removido." |
| 404 `not_found` with no `field` (the safra or the talhão was removed meanwhile) | `Alert` destructive inside the dialog with the API's message and "Atualizar listas" (section 9) |
| 409 `conflict` (edit: changed at the same time) | `Alert` in the dialog with the API's message and "Atualizar", which reads the plantio again |
| A picker without permission | "Você não tem permissão para ver as safras." / "…os talhões."; the confirm button stays disabled with an `Alert` info |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| No permission | the buttons that open the dialog are not drawn |
| Success | the toasts above |

## Responsive

Full width on phones with a stacked footer; the area value and its unit side by side; the safra and talhão pickers open as bottom sheets (6.12).

## Accessibility

- The dialog has the title ("Adicionar plantio", "Editar plantio"), a description line that names the talhão or the safra, and focus on the first control; it returns to the button that opened it (or to the row's menu button).
- Disabled safras say "Já tem plantio" in text, not only by being gray.
- The echo line of the area is tied to the field by `aria-describedby`.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-6** (Talhão A with Soja 2025/26 and Milho safrinha 2026: both plantios, the crop and type from the safra, the area starting as the talhão's and lower when typed; higher: "A área plantada não pode passar da área do talhão."), **AC-7** (a second plantio of the talhão in the safra: "O talhão já tem plantio nesta safra."), **AC-8** (the plantio keeps its area when the talhão's changes), **AC-9** (removing a plantio with applications, colheitas, or expenses: `planting_in_use`; a removed talhão takes no new plantio: `field_removed`).

## Open points

- Adding the plantios of one safra to many talhões at once ("Plantei a safra nestes 18 talhões") would save the manager 17 repetitions at the start of each safra. The API has only the single `POST /plantings`; a bulk dialog would send them one after the other and report the ones that failed. The user decided it is a later step: it goes to the backlog and is not designed here.
- Whether `GET /plantings` includes the plantios of a removed talhão (they take no new application or colheita) is not documented; the pickers that list plantios rely on `field_removed` for them.
