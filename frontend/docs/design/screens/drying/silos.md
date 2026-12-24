# Silos

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/`, the home of each person. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/secagem/silos` · **Layout:** App · **Users:** the cerealista's owner or manager (sets up the silos once), the office clerk · **Permission to open:** owner or `dryer:read` (the module covers dryers and silos with `dryer:*`); the actions need `dryer:create`, `dryer:update`, `dryer:delete` · **Company kind:** grain merchant only

Rules: `backend/crates/drying/docs/drying-log.md` (Silo, Usecases: dryer and silo, Routes, Errors). Feature: `docs/product/features/drying-cost.md` (D11, AC-13, AC-16). Contract: `/silos` (`drying_silo_list`, `_register`, `_update`, `_remove`); confirmed against the API when the backend is built. Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1, 6.4, 6.5, 6.6, 8. The page is `dryers.md` with one field; what differs is written here.

## Purpose

The cerealista's silos, as short names ("Silo 3"). Each reading of the drying log says to which silo the dried grain goes, and the operator chooses it from this list. A silo has only a name.

## Layout

```
+------------------------------------------------------------------------------+
| Silos                                                   [ + Novo silo ]      |
| 4 silos                                                                      |
| Os silos para onde vai o grão seco. A leitura de secagem diz em qual deles.  |
|                                                                              |
| Secadores | Silos                                                            |
|                                                                              |
| [ (lupa) Buscar pelo nome (x) ]                                              |
| +--------------------------------------------------------------------------+ |
| | Nome                                                                [..] | |
| |--------------------------------------------------------------------------| |
| | Silo 1                                                              [..] | |
| | Silo 2                                                              [..] | |
| | Silo 3                                                              [..] | |
| | Silo 4                                                              [..] | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

`per_page=100`. Phone (360 px): list rows with the name and the actions button at the top right; "Novo silo" under the title, full width.

## Components

As in `dryers.md`: `PageHeader`, `SectionNav`, `FilterBar` (`SearchInput`), `DataTable` with `mobileRow`, `DropdownMenu`, `Dialog`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters and columns

Search `busca` → `search` (placeholder "Buscar pelo nome"; hidden label "Buscar silos"). Order: `name, id`. Columns: **Nome** (plain text, left; `name`) and the actions menu.

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Renomear | owner or `dryer:update` | opens the dialog below |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=silo&registro={id}` |
| Remover | owner or `dryer:delete`; after a `Separator`, `text-destructive` | the confirmation below |

The menu button is named "Ações do silo {nome}".

**Remover confirmation (`simple`):** title "Remover o silo {nome}?"; text "Ele sai da lista e não aceita novas leituras. As leituras que já existem continuam, com o nome dele. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Silo removido." and the list reloads.

## Dialog: Novo silo, Renomear silo

Title "Novo silo" or "Renomear o silo {nome}"; description "Use o nome que o silo tem na cerealista. Exemplo: Silo 3."; button "Cadastrar silo" or "Salvar". `sm:max-w-md`.

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome | `Input`, text, autofocus, max 200 characters | yes | empty; the current name | "Informe o nome do silo." · "Use no máximo 200 caracteres." · from the API: `silo_name_in_use` (409, no `field`): "Já existe um silo com este nome." | `name` |

The same dialog opens from the silo select of the reading form ("Cadastrar silo"), where it selects the new silo when saved.

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo silo (`dryer:create`) | opens the dialog; on 201 it closes, toast "Silo cadastrado.", the list reloads | `POST /silos` `{ name }` (`drying_silo_register`) |
| Renomear | opens the dialog; on 200 it closes, toast "Alterações salvas." | `PATCH /silos/{id}` `{ name }` (`drying_silo_update`) |
| Open the list; search | changes the URL, then the query | `GET /silos?page=1&per_page=100&search=` (`drying_silo_list`) → `{ data: [{ id, name, created_at, deleted_at }], meta }` |
| Remover | the confirmation above | `DELETE /silos/{id}` (`drying_silo_remove`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the `SectionNav`; 4 skeleton rows |
| Empty, none yet | `Empty` with icon `Cylinder`, title "Nenhum silo cadastrado", text "Cadastre os silos da cerealista para dizer, em cada leitura, para onde vai o grão seco.", button "Cadastrar silo" (only with `dryer:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum silo corresponde à busca. Confira o nome ou limpe a busca.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| 409 `silo_name_in_use` | under "Nome", with the focus on it |
| 409 `conflict` | toast with the API's message |
| Saving, removing | "Salvando…", "Cadastrando…", "Removendo…" on the buttons |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Success | the toasts above |

## Responsive and accessibility

360 px as above; the dialog is full width with a stacked footer. Table `caption` "Lista de silos"; the `SectionNav` is a `nav` named "Páginas de secadores e silos"; the dialog's focus starts on "Nome"; focus after a removal goes to the page heading.

## Acceptance criteria covered

`docs/product/features/drying-cost.md`: **AC-13** (a reading says its silo: "Silo 3"), **AC-16** (the silo comes from the company's silos), **AC-20** (`dryer:*`), **AC-21** (audited). Derived: the name is unique among silos not removed; a removed silo takes no new reading and its readings keep its name.

## Open points

- None.
