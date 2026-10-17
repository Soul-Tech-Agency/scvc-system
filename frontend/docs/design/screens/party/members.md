# Membros

**Route:** `/membros` · **Layout:** App · **Users:** owners and members with `member:read` (managers, accountants' access) · **Permission to open:** owner or `member:read`

Rules: `backend/crates/party/docs/companies-and-members.md` (Member entity, Member usecases), `backend/crates/party/CLAUDE.md` (This module's permissions), `backend/crates/party/docs/integration.md` (Concurrency). Patterns: `design-system.md` 6.1, 6.5, 6.9, 8, 9.

## Purpose

See who has access to the company, with what role, and remove people. Adding and editing are in `member-form.md`. The list is the home of the area.

## Layout

```
+------------------------------------------------------------------------------+
| Membros                                              [ + Adicionar membro ]  |
| 4 membros                                                                    |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Nome            E-mail             Celular          Perfil       Permissões [..] |
| |--------------------------------------------------------------------------| |
| | Luan Dias (Você) luan@fazenda.com  (14) 99999-1111  [Dono]       Todas   [..] |
| | Ana Souza       ana@fazenda.com    (14) 99999-2222  [Restringido] 12 permissões [..] |
| | ...                                                                      | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Below 768 px each row is a list item: the name on the first line (with "Você" when it is the person), the e-mail and the celular below in `text-muted-foreground` (a member without e-mail shows only the celular line: the phone is the one contact everybody has), the role badge and the permission count at the end, and the actions button at the top right.

There is no search or filter: the API defines none for members, and a company has few of them.

## Components

`PageHeader`, `DataTable` (with `mobileRow`), `Badge` (role), `DropdownMenu` (row actions), `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | the person's name; a link to `/membros/{id}` when the viewer may edit that member, plain text otherwise; the viewer's own row (its `id` equals `membership.member_id` of `GET /company`) has an outline `Badge` "Você" | left | `name` |
| E-mail | the e-mail; "Sem e-mail" in `text-muted-foreground` when `email` is `null` (a member who signed up with the celular alone: `accounts-without-email.md`, AC-6) | left | `email` (`null` for none) |
| Celular | `Phone` display | left | `phone` |
| Perfil | `Badge`: "Dono" (default variant, `ShieldCheck`) or "Restringido" (secondary) | left | `role` (`owner`, `restricted`) |
| Permissões | "Todas" for an owner; "1 permissão" / "{n} permissões" for a restricted member; "Nenhuma" when empty | left | `permissions` (count) |
| (Ações) | `MoreHorizontal` menu | right | — |

The order is the API's (newest first, `created_at DESC, id DESC`).

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Editar | the viewer is an owner or has `member:update`, and the row is not an owner the viewer may not touch (see below) | goes to `/membros/{id}` |
| Remover | the viewer is an owner or has `member:delete`, the row is not the viewer's own, and the row is not an owner the viewer may not touch | `ConfirmDialog` then `DELETE /members/{id}` |
| Deixar a companhia | only on the viewer's own row | `ConfirmDialog` then `DELETE /members/{id}` (own id) |

A restricted member never sees "Editar" or "Remover" on an owner's row (the rule against privilege escalation); an owner sees them on every row.

**Remover confirmation (`simple`):** title "Remover {nome} da companhia?"; text "{nome} perde o acesso à companhia na hora. A conta da pessoa continua existindo."; buttons "Cancelar" and "Remover". Success: toast "Membro removido." and the row leaves the list. If the API refuses with 422 `last_owner` (the company would be left without an owner), its message, "A companhia precisa ter pelo menos um dono.", appears in an `Alert` inside the dialog, which stays open; the line under it says "Torne outra pessoa dona antes." and the dialog's button becomes "Fechar".

**Deixar a companhia:** the same as in `company-settings.md` (title "Deixar a companhia {nome da companhia}?"), with the same `last_owner` handling; on success the person goes to `/companhias`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Adicionar membro (header button, `member:create`) | goes to `/membros/novo` | none |
| Page navigation | changes `pagina` and `por_pagina` in the URL | `GET /members?page=&per_page=` (`party_member_list`) → `{ data: [{ id, user_id, name, email, phone, role, permissions, created_at }], meta }`, newest first |
| Remover; Deixar a companhia | the confirmations above | `DELETE /members/{id}` (`party_member_remove`) → 200 with the member (without name, e-mail, or phone; the list is read again). Errors: 422 `last_owner` (an `Alert` in the dialog); 403 (a restricted member removing an owner, or removing another member without `member:delete`, even for an id that does not exist: a toast); 404 `not_found`; 409 `conflict` ("the company was changed at the same time": a toast, and the list is read again) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | 5 skeleton rows (table) or list items (phone) |
| Loaded | the rows; the footer shows the pager only past 20 rows; otherwise only the count under the title |
| Only the viewer is a member | the list plus an `Alert` info under the title: "Você é o único membro. Adicione quem trabalha com você." with the button "Adicionar membro" if allowed |
| Empty | cannot happen for a viewer who is a member; if the API returns none, `Empty` with the icon `Users` and the title "Nenhum membro" only: no sentence and no button, because there is no first step to offer (an empty list would mean the viewer is not a member) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` (no `member:read`) |
| Removing | the dialog's confirm button "Removendo…" |

## Responsive

360 px: list rows as above; the primary button sits under the title, full width. The pager becomes "Anterior / Página n de N / Próxima".

## Accessibility

- Table `caption` "Lista de membros"; the last column header is the hidden text "Ações"; each menu button is named "Ações de {nome}".
- The role is a word in a badge; "Você" is a word, not a color.
- After a removal, focus returns to the table's heading (the row is gone).

## Acceptance criteria covered

From `docs/product/features/accounts-without-email.md`: **AC-6** (an owner adds José by his phone; `GET /members` shows his `email` as `null`): the e-mail cell reads "Sem e-mail" and the phone line carries the member. The list has no feature spec of its own. Derived: owners and holders of `member:read` list members; a restricted member cannot change or remove an owner; the company always keeps one owner (enforced by the API with 422 `last_owner`, whose message is shown).

## Open points

- Q3 is answered by the API: `GET /members` and `GET /members/{id}` return `name`, `email`, and `phone` as flat fields next to `id`, `user_id`, `role`, `permissions`, and `created_at` (`MemberDetailsData` in `openapi.json`). The register, update, and remove responses (`MemberData`: `id`, `user_id`, `role`, `permissions`, `created_at`, `deleted_at`) do not carry them, so the list is asked again after a change. The viewer's own row is the one whose `id` equals `membership.member_id`, or whose `user_id` equals the `id` of `GET /me`.
- Q1 is answered by the API: the viewer's own member id, role, and permissions come as `membership { member_id, role, permissions }` on `GET /company` and on each item of `GET /companies`.
