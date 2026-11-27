# Modelos (the list of templates)

**Route:** `/formularios/modelos` · **Layout:** App, List template (3.5) · **Users:** the office clerk and the owner (build and manage), and any member who fills forms (a shorter list: what is ready to fill) · **Permission to open:** `printable_form:read` or `printable_form_template:manage` · **Company kinds:** `farm` and `grain_merchant` · **Phone:** yes (360 px)

Rules: `docs/product/features/printable-forms.md` (AC-1, AC-3 to AC-7, AC-30, AC-33, AC-50), ADR 0035 D12. Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 6.26; shared rules in `index.md`.

## Purpose

The home of the area. Whoever **builds** sees every template with its status and manages it (create, edit, copy, rename, archive, delete). Whoever **only fills** sees the published ones, with one visible action: "Preencher". One page, two jobs by permission; the table is the same.

## Layout

Member with `printable_form_template:manage` (desktop):

```
+--------------------------------------------------------------------------------+
| Fichas e formulários / Modelos                                                 |
| Modelos                                                  [ + Novo modelo ]     |
| 4 modelos                                                                      |
|                                                                                |
| [ (lupa) Buscar por nome ]  [ Situação: Todas v ]                              |
| +----------------------------------------------------------------------------+ |
| | Nome                    Situação                  Versão  Emitidas    [..] | |
| |----------------------------------------------------------------------------| |
| | Ficha de Aplicação      [Publicado] [Rascunho da v3]  v2      41     [Preencher][...]|
| | POP de limpeza          [Publicado]                   v1      12     [Preencher][...]|
| | Checklist do trator     [Rascunho]                    —        0     [...]  |
| | Ficha antiga            [Arquivado]                   v1       8     [...]  |
| +----------------------------------------------------------------------------+ |
| 1–4 de 4                                                                       |
+--------------------------------------------------------------------------------+
```

Member who only fills (`issue` and `read`, no `manage`):

```
| Modelos                                                                        |
| 2 modelos                                                                      |
| [ (lupa) Buscar por nome ]                                                     |
| | Nome                    Versão                               Ações          | |
| | Ficha de Aplicação      v2                      [ Preencher ] [ ... ]       | |
| | POP de limpeza          v1                      [ Preencher ] [ ... ]       | |
```

Phone (360 px): the table becomes rows (6.1). Line 1: the name (link), line 2: the badges and "v2 · 41 emitidas", then a full-width "Preencher" button (44 px) for who may fill; the menu button is at the top right of the row.

```
+--------------------------------+
| Ficha de Aplicação        [...]|
| [Publicado] [Rascunho da v3]   |
| v2 · 41 emitidas               |
| [        Preencher           ] |
+--------------------------------+
```

## Components

`PageHeader` (breadcrumb, count, `Button` "Novo modelo" with `Plus`), `FilterBar` (`SearchInput`, one `Select`), `DataTable`, `TemplateStatusBadge` (`StatusBadge`), `DropdownMenu`, `Dialog` (new, copy, rename, the reactivate conflict), `ConfirmDialog` (`simple`: archive, delete, discard), `Empty`, `Alert`, `Skeleton`, `PdfActions` ("Imprimir em branco"), `RequirePermission` / `useCan`.

Filter: with only a search and one `Select`, "Situação" is main and there is no "Mais filtros" (6.26). It is drawn only for `manage` (a member who only fills sees published templates, so a status filter has nothing to choose).

## Columns

| Column | Content | Alignment | Notes |
|---|---|---|---|
| Nome | the template's current name, a link | left | the link goes to **Preencher** when the member may fill and the template is fillable (published, not archived); else to the **Construtor** when the member may build; else the name is plain text. Truncated with `title` |
| Situação | `TemplateStatusBadge`: `Publicado`, `Rascunho` (never published), `Arquivado`; plus `Rascunho da v{n}` when a published template has a new draft | left | `manage` only. Never color alone: each badge has icon and word |
| Versão | "v{published_version}" or "—" | right, `tabular-nums` | |
| Emitidas | `issued_count` (a number; the link "Ver" goes to `/formularios/emitidos?modelo={id}` when the member has `printable_form:read` and the count is above 0) | right, `tabular-nums` | the number is a link to the issued list filtered by the template |
| (actions) | "Preencher" `outline` `sm` button (when allowed) + the row menu | right | the header is hidden text "Ações" |

Archived rows are `text-muted-foreground` apart from the badge. The API's order is kept: by name ascending, case and accents ignored (ADR 0035 Amendment 1), so a rename moves the row to its new place after the list reloads.

## Row menu ("Ações do modelo {nome}")

| Item | Shown when | What it does |
|---|---|---|
| Preencher | `issue`, published, not archived | goes to `/formularios/modelos/{id}/preencher` |
| Editar | `manage`, not archived | published with no draft: `POST /printable-forms/templates/{id}/draft` (a new draft copied from the newest published version), then goes to the builder; with a draft, or never published: the label is "Continuar rascunho" and it only goes to the builder |
| Imprimir em branco | `read`, published, not archived | `GET /printable-forms/templates/{id}/blank`, then prints (`PdfActions`); nothing is saved |
| Ver formulários emitidos | `read`, `issued_count` above 0 | `/formularios/emitidos?modelo={id}` |
| separator | | |
| Copiar modelo… | `manage` | opens the copy dialog |
| Renomear modelo… | `manage` | opens the rename dialog |
| Arquivar… | `manage`, not archived | opens the archive confirmation |
| Reativar | `manage`, archived | `POST .../reactivate`; no confirmation; a conflict opens the dialog below |
| Descartar rascunho… | `manage`, published **with** a new draft | the discard confirmation |
| separator | | |
| Excluir modelo… | `manage`, **never published** and `issued_count` 0 | the delete confirmation; `text-destructive` |

"Descartar rascunho" is **not offered** for a template that was never published (D-33): there the item is "Excluir modelo". If a stale screen still calls it, the API's 422 message shows in a toast: "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo." and the list reloads.

An archived template shows no "Preencher", no "Editar", no "Imprimir em branco" (AC-30: refused with `template_archived`; the screens do not offer them).

## Dialogs

All have a title, a one-line description, content, and a footer (6.4): dismiss on the left (`outline`), confirm on the right; below 640 px the footer stacks with the confirm on top.

### Novo modelo (`Dialog`)

Title "Novo modelo" · description "Dê um nome para o modelo. Você monta a ficha na próxima tela."

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome do modelo | text, counter "0/60" under the field (shown from 48) | none | yes | empty | "Informe o nome do modelo." (new) · "O nome pode ter no máximo 60 caracteres." · 409 `template_name_in_use` on the field: "Já existe um modelo com este nome." | `name` |

Helper: "Este nome é o do modelo na lista. O título que sai na ficha você escolhe no cabeçalho." (it starts equal to the name, AC-1). Confirm "Criar modelo" (pending "Criando…"): `POST /printable-forms/templates` `{ name }` → 201; goes to `/formularios/modelos/{id}/editar` with focus on the first property. No success toast (the page changes). Enter submits. A 422 `invalid` on `name` shows under the field with the API's message (Q-D7).

### Copiar modelo (`Dialog`; AC-5)

Title "Copiar modelo" · description "Cria um modelo novo com os mesmos blocos de “{nome}”. A numeração começa em Nº 0001."

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome da cópia | text, counter | yes | "{nome} (cópia)", all selected on open | "Informe o nome do modelo." · "O nome pode ter no máximo 60 caracteres." (also shown at once when the proposed name passes 60) · "Já existe um modelo com este nome." (409, field) | `name` |

A 422 `invalid` on `name` shows under the field with the API's message (Q-D7, decided: the API applies AC-23's character rule to the name). Confirm "Copiar modelo" (pending "Copiando…"): `POST /printable-forms/templates/{id}/copy` `{ name }` → 201; toast "Modelo copiado." and goes to the new template's builder. The copy keeps the header's logo choice (AC-39). If the source was never published the copy is made from its draft; the dialog says nothing about it.

### Renomear modelo (`Dialog`; AC-50)

Title "Renomear modelo" · description "Muda o nome do modelo na lista." Helper under the field: "As fichas já emitidas mantêm o nome com que foram impressas, e o título impresso na ficha não muda."

Field "Novo nome" (same rules and messages as "Nome do modelo"), default the current name, all selected. A name equal to the current one closes the dialog with no call. Confirm "Renomear" (pending "Renomeando…"): `PATCH /printable-forms/templates/{id}` `{ name }` → 200; toast "Modelo renomeado."; the list reloads. 409 `template_name_in_use` and 422 `invalid` go to the field.

### Arquivar (`ConfirmDialog` simple)

Title "Arquivar o modelo {nome}?" · body "Ele sai da lista de modelos para preencher. As fichas já emitidas continuam na lista e podem ser reimpressas." · buttons "Cancelar" and "Arquivar" (pending "Arquivando…") · `POST .../archive` → toast "Modelo arquivado."

### Descartar rascunho (`ConfirmDialog` simple)

Title "Descartar o rascunho da versão {n}?" · body "A versão {n−1} publicada continua a mesma. O que você mudou no rascunho será perdido. Esta ação não pode ser desfeita." · "Cancelar" and "Descartar" (pending "Descartando…") · `DELETE .../draft` → 204, toast "Rascunho descartado."

### Excluir modelo (`ConfirmDialog` simple)

Title "Excluir o modelo {nome}?" · body "O modelo e o rascunho saem do sistema. Esta ação não pode ser desfeita." · "Cancelar" and "Excluir" (`destructive`; pending "Excluindo…") · `DELETE /printable-forms/templates/{id}` → 204, toast "Modelo excluído." A 422 `invalid` (it was published or has issued forms meanwhile) shows its message in an `Alert` inside the dialog, which stays open.

### Reativar com o nome em uso (AC-4, AC-50, D-34)

`POST .../reactivate` answers 409 `template_name_in_use`. The row menu is already closed, so the `Dialog` opens on the row's trigger. **Two steps in one dialog** (6.4):

```mermaid
flowchart TD
  A[Reativar] -->|409 nome em uso| B[Passo 1: escolher quem muda de nome]
  B -->|Renomear este modelo| C[Passo 2: novo nome do modelo arquivado]
  B -->|Renomear o modelo ativo| D[Passo 2: novo nome do modelo ativo]
  C -->|Renomear e reativar| E[PATCH este modelo, depois reativar]
  D -->|Renomear e reativar| F[PATCH o modelo ativo, depois reativar este]
  E --> G[Modelo reativado]
  F --> G
  B -->|Cancelar| H[Fecha: nada mudou]
```

- **Step 1** — title "Não foi possível reativar", description "Já existe um modelo ativo com o nome “{nome}”. Renomeie um dos dois para reativar." Two `outline` buttons stacked, each a full row: "Renomear este modelo (arquivado)" and "Renomear o modelo ativo" (the second uses the id the 409 carries, see below). Footer: "Cancelar".
- **Step 2** — title "Renomear modelo" (the same as the rename dialog), the field "Novo nome" empty (not prefilled: the name is the conflict), helper as the rename dialog, and a polite status "Passo 2 de 2". Footer: "Voltar" (to step 1) and "Renomear e reativar" (pending "Renomeando…"). It calls `PATCH` on the chosen template, then `POST .../reactivate` on this one. Success: toast "Modelo reativado." If the rename worked and the reactivate fails, the dialog shows the `Alert` with the API's message, the title becomes "Renomeado, falta reativar", and the button is "Reativar".
- **Finding the active template:** the 409 carries `error.conflicting_template_id` (the active template that holds the name, always in this company), so step 1's second button is always drawn and "Renomear e reativar" on it calls `PATCH /printable-forms/templates/{conflicting_template_id}` and then reactivates this one. The same field comes on the 409 of rename, create, and copy when the holder is known; the screens only show the field's message there.

## Fields of the list

| Label | Type | Required | Default | URL parameter | API field |
|---|---|---|---|---|---|
| Buscar por nome (`SearchInput`, accessible name "Buscar modelo") | text, debounce 300 ms | no | empty | `busca` | `search` |
| Situação (`Select`; `manage` only) | "Todas", "Rascunho", "Publicado", "Arquivado" | no | "Todas" | `situacao` = `draft`, `published`, `archived` | `status` |
| Página | | | 1 | `pagina` | `page` |

"Rascunho" is `draft` (never published); "Publicado" is `published` and is **not archived**. The API's `archived` boolean is shown by the badge; `status=archived` lists only the archived. A member who only fills sends no `status` (the API returns the published, not archived, ones).

## Actions and calls

| Action | Call |
|---|---|
| Open the page | `GET /printable-forms/templates?search=&status=&page=` (`printable_forms_template_list`) |
| Novo modelo | `POST /printable-forms/templates` |
| Editar / Continuar rascunho | `POST /printable-forms/templates/{id}/draft` (only to start a new version), then the builder |
| Copiar, Renomear, Arquivar, Reativar, Descartar, Excluir | as the dialogs above |
| Imprimir em branco | `GET /printable-forms/templates/{id}/blank` |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | `Skeleton`: 8 rows (5 on phones) under the real title |
| Loading, again | old rows at `opacity-60`, `aria-busy="true"` |
| Empty, builder | `Empty`, icon `LayoutTemplate`, title "Nenhum modelo ainda", text "Monte as fichas e os formulários que a equipe imprime e preenche. O primeiro leva poucos minutos.", button "Novo modelo" |
| Empty, who only fills | title "Nenhum modelo para preencher", text "Peça a quem monta os modelos para publicar o primeiro." (no button) |
| Empty, filtered | "Nada encontrado", text "Nenhum modelo com este nome ou nesta situação.", button "Limpar filtros" |
| Error loading | destructive `Alert` with the message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Row action pending | the row's menu button shows `Spinner`; the row stays |
| Success | the toasts above; the list reloads |
| 404 on a row action (another person deleted it) | toast "Este modelo não existe mais." and the list reloads (new text) |

## Responsive

From 768 px the table; below, the rows described in "Layout". The "Novo modelo" button is full width under the title below 640 px. The dialogs are bottom-aligned full width below 640 px (`Dialog` as the system renders it); fields are 44 px high.

## Accessibility

- `h1` "Modelos"; the table has the hidden caption "Lista de modelos de formulário" and an "Ações" hidden header.
- The name link: the name (a list of links, 6.1). The row menu button: "Ações do modelo {nome}". The "Preencher" button: visible "Preencher", accessible name "Preencher {nome}" (the visible word starts the name).
- The badges are words with icons. A polite status after an action: "Modelo arquivado." etc. (the toast is the live region); after "Reativar" in the dialog, focus returns to the row's menu button; after "Excluir", to the "Novo modelo" button or the first row.
- The two steps of the reactivate dialog follow 6.4: focus to the first control of each step, the polite "Passo 2 de 2".
- The count under the title is plain text.

## Acceptance criteria covered

AC-1 (create, name rules), AC-3 (discard a draft, refusal), AC-4 (archive, reactivate, delete), AC-5 (copy with a name), AC-6 and AC-7 (kinds and permissions in the interface), AC-30 (archived: nothing to fill), AC-33 (blank print), AC-50 (rename and the reactivate conflict).
