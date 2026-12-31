# Aplicações

**Route:** `/lavoura/aplicacoes` · **Layout:** App · **Users:** the farm manager (on the phone: registers what was used in each talhão and checks it reached the stock), the owner (when each application was made and what it cost), the office clerk · **Permission to open:** owner or `field_application:read`; the actions need `field_application:create` (lançar de novo; with `harvest:read`, `field:read` and `product:read`, register) and `field_application:delete` (cancel) · **Company kind:** farm only

Rules: `backend/crates/farming/docs/applications.md` (The stock, Application, ApplicationItem, Usecases, Routes, Errors). Feature: `docs/product/features/fields.md` (slice 2: AC-10 to AC-19). Contract: `/field-applications` (`farming_application_list`, `_cancel`, `_resend`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.9, 6.12, 6.13, 6.16, 7.1, 8, 9.

## Purpose

The farm's record of what was applied, where, and when. An application takes products from the farm's own stock, at their average cost, and puts that cost on the talhão. The list is the home of the Lavoura group for the person who registers them: the newest comes first, the safra in progress is already chosen, and the button to register is at the top.

Each application leaves the stock in a moment after it is saved, because the stock is another module that answers by itself. The list tells where each one stands (6.9) and counts the ones the stock refused, because a refused application took nothing from the stock and needs a person.

An application is never edited or deleted: a mistake is **canceled** and registered again (F7). The canceled one stays listed with its items, as history, and does not count in the talhão's cost.

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Aplicações                                                              [ + Registrar aplicação ]    |
| 42 aplicações                                                                                        |
| O que foi aplicado em cada talhão e quando. Os produtos saem do estoque da fazenda e o custo vai     |
| para o talhão.                                                                                       |
|                                                                                                      |
| (!) Aplicações que precisam de você                                                                  |
|     2 aplicações foram recusadas pelo estoque e nada saiu dele.                  [ Ver aplicações ]  |
|                                                                                                      |
| [ Safra: Soja 2025/26 v ] [ Talhão: Todos v ] [ Produto: Todos v ] [ Situação: Todas v ]             |
| [ Período: Todo o período v ]                                                       Limpar filtros   |
| +--------------------------------------------------------------------------------------------------+ |
| | Aplicação                       Quando         Produtos                  Custo   Situação    [..]| |
| |--------------------------------------------------------------------------------------------------| |
| | Talhão A · Soja 2025/26     10/11/2025        Disperse, Paxeo e mais 3  R$ 2.500,00 [Lançada no estoque] | |
| | Paraúna · Pulverização      a 11/11/2025                                                         | |
| | Talhão B · Soja 2025/26     08/11/2025        Ureia 46%                      —  [Recusada pelo estoque] | |
| | Paraúna · Adubação                                                                                | |
| | Talhão A · Soja 2025/26     02/11/2025        Disperse                R$ 500,00  [Cancelada]      | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–20 de 42      Linhas por página [20 v]                          < Anterior 1 2 3 Próxima >          |
+------------------------------------------------------------------------------------------------------+
```

The first column carries two lines: the talhão and the safra as the link to `/lavoura/aplicacoes/{id}`, and below it, in `text-muted-foreground`, "{propriedade} · {operação}" (each only when it exists). "Quando" is the start date and, under it, "a {data final}" when the application ended on another day.

Phone (360 px): "Safra" inline and a "Filtros (n)" button for the rest. Each application is a list item:

```
+--------------------------------+
| Talhão A · Soja 2025/26     [..]|
| Pulverização · Paraúna          |
| 10/11/2025 a 11/11/2025         |
| Disperse, Paxeo e mais 3        |
| R$ 2.500,00                     |
| [Lançada no estoque]            |
+--------------------------------+
```

The link is a 44 px target, the actions button is at the top right, the situation badge is at the bottom. "Registrar aplicação" goes under the title, full width, as the page's one `default` button.

## Components

`PageHeader`, `Alert` (`warning`, the attention strip, 6.16), `FilterBar` (`HarvestSelect`, `FieldCombobox`, `ProductCombobox`, `Select`, `PeriodFilter`, "Limpar filtros", the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (6.9, the stock situations), `Money`, `DateTime` (date only), `DropdownMenu`, `CancelApplicationDialog` (the `ConfirmDialog` of `application.md`), `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## The attention strip

An `Alert` (`warning`, `role="status"`) between the header and the filters, title "Aplicações que precisam de você", one line:

| Line | Shown when | Text | Button |
|---|---|---|---|
| Refused | the count is above 0 and the list is not already filtered to Recusada | "{n} aplicações foram recusadas pelo estoque e nada saiu dele." ("1 aplicação foi recusada pelo estoque e nada saiu dele.") | "Ver aplicações" (sets `situacao=rejected`, `safra=todas`, and `periodo=todos`) |

The count is `GET /field-applications?stock_status=rejected&per_page=1`, `meta.total`, of the whole company, whatever the filters say. A failed count draws no strip; the list works. The strip never says anything was delivered (6.16).

## Filters

The default view is the safra in progress (the one that started last, when more than one contains today; else the latest safra), every talhão, every situation, no period, newest first (`started_on` descending, then registration), 20 per page. The safra is chosen by default so the farm manager opens the list and already sees this season; "Todas as safras" is one option away.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Safra | "Safra: Soja 2025/26" | `HarvestSelect` (6.12) with the first option "Todas as safras" | `safra` (the id, or `todas`) | `harvest_id` |
| Talhão | "Talhão: Todos" | `FieldCombobox`, first option "Todos os talhões" | `talhao` (the id) | `field_id` |
| Propriedade | "Propriedade: Todas". **Shown only when the company has at least one propriedade** | Todas as propriedades; the propriedades by name | `propriedade` (the id) | `property_id` |
| Produto | "Produto: Todos" | `ProductCombobox`, first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Situação | "Situação: Todas" | Todas; Aguardando o estoque (`requested`); Lançada no estoque (`posted`); Recusada pelo estoque (`rejected`); Cancelando no estoque (`reversal_requested`); Cancelada (`canceled`) | `situacao` (the API's value) | `stock_status` |
| Período | "Período: Todo o período" (accessible name, 6.2) | the presets of 6.2 plus "Todo o período"; default Todo o período; on `started_on` | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included) |

A change goes back to page 1. "Limpar filtros" puts the safra back to its default and clears the rest. A page opened from a link names its filters (`talhao`, `safra`, `situacao`) and the safra it does not name keeps its default, except the strip's link, which sends `safra=todas`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Aplicação | "{talhão} · {safra}" as a link to `/lavoura/aplicacoes/{id}`; below it "{propriedade} · {operação}". A name that came `null` reads "Talhão removido" or "Safra removida" in `text-muted-foreground` | left | `field_name`, `harvest_name`, `property_name`, `operation` |
| Quando | `started_on`; below it "a {ended_on}" when it ended on another day | right, `tabular-nums` | `started_on`, `ended_on` |
| Produtos | the first two product names, then "e mais {n}" ("Disperse, Paxeo e mais 3"); hidden below 1024 px (it joins the item's text) | left | `items[].product_name` |
| Custo | the sum of the items' `cost`, `Money`; "—" with the hidden text "ainda sem custo" while the application is waiting or refused (no cost yet); for a canceled one, the cost it had, in `text-muted-foreground` | right, `tabular-nums` | `items[].cost` |
| Situação | the badge of 6.9 | left | `stock_status` |
| (Ações) | `MoreHorizontal` menu | right | — |

The situations (the words of 6.9, to be added there): **Aguardando o estoque** (`info`, `Hourglass`), **Lançada no estoque** (`success`, `CheckCircle2`), **Recusada pelo estoque** (`destructive`, `XCircle`), **Cancelando no estoque** (`info`, `Hourglass`), **Cancelada** (`outline` neutral, `Ban`). The icons of the transitional ones are static.

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Ver aplicação | always | goes to `/lavoura/aplicacoes/{id}` |
| Lançar de novo | the situation is Recusada, and owner or `field_application:create` | calls `resend` (below) |
| Cancelar aplicação | the situation is Lançada or Recusada, and owner or `field_application:delete`. With the situation Aguardando or Cancelando it is shown disabled with the second line "Aguardando o estoque." (the API refuses with `application_awaiting_stock`); with Cancelada it is not shown | opens the confirmation of `application.md` |
| Ver o talhão na safra | owner or `field:read` | goes to `/lavoura/plantios/{planting_id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=application&registro={id}` |

The menu button is named "Ações da aplicação de {data} no {talhão}".

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar aplicação (`field_application:create`, `harvest:read`, `field:read` and `product:read`: its form asks for them) | goes to `/lavoura/aplicacoes/nova` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /field-applications?page=&per_page=&harvest_id=&field_id=&property_id=&product_id=&stock_status=&from=&to=` (`farming_application_list`) → `{ data: [{ id, planting_id, field_name, property_name, harvest_name, started_on, ended_on, applied_area_m2, operation, stock_status, stock_rejection, items: [{ product_name, product_unit, quantity, cost }], created_at }], meta }` |
| Lançar de novo | the row's button is replaced by a `Spinner` for the call; on 200 the application is Aguardando again, toast "Aplicação enviada de novo ao estoque.", and the list reads again. A 422 `insufficient_stock` ("Saldo insuficiente de Disperse no estoque.") is a toast with the API's message and "Registre a entrada do produto e tente de novo." in the same toast's description; `application_not_resendable` is a toast and the list reads again | `POST /field-applications/{id}/resend` (`farming_application_resend`) |
| Cancelar aplicação | the confirmation; on success the toast and the list reads again | `POST /field-applications/{id}/cancel` (`farming_application_cancel`) |
| Limpar filtros | see Filters | same list call |

A list does not poll (6.13): it reads again when the window regains focus. An application that was Aguardando when the list loaded settles on the next read; the page of the application polls.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone); the table waits for the strip's count, so nothing moves under the finger |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, none yet | `Empty` with icon `SprayCan`, title "Nenhuma aplicação registrada", text "Registre o que foi aplicado em cada talhão. Os produtos saem do estoque da fazenda e o custo vai para o talhão.", button "Registrar aplicação" (only with the permissions of the action) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma aplicação corresponde aos filtros escolhidos. Confira a safra, o talhão e o período, ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (grain merchant) | `NotAvailableState` |
| Success | toasts of the actions above |

## Responsive

360 px as above. The pager is shown only past 20 applications (6.1). From 768 px the table shows all its columns but "Produtos"; from 1024 px, all.

## Accessibility

- Table `caption` "Lista de aplicações"; the first column is the link; the situation is a word in a badge with an icon, never color alone.
- The result count is announced politely after a filter changes; the strip is a `role="status"` region. Focus after a cancel goes to the page heading.
- Dates are real text ("10/11/2025 a 11/11/2025" on phones, never two lines that read as two dates).

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-10** (an application registered from 10/11/2025 to 11/11/2025 appears with its dates and, once lançada, its cost), **AC-13** (a refused application is listed as "Recusada pelo estoque", counted by the strip, and "Lançar de novo" works once the stock has the product), **AC-16** (a canceled application stays listed, as "Cancelada", with its items; "Cancelar aplicação" is not offered while the stock has not answered), **AC-18** (the list is newest first), **AC-29** (`field_application:read`, `:create`, `:delete`).

## Open points

- Whether the list items carry the `items` (names, quantities, costs) or only the totals is confirmed when the API is built; the column "Produtos" and the cost need them. If the list omits them, "Produtos" shows "{n} produtos" and the cost comes from the application's page.
- The list has no totals: the cost per talhão is in `planting.md` and `harvest-comparison.md`.
- `entidade=application` in the audit link is the entity name of `farming.application.*`; it is confirmed against the audit filter's list.
