# Propriedades

**Route:** `/lavoura/propriedades` · **Layout:** App · **Users:** the owner and the farm manager of a farm with more than one fazenda · **Permission to open:** owner or `field:read` (the module covers propriedades, talhões, and plantios with `field:*`); the actions need `field:create`, `field:update`, `field:delete` · **Company kind:** farm only

Rules: `backend/crates/farming/docs/fields-and-plantings.md` (Property, Usecases, Errors). Feature: `docs/product/features/fields.md` (F4: "a farm can have more than one property"). Contract: `/properties` (`farming_property_list`, `_register`, `_update`, `_remove`); confirmed against the API when the backend is built. Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1, 6.4, 6.5, 6.6, 8. The page follows `screens/finance/categories.md` (a list with a dialog to create and rename).

## Purpose

A farm can have more than one propriedade (a fazenda: "Paraúna", "Santa Rita"). Each talhão may say which one it belongs to; the lists of talhões filter by it. The propriedade is optional: a farm with one fazenda registers none and its talhões have "Sem propriedade".

A propriedade has only a name, so it is a list with a dialog, not a page of its own.

## Layout

```
+------------------------------------------------------------------------------+
| Propriedades                                      [ + Nova propriedade ]     |
| 2 propriedades                                                               |
| As fazendas da empresa. Use só se você tem mais de uma; cada talhão pode     |
| dizer a qual delas pertence.                                                 |
|                                                                              |
| Talhões | Propriedades                                                       |
|                                                                              |
| [ (lupa) Buscar pelo nome (x) ]                                              |
| +--------------------------------------------------------------------------+ |
| | Nome                                                                [..] | |
| |--------------------------------------------------------------------------| |
| | Paraúna                                                             [..] | |
| | Santa Rita                                                          [..] | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

The list is small: `per_page=100`, with the pager only past 100. Phone (360 px): list rows with the name and the actions button at the top right; "Nova propriedade" goes under the title, full width.

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`SearchInput`), `DataTable` with `mobileRow`, `DropdownMenu`, `Dialog` (create and rename), `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label / placeholder | URL | API parameter |
|---|---|---|---|
| Search | placeholder "Buscar pelo nome"; hidden label "Buscar propriedades" | `busca` | `search` |

The order is the API's (`name, id`).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | the name; plain text (the row has no page: renaming is a dialog) | left | `name` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Renomear | owner or `field:update` | opens the dialog below |
| Ver talhões | owner or `field:read` | goes to `/lavoura/talhoes?propriedade={id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=property&registro={id}` |
| Remover | owner or `field:delete`; after a `Separator`, `text-destructive` | the confirmation below |

The menu button is named "Ações da propriedade {nome}".

**Remover confirmation (`simple`):** title "Remover a propriedade {nome}?"; text "Ela sai da lista de propriedades. Os talhões dela continuam, com o nome dela. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Propriedade removida." and the list reloads. A 404 `not_found` closes the dialog and reads the list again; any other error is a toast. Purging a propriedade has no screen (Q11).

## Dialog: Nova propriedade, Renomear propriedade

```
+--------------------------------------------------------------+
| Nova propriedade                                        [x]  |
| Use o nome que a fazenda tem para vocês. Exemplo: Paraúna.   |
|                                                              |
| Nome                                                         |
| [____________________________________________]              |
|                                                              |
|                        [ Cancelar ] [ Cadastrar propriedade ]|
+--------------------------------------------------------------+
```

Renaming: the title is "Renomear a propriedade {nome}", the button "Salvar". `sm:max-w-md`, the footer follows 6.4, Esc and the close button close it with no question.

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome | `Input`, text, autofocus, max 200 characters | yes | empty; the current name when renaming | "Informe o nome da propriedade." · "Use no máximo 200 caracteres." · from the API: `property_name_in_use` (409, no `field`) | `name` |

The same dialog opens from the talhão's form ("Cadastrar propriedade" in the `PropertySelect`); there the title is the same, and on 201 it closes and selects the new propriedade in the form.

## Actions

| Action | What it does | Call |
|---|---|---|
| Nova propriedade (`field:create`) | opens the dialog; on 201 it closes, toast "Propriedade cadastrada.", the list reloads | `POST /properties` `{ name }` (`farming_property_register`) |
| Renomear | opens the dialog; on 200 it closes, toast "Alterações salvas." | `PATCH /properties/{id}` `{ name }` (`farming_property_update`) |
| Open the list; search | changes the URL, then the query | `GET /properties?page=1&per_page=100&search=` (`farming_property_list`) → `{ data: [{ id, name, created_at, deleted_at }], meta }` |
| Remover | the confirmation above | `DELETE /properties/{id}` (`farming_property_remove`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the `SectionNav`; 4 skeleton rows |
| Empty, none yet | `Empty` with icon `MapPinned`, title "Nenhuma propriedade cadastrada", text "Você só precisa disto se a empresa tem mais de uma fazenda. Cadastre cada uma e diga, em cada talhão, a qual pertence.", button "Cadastrar propriedade" (only with `field:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma propriedade corresponde à busca. Confira o nome ou limpe a busca.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| 409 `property_name_in_use` | under "Nome", with the focus on it: the API's message, "Já existe uma propriedade com este nome." |
| 409 `conflict` | toast with the API's message; the person tries again |
| Saving, removing | "Salvando…", "Cadastrando…", "Removendo…" on the buttons; the dialogs do not close until the API answers |
| No permission | `ForbiddenState` |
| Not available (grain merchant) | `NotAvailableState` |
| Success | the toasts above |

## Responsive

360 px as above. The dialogs are full width with a stacked footer (6.4).

## Accessibility

- Table `caption` "Lista de propriedades"; the `SectionNav` is a `nav` named "Páginas de talhões e propriedades".
- The dialog's focus starts on "Nome" and returns to the button or menu item that opened it; when it opened from the talhão's form, focus returns to the "Propriedade" select.
- Focus after a removal goes to the page heading.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-3** (a "Talhão A" in another propriedade is accepted: the propriedades make that possible), **AC-4** (grain merchant: not available), **AC-29** (`field:*`). Derived: the name is unique among propriedades not removed (409 `property_name_in_use`); removing keeps the talhões with it.

## Open points

- The API gives no count of talhões per propriedade; the list shows none. "Ver talhões" answers that question.
