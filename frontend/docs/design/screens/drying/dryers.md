# Secadores

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/`, the home of each person. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/secagem/secadores` · **Layout:** App · **Users:** the cerealista's owner or manager (sets up the dryers once), the office clerk · **Permission to open:** owner or `dryer:read` (the module covers dryers and silos with `dryer:*`); the actions need `dryer:create`, `dryer:update`, `dryer:delete` · **Company kind:** grain merchant only

Rules: `backend/crates/drying/docs/drying-log.md` (Dryer, Usecases: dryer and silo, Routes, Errors). Feature: `docs/product/features/drying-cost.md` (D11, AC-12). Contract: `/dryers` (`drying_dryer_list`, `_register`, `_update`, `_remove`); confirmed against the API when the backend is built. Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1, 6.4, 6.5, 6.6, 8. The page follows `screens/finance/categories.md` (a list with a dialog to create and edit).

## Purpose

The cerealista's dryers, as short names ("Secador 1"), with the names the sheet gives to its three temperatures. The drying log is kept per dryer (`shifts.md`), so a dryer has to exist before a shift is opened.

Each dryer names its three temperatures, because the paper sheet has three columns that the operators call by what they measure ("Entrada do ar", "Massa", "Saída"). The default is "Temperatura 1", "Temperatura 2", and "Temperatura 3", so a dryer works without naming them.

The page is the first of two sibling pages, "Secadores" and "Silos" (`silos.md`), joined by a `SectionNav`.

## Layout

```
+------------------------------------------------------------------------------+
| Secadores                                              [ + Novo secador ]    |
| 2 secadores                                                                  |
| Os secadores da cerealista. Cada turno de secagem é feito num deles.         |
|                                                                              |
| Secadores | Silos                                                            |
|                                                                              |
| [ (lupa) Buscar pelo nome (x) ]                                              |
| +--------------------------------------------------------------------------+ |
| | Nome          Temperaturas na ficha                                  [..]| |
| |--------------------------------------------------------------------------| |
| | Secador 1     Temperatura 1 · Temperatura 2 · Temperatura 3          [..]| |
| | Secador 2     Entrada do ar · Massa · Saída                          [..]| |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

The list is small: `per_page=100`, with the pager only past 100. Phone (360 px): list rows with the name, the three temperature names below in `text-muted-foreground` (wrapping), and the actions button at the top right; "Novo secador" goes under the title, full width.

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`SearchInput`), `DataTable` with `mobileRow`, `DropdownMenu`, `Dialog` (create and edit), `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label / placeholder | URL | API parameter |
|---|---|---|---|
| Search | placeholder "Buscar pelo nome"; hidden label "Buscar secadores" | `busca` | `search` |

The order is the API's (`name, id`).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | the name; plain text (editing is a dialog) | left | `name` |
| Temperaturas na ficha | the three names joined by " · " | left | `temperature_names` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Editar | owner or `dryer:update` | opens the dialog below |
| Ver turnos | owner or `drying_shift:read` | goes to `/secagem/turnos?secador={id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=dryer&registro={id}` |
| Remover | owner or `dryer:delete`; after a `Separator`, `text-destructive` | the confirmation below |

The menu button is named "Ações do secador {nome}".

**Remover confirmation (`simple`):** title "Remover o secador {nome}?"; text "Ele sai da lista e não aceita novos turnos. Os turnos e as leituras que já existem continuam, com o nome dele. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Secador removido." and the list reloads. A 404 `not_found` closes the dialog and reads the list again. Purging has no screen (Q11).

## Dialog: Novo secador, Editar secador

```
+--------------------------------------------------------------+
| Novo secador                                            [x]  |
| Dê um nome ao secador e diga como a ficha chama as três      |
| temperaturas.                                                |
|                                                              |
| Nome                                                         |
| [ Secador 1________________________ ]                        |
| Nomes das temperaturas                                       |
| Nome da temperatura 1    [ Temperatura 1_______ ]            |
| Nome da temperatura 2    [ Temperatura 2_______ ]            |
| Nome da temperatura 3    [ Temperatura 3_______ ]            |
| Como cada medida aparece na ficha. Exemplo: Entrada do ar,   |
| Massa, Saída.                                                |
|                                                              |
|                         [ Cancelar ] [ Cadastrar secador ]   |
+--------------------------------------------------------------+
```

Editing: the title is "Editar o secador {nome}" and the button "Salvar". `sm:max-w-lg`; the footer follows 6.4; Esc and the close button close it with no question. The four fields are the dialog's limit (6.4).

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome | `Input`, text, autofocus, max 200 characters | yes | empty; the current name | "Informe o nome do secador." · "Use no máximo 200 caracteres." · from the API: `dryer_name_in_use` | `name` |
| Nome da temperatura 1 / 2 / 3 (each) | `Input`, text, max 200 characters, in a `fieldset` with the legend "Nomes das temperaturas"; the visible labels are "Nome da temperatura 1", "…2", "…3" (the position, which the sheet's order follows) and the typed name is the field's value | yes | "Temperatura 1", "Temperatura 2", "Temperatura 3"; the current names | "Informe o nome da temperatura 1." (2, 3) · "Use no máximo 200 caracteres." | `temperature_names` (an array of three) |

The names are kept in the order of the positions; the readings store their temperatures by position (`temperatures`), so renaming a column later renames it on every old sheet (the label is the dryer's), and the dialog says so under the group in edit mode: "Mudar um nome muda também as fichas antigas deste secador."

The same dialog opens from the pickers (the "Cadastrar secador" option of the dryer select in `shift-form.md`); there it selects the new dryer when saved.

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo secador (`dryer:create`) | opens the dialog; on 201 it closes, toast "Secador cadastrado.", the list reloads | `POST /dryers` `{ name, temperature_names }` (`drying_dryer_register`) |
| Editar | opens the dialog; on 200 it closes, toast "Alterações salvas." | `PATCH /dryers/{id}` with only the fields that changed (`drying_dryer_update`) |
| Open the list; search | changes the URL, then the query | `GET /dryers?page=1&per_page=100&search=` (`drying_dryer_list`) → `{ data: [{ id, name, temperature_names, created_at, deleted_at }], meta }` |
| Remover | the confirmation above | `DELETE /dryers/{id}` (`drying_dryer_remove`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the `SectionNav`; 3 skeleton rows |
| Empty, none yet | `Empty` with icon `Flame`, title "Nenhum secador cadastrado", text "Cadastre cada secador da cerealista. Os turnos de secagem e as leituras são feitos num secador.", button "Cadastrar secador" (only with `dryer:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum secador corresponde à busca. Confira o nome ou limpe a busca.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| 409 `dryer_name_in_use` | under "Nome", with the focus on it: the API's message, "Já existe um secador com este nome." |
| 409 `conflict` | toast with the API's message; the person tries again |
| 422 `invalid` | the API's message under the field in `field` |
| Saving, removing | "Salvando…", "Cadastrando…", "Removendo…" on the buttons; the dialogs do not close until the API answers |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Success | the toasts above |

## Responsive

360 px as above; the dialog is full width with a stacked footer (6.4); the three temperature fields are stacked at 44 px.

## Accessibility

- Table `caption` "Lista de secadores"; the `SectionNav` is a `nav` named "Páginas de secadores e silos".
- The dialog's focus starts on "Nome" and returns to the button or menu item that opened it. The `fieldset` of the temperatures has its legend and the helper tied to it by `aria-describedby`.
- Focus after a removal goes to the page heading.

## Acceptance criteria covered

`docs/product/features/drying-cost.md`: **AC-12** (a dryer with its default temperature names, ready for a shift), **AC-20** (`dryer:*`), **AC-21** (changes are audited). Derived: the name is unique among dryers not removed; each temperature name is required; a removed dryer takes no new shift and its shifts keep its name.

## Open points

- The API gives no count of shifts per dryer; "Ver turnos" answers that question.
