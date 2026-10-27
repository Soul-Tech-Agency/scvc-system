# Companhias removidas

**Route:** `/companhias/removidas` · **Layout:** Bare (always, see `design-system.md` 3.7) · **Users:** the owners of a company that was removed; nobody else sees a row · **Permission to open:** any logged-in person (the list shows only the removed companies the user is an owner of) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/party/docs/companies-and-members.md` (Company list with `removed=true`), `backend/crates/party/docs/company-purge.md` (Purging a company: A removed company, Routes, Errors). Contract: `src/infra/http/company.rs` (`party_company_list`, `party_company_cancel_purge_removed`). Backlog #22; feature `docs/product/features/company-data-export.md` (decided after review, item 2). Patterns: `design-system.md` 3.7, 6.1, 6.5, 6.6, 6.9 (purge), 9.

## Purpose

When a company is removed, nobody opens it any more, but **its data stays stored**. Its owners can still ask for it to be erased, with the same safeguards as for an active company: a code, 24 hours to cancel, and a .zip with all the data for the owner who asks. This page is where an owner finds those companies and asks.

One job: list the removed companies the user owns, say where each stands, and take the owner to ask for the end of one (`company-purge.md`, the route of a removed company) or to cancel a request.

## Layout

```
+------------------------------------------------------------------------------+
| [S] SCVC Sistemas                                           (LD) Luan v      |
+------------------------------------------------------------------------------+
| Companhias / Removidas                                                       |
| Companhias removidas                                                         |
| 2 companhias                                                                 |
| Quando uma companhia é removida, ninguém mais a abre, mas os dados dela      |
| continuam guardados. Quem é dono pode pedir para apagá-los de vez: antes,    |
| os dados vão para um arquivo .zip que só você baixa.                         |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Nome                     Tipo        Removida em   Situação              [..]| |
| |--------------------------------------------------------------------------| |
| | Fazenda Santa Luzia      [Fazenda]   10/10/2026    Sem pedido                | |
| | CPF 123.456.789-09                                  [ Apagar os dados ] [..]| |
| | Cerealista Antiga        [Cerealista] 02/09/2026   [Será apagada em        | |
| | CNPJ 98.765.432/0001-10                             15/10/2026 14:30]      [..]| |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Bare header (no sidebar, no company switcher); the breadcrumb "Companhias / Removidas" goes back to `/companhias`. `max-w-4xl`. When the user has an active company, the Bare header also has the link "Voltar para {nome da companhia}" (3.7).

Phone (360 px): list rows, no table:

```
+--------------------------------+
| Fazenda Santa Luzia        [..]|
| CPF 123.456.789-09 · [Fazenda] |
| Removida em 10/10/2026         |
| [ Apagar os dados ]            |
+--------------------------------+
```

## Components

`PageHeader` with `Breadcrumb`, `DataTable` with `mobileRow`, `Badge` (kind; 6.9 purge), `Document`, `DropdownMenu`, `Button`, `ConfirmDialog` (`simple`), `Alert`, `Empty`, `Skeleton`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | the name (plain text: a removed company has no page); below, the document with its type ("CNPJ 98.765.432/0001-10") in `text-muted-foreground` | left | `name`, `document` |
| Tipo | the `Badge` "Fazenda" or "Cerealista" | left | `kind` |
| Removida em | `dd/MM/yyyy` | right, `tabular-nums` | `deleted_at` |
| Situação | by the request: `purge` is `null` → "Sem pedido" (plain text) and the button "Apagar os dados" (a request still awaiting its code is also `null`, so the row offers the button again); `scheduled` → the badge "Será apagada em {dd/mm/aaaa HH:mm}" (`warning`, `CalendarClock`); `exporting` → the badge "Preparando o arquivo" (`info`, `Hourglass`) | left | `purge.status`, `purge.purge_at` |
| (Ações) | `MoreHorizontal` menu | right | — |

The order is the API's: **newest removal first** (`deleted_at DESC`, then `id DESC`). The list is small: `per_page=100`, with the pager only past 100. It shows only the removed companies the user is an **owner** of (the members of a removed company are kept, so its owner still finds it).

## Row actions

The menu button is named "Ações de {nome}".

| Item | Visible when | What it does |
|---|---|---|
| Apagar os dados | no request | goes to `/companhias/removidas/{id}/apagar` (also the button in the "Situação" cell) |
| Ver o pedido | the request is `scheduled` | goes to `/companhias/removidas/{id}/apagar`, which shows the scheduled view |
| Cancelar o pedido | the request is `scheduled` | the `simple` `ConfirmDialog` below |
| Ver dados exportados | the request is `exporting` | goes to `/companhias/exportacoes` |

A request `exporting` cannot be canceled: the 24 hours have passed and the file is being made.

**Cancelar o pedido (`simple`):** title "Cancelar o pedido para apagar {nome}?"; text "Nada será apagado e a companhia continua removida, com os dados guardados. Os donos são avisados."; buttons "Voltar" and "Cancelar pedido" (the dismiss is "Voltar", 6.5). Pending "Cancelando…". Success: toast "Pedido cancelado." and the row goes back to "Sem pedido". If the API refuses with `purge_not_cancelable` (422, "A exportação da companhia já começou e o pedido não pode mais ser cancelado.": the 24 hours passed and the export began), the message shows in an `Alert` inside the dialog, which stays open, and the list is read again, so the row changes to "Preparando o arquivo" (section 9). A 404 `not_found` (another owner canceled first, or the request is gone) is the info toast "Esse pedido já tinha sido cancelado."; the dialog closes and the list is read again.

## Actions

The removed-company routes are the API's as built and are in `backend/openapi.json` (`removed` on `GET /companies`, `/companies/{id}/purge`, and `/companies/{id}/purge/cancel`), so the calls use the generated types. The shape of `purge` is `{ status, purge_at, requested_by, requested_by_name }` or `null` (Q55 answered).

| Action | What it does | Call |
|---|---|---|
| Open the page | lists the removed companies the user owns; each item has the fields of a company (`id`, `name`, `document`, `kind`, `created_at`, `deleted_at`, `membership`, `purge`) | `GET /companies?removed=true&page=1&per_page=100` (`party_company_list`) |
| Apagar os dados | goes to the page of the request | none |
| Cancelar o pedido | the confirmation above; the answer is the request, `canceled` | `POST /companies/{id}/purge/cancel` (`party_company_cancel_purge_removed`; any owner; 403 when the user is not an owner of the company, 404 when it is not a removed company of the user or has no request awaiting its code or scheduled) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real title; 3 skeleton rows (3 list items on a phone) |
| Loaded | as in the layout |
| Empty | `Empty` with icon `Archive`, title "Nenhuma companhia removida", text "As companhias que você remover aparecem aqui, caso você queira apagar os dados delas.", and the button "Voltar às companhias" (`/companhias`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| 401 | the global handling (section 9) |
| Canceling | the dialog's pending label |
| Success | the toast above |

No permission does not apply: any user lists their own; a user with no removed company sees the empty state.

## Responsive

360 px as above. The button "Apagar os dados" is full width at 44 px inside the item; the dialog is full width with a stacked footer.

## Accessibility

- `h1` "Companhias removidas" (`<title>` "Companhias removidas · {APP_NAME}"); the table has a hidden `caption` "Lista de companhias removidas"; the situation is a word with an icon, the kind a word in a badge.
- The menu button is named after the company; the row's main button is named "Apagar os dados de {nome}".
- After a cancel, focus goes to the row's button or, if the row changed, to the page heading.

## Acceptance criteria covered

From `docs/product/features/company-data-export.md`: "Decided after review", item 2 (an owner can ask for the purge of a company they removed, from the list of their removed companies); AC-1 to AC-7 apply to the request itself, in `company-purge.md`. Backlog #22.

Derived from the module: `list` with `removed=true` shows the removed companies the user is an owner of (a company's members are kept when it is removed); the 24 hours have no banner; at the start, the request goes to `Exporting`.

## Open points

- The shape of the request in the list items (`purge`) is the API's as built (Q55 answered).
- The page is reached from the company picker and the company switcher, only for a user who owns a removed company (3.7, Q56).
- There is no way to bring a removed company back: the module has no such usecase, and the page does not offer it.
