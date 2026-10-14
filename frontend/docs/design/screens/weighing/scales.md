# Balanças

**Route:** `/balanca/balancas` · **Layout:** App · **Users:** the owner or manager (sets up the weighing), the office clerk; read-only for anyone with only `scale:read` · **Permission to open:** owner or `scale:read` · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/CLAUDE.md` (Scale, Import, Alerts, Usecases: Scale register / get / list / update / remove). Patterns: `design-system.md` 6.1, 6.5, 6.6, 8, 9.

## Purpose

See the company's scales and open, remove, or register one. A scale is a physical scale with its own automation next to it: the automation reads the scale and sends each finished ticket to the system, naming the scale it reads. Each scale has its own registry of producers, products, and discounts, so the same code can mean different things in two scales.

Each scale also has a **responsible**: the member who is warned by WhatsApp when tickets stay more than 24 hours without reaching the stock. The list shows who that is, so the owner can see at a glance that every scale has someone watching it.

A company usually has one to three scales, so the list is short: no filters, no search.

## Layout

```
+------------------------------------------------------------------------------+
| Balanças                                                 [ + Nova balança ]  |
| 2 balanças                                                                   |
| Cada balança tem a sua automação, que envia os tickets dela. O responsável   |
| recebe o aviso quando tickets ficam parados esperando vínculo.               |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Nome                       Responsável                              [..] | |
| |--------------------------------------------------------------------------| |
| | Balança da matriz          Ana Souza                                [..] | |
| | Balança da filial          Luan Dias (Você)                         [..] | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Phone (360 px): list rows: the name as a link, "Responsável: Ana Souza" below in `text-muted-foreground`, the actions button at the top right. The primary button "Nova balança" goes under the title, full width.

## Components

`PageHeader`, `DataTable` (with `mobileRow`), `Badge` (outline, "Você"), `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | a link to `/balanca/balancas/{id}` (also for the member who can only read: that page is then read-only) | left | `name` |
| Responsável | the member's name; the outline `Badge` "Você" when it is the viewer; "—" when the response has none | left | `responsible.name` (embedded, Q24) |
| (Ações) | `MoreHorizontal` menu | right | — |

The order is the API's (`name, id`). The list asks for `per_page=100` and shows the pager only past 100 (6.1).

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Editar (or "Ver" without `scale:update`) | always | goes to `/balanca/balancas/{id}` |
| Ver tickets | owner or `ticket:read` | goes to `/balanca/tickets?balanca={id}` |
| Ver códigos | owner or `participant_alias:read` | goes to `/balanca/codigos/participantes?balanca={id}` |
| Copiar identificador | always | copies the scale's id for the automation; toast "Identificador copiado." |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=scale&registro={id}` |
| Remover | owner or `scale:delete`; after a `Separator`, `text-destructive` | `ConfirmDialog` then `DELETE /scales/{id}` |

**Remover confirmation (`simple`):** title "Remover a balança {nome}?"; text "Ela deixa de aceitar tickets: a automação desta balança passa a ser recusada. Os tickets e os códigos dela continuam no sistema. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Balança removida." and the list reloads.

Purging a scale (owner only, only for one without tickets) has no screen (Q11).

## Actions

| Action | What it does | Call |
|---|---|---|
| Nova balança (`scale:create`) | goes to `/balanca/balancas/nova` | none |
| Open the list | loads the scales | `GET /scales?page=1&per_page=100` (weighing, scale list) |
| Remover | the confirmation above | `DELETE /scales/{id}` (weighing, scale remove) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 3 skeleton rows (3 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no scale yet | `Empty` with icon `Scale`, title "Nenhuma balança cadastrada", text "Cadastre cada balança da companhia. A automação que lê a balança envia os tickets dela, e cada balança tem os seus próprios códigos de produtos e participantes.", button "Cadastrar balança" (only with `scale:create`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Removing | the dialog's confirm button "Removendo…" |
| Success | toast "Balança removida."; "Identificador copiado." for the copy |

## Responsive

360 px as above. From 768 px the table shows both columns and the menu.

## Accessibility

- Table `caption` "Lista de balanças"; the first column is the link; the actions column header is the hidden text "Ações"; each menu button is named "Ações de {nome}".
- "Você" is a word in a badge. After a removal, focus goes to the page heading. The copy button announces "Identificador copiado." politely.

## Acceptance criteria covered

None (no feature spec). Derived from `weighing`: `list` is ordered by `name, id`; owner or `scale:read` lists; `remove` is a soft delete and the scale stops accepting tickets, with its tickets and aliases kept; the name is unique among scales not removed.

## Open points

- A scale's "last ticket received" would tell the owner at a glance that its automation is alive (a scale that stopped sending looks the same as a quiet day). It is not in the docs (Q32).
- The responsible's name comes embedded in the list (Q24).
