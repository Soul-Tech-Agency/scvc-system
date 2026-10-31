# Balanças

**Route:** `/balanca/balancas` · **Layout:** App · **Users:** the owner or manager (sets up the weighing), the office clerk; read-only for anyone with only `scale:read` · **Permission to open:** owner or `scale:read` · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/docs/scales-and-import.md` (Scale, Import, Usecases: Scale register / get / list / update / remove, Routes, Errors), `backend/crates/weighing/docs/stock.md` (Alerts). Routes: the module's `utoipa` annotations (`backend/crates/weighing/src/infra/http/scale.rs`). Patterns: `design-system.md` 6.1, 6.5, 6.6, 7.4, 8, 9.

## Purpose

See the company's scales and open, remove, or register one. A scale is a physical scale with its own automation next to it: the automation reads the scale and sends each finished ticket to the system, naming the scale it reads. Each scale has its own registry of producers, products, and discounts, so the same code can mean different things in two scales.

Each scale also has a **responsible**: the member who is warned by WhatsApp when tickets stay more than 24 hours without reaching the stock. The list shows who that is, so the owner can see at a glance that every scale has someone watching it. It also shows **when the scale's last ticket arrived**, so the owner sees that an automation is alive (a scale that stopped sending would otherwise look like a quiet day).

A company usually has one to three scales, so the list is short: no filters, no search (the API has none).

## Layout

```
+------------------------------------------------------------------------------------+
| Balanças                                                      [ + Nova balança ]   |
| 2 balanças                                                                         |
| Cada balança tem a sua automação, que envia os tickets dela. O responsável recebe  |
| o aviso quando tickets ficam parados esperando vínculo.                            |
|                                                                                    |
| +--------------------------------------------------------------------------------+ |
| | Programa da balança                                                            | |
| | Versão 1.2.0 · Para Windows. Instale no computador da balança.                 | |
| | SHA-256  3b7c…e91f   [ Copiar ]            [ Baixar programa da balança ]      | |
| +--------------------------------------------------------------------------------+ |
|                                                                                    |
| +--------------------------------------------------------------------------------+ |
| | Nome                 Responsável            Último ticket                  [..] | |
| |--------------------------------------------------------------------------------| |
| | Balança da matriz    Ana Souza              14/10/2026 09:12                [..] | |
| | Balança da filial    Luan Dias (Você)       Nenhum ticket ainda             [..] | |
| | Balança do porto     (!) Ex-membro          13/10/2026 17:05                [..] | |
| |                      Os avisos vão para os donos.                                | |
| +--------------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------------+
```

Phone (360 px): list rows: the name as a link, "Responsável: Ana Souza" and "Último ticket: 14/10/2026 09:12" below in `text-muted-foreground`, the actions button at the top right. The primary button "Nova balança" goes under the title, full width, and the download area of `scale-program-download.md` right under it, full width (button, version, SHA-256, note, in that order).

## Components

`PageHeader`, `DataTable` (with `mobileRow`), `Badge` (outline, "Você"), `DateTime`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`, and the download area of `scale-program-download.md` (only when the downloads address is configured).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | a link to `/balanca/balancas/{id}` (also for the member who can only read: that page is then read-only) | left | `name` |
| Responsável | the member's name; the outline `Badge` "Você" when `responsible_user_id` is the viewer's id (`GET /me`). When `responsible_name` is `null` the person is no longer a member of the company: the cell reads "Ex-membro" with the icon `TriangleAlert` in `text-warning` and, under it in `text-muted-foreground`, "Os avisos vão para os donos." (`notification` sends the warning to the owners when the responsible is gone) | left | `responsible_name`, `responsible_user_id` |
| Último ticket | `DateTime` of the latest ticket the system received from this scale, removed or not (not the time of the weighing); "Nenhum ticket ainda" in `text-muted-foreground` when `null`. Its header has the `title` "Quando o sistema recebeu o último ticket desta balança". No warning color: the module has no limit for a quiet scale (Q71) | right, `tabular-nums` | `last_ticket_at` |
| (Ações) | `MoreHorizontal` menu | right | — |

The order is the API's (`name, id`). The list asks for `per_page=100` and shows the pager only past 100 (6.1).

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Editar (or "Ver" without `scale:update`) | always | goes to `/balanca/balancas/{id}` |
| Ver tickets | owner or `ticket:read` | goes to `/balanca/tickets?balanca={id}` |
| Ver códigos | owner or `participant_alias:read` | goes to `/balanca/codigos/participantes?balanca={id}` |
| Copiar identificador | always | copies the scale's id (`id`) for the automation; toast "Identificador copiado." |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=scale&registro={id}` |
| Remover | owner or `scale:delete`; after a `Separator`, `text-destructive` | `ConfirmDialog` then `DELETE /scales/{id}` |

**Remover confirmation (`simple`):** title "Remover a balança {nome}?"; text "Ela deixa de aceitar tickets: a automação desta balança passa a ser recusada. Os tickets e os códigos dela continuam no sistema. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Balança removida." and the list reloads. The API answers 404 `not_found` to the automation of a removed scale, which is what the text means by "recusada".

Purging a scale (owner only, only for one without tickets: 422 `scale_has_tickets`) has no screen (Q11).

## Actions

| Action | What it does | Call |
|---|---|---|
| Nova balança (`scale:create`) | goes to `/balanca/balancas/nova` | none |
| Open the list | loads the scales | `GET /scales?page=1&per_page=100` (`weighing_scale_list`) → `{ data: ScaleData[], meta }`; `ScaleData` is `id`, `name`, `responsible_user_id`, `responsible_name`, `last_ticket_at`, `created_at`, `deleted_at` |
| Remover | the confirmation above | `DELETE /scales/{id}` (`weighing_scale_remove`) → 200 with the scale |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 3 skeleton rows (3 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no scale yet | `Empty` with icon `Scale`, title "Nenhuma balança cadastrada", text "Cadastre cada balança da companhia. A automação que lê a balança envia os tickets dela, e cada balança tem os seus próprios códigos de produtos e participantes.", button "Cadastrar balança" (only with `scale:create`); the download area stays, **below** the `Empty`, so it does not compete with the primary action |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Removing | the dialog's confirm button "Removendo…" |
| 404 `not_found` on remove | the scale was already removed: the dialog closes, the list is read again, and a toast shows the API's message |
| 409 `conflict` on remove | the dialog stays open with the API's message ("changed at the same time") and the button "Atualizar", which reads the list again |
| Success | toast "Balança removida."; "Identificador copiado." for the copy |

## Responsive

360 px as above. From 768 px the table shows its three columns and the menu.

## Accessibility

- Table `caption` "Lista de balanças"; the first column is the link; the actions column header is the hidden text "Ações"; each menu button is named "Ações de {nome}".
- "Você" is a word in a badge. "Ex-membro" is a word with an icon, not a color. After a removal, focus goes to the page heading. The copy button announces "Identificador copiado." politely.
- "Nenhum ticket ainda" is text, and a date has the unit of its words ("14/10/2026 09:12"), right-aligned.

## Acceptance criteria covered

None (no feature spec). Derived from `weighing`: `list` is ordered by `name, id`; owner or `scale:read` lists; `remove` is a soft delete and the scale stops accepting tickets, with its tickets and aliases kept; the name is unique among scales not removed; a scale carries its responsible's name and the arrival of its latest ticket.

## Open points

- The module has no rule for a scale that goes quiet: the list shows the date and nothing more (Q71 in `design-system.md`, 14.2).
- Nothing in this screen is assumed: the route, the parameters, and the fields are the module's own (Q24 and Q32 are in 14.1). The module is in `backend/openapi.json`.
