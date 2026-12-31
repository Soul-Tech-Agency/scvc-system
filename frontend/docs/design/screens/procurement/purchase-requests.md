# Pedidos de compra

**Route:** `/comercial/compras/pedidos`, the second tab of the sidebar entry "Compras" (group Comercial; see "The tabs of Compras") · **Layout:** App · **Users:** the employee who asks (farm manager, workshop, office), the buyer (office clerk), the approver (owner), the financial clerk (the "Falta lançar" queue), the owner or manager (what was bought and what it cost) · **Permission to open:** owner or `purchase_request:read`; the actions need `purchase_request:create`, `purchase_request:update`, `purchase_request:delete`, `quote:*`, `purchase_approval:create`, `title:create`, and `input_purchase:create` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/procurement/CLAUDE.md` (Statuses, This module's permissions, Routes), `backend/crates/procurement/docs/requests-and-quotes.md` (PurchaseRequest, Routes, Usecases), `backend/crates/procurement/docs/choosing-and-buying.md` (The lifecycle, Settings, The expense). Feature: `docs/product/features/purchase-requests-and-quotes.md`. Contract: the module as it will be built (operation ids `procurement_purchase_request_*`, confirmed against `openapi.json` when the backend exists). Patterns: `design-system.md` 6.1, 6.2, 6.6, 6.9, 6.16 (attention strip), 7.1, 7.4, 8, 9.

## Purpose

The home of the area: every purchase request of the company, newest first, with where each one stands (waiting for a quote, being quoted, waiting for approval, bought, canceled), what it was quoted at, what was paid, and which bought requests still miss their expense in the finance module ("Falta lançar").

The list is where four different people start their day, so it opens on what is still open and the strip above the filters says what needs the person who is looking:

- the **employee** who asked finds his request and its situation (he may not see prices at all, see "Without price permission");
- the **buyer** finds what needs a quote, a store, or a new store after a "Não aprovado", and marks a small purchase straight away, without any quote (quotes are optional);
- the **approver** finds what waits for him;
- the **financial clerk** finds the bought requests without an expense.

A request is never removed: it is canceled with a reason and stays in the list under "Situação: Cancelado" and "Todas" (AC-14, AC-15).

## Layout

Desktop, a buyer who is also the owner, with approval turned on:

```
+------------------------------------------------------------------------------------------------------+
| Pedidos de compra                                      [ Configurações ]  [ + Novo pedido ]          |
| 17 pedidos                                                                                           |
| O que a companhia precisa comprar: quem pediu, o que cada loja cotou e onde foi comprado.            |
|                                                                                                      |
| (wheat) Grão (produtores)    (list) Pedidos de compra                                                |
|                              ==========================                                              |
|                                                                                                      |
| (!) Pedidos que precisam de você                                                                     |
|     2 pedidos esperam a sua aprovação.                                             [ Ver pedidos ]   |
|     Falta lançar a despesa de 1 pedido comprado.                                   [ Ver pedidos ]   |
|                                                                                                      |
| [ (lupa) Buscar por item ou número (12/2026)  (x) ]  [ Situação: Em andamento v ]  [ Período v ]     |
| [ Solicitado por: Todos v ]  [ Produto: Todos v ]                                   Limpar filtros   |
| +--------------------------------------------------------------------------------------------------+ |
| | Pedido                Item                      Situação                     Valor      Despesa  [..] | |
| |--------------------------------------------------------------------------------------------------| |
| | 014/2026              Óleo 15W40                [Aguardando aprovação]       R$ 270,00        —   [..] | |
| | 14/10/2026 · Zé       2 Galão                                                Loja C, cotação          | |
| | 013/2026              Solda do eixo da carreta  [Em cotação]            a partir de R$ 180,00  —  [..] | |
| | 13/10/2026 · Marcelino  1 Serviço                                            2 lojas                  | |
| | 012/2026              Cimento CP-II 50 kg       [Comprado] [Falta lançar]    R$ 410,00        —   [..] | |
| | 12/10/2026 · Zé       10 Saco                                                Loja B, cotação          | |
| | 011/2026              Lâmpadas de LED           [Comprado] [Falta lançar]    R$ 85,00         —   [..] | |
| | 11/10/2026 · Zé       6 Unidade                                              Mercado Z, sem cotação   | |
| | 010/2026              Disco de corte 7"         [Cancelado]                       —           —   [..] | |
| | 10/10/2026 · Zé       5 Peça                                                                          | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–17 de 17                                                                                           |
+------------------------------------------------------------------------------------------------------+
```

The first column carries two lines: the number as the link to the request (`012/2026`), and below it, in `text-muted-foreground`, "{data do pedido} · {quem pediu}". "Item" carries the item and below it the quantity with its unit ("10 Saco", "2,5 Metro"). "Situação" is the badge (6.9 addition below) and, beside it, the mark "Falta lançar" or "Despesa desfeita". "Valor" and "Despesa" are right-aligned money; "Valor" has a second line that says where the value comes from ("Loja B, cotação", "{n} lojas", or "Mercado Z, sem cotação" for a purchase marked without any quote). Between 768 and 1023 px "Valor" and "Despesa" share one cell (Valor on top, Despesa under it).

Phone (360 px): the search, the situation, and the period inline; "Solicitado por" and "Produto" inside the "Filtros" sheet. Each request is a list item:

```
+--------------------------------+
| 012/2026                    [..]|
| Cimento CP-II 50 kg            |
| 10 Saco · Zé · 12/10/2026      |
| Pago: R$ 400,00 · Loja B,      |
| cotação de R$ 410,00           |
| [Comprado] [Falta lançar]      |
+--------------------------------+
```

The number is the link (44 px target), the menu button is at the top right, the badges are last. The money line says what was bought and, once the expense exists, its state, in the words of the feature: before the expense, "Loja B, cotação de R$ 410,00"; after it, "Despesa lançada: R$ 400,00", "Pago em parte" or "Pago: R$ 400,00", then "· Loja B, cotação de R$ 410,00" (AC-22). A purchase marked without a quote reads "Agropecuária São José, R$ 380,00, sem cotação" and, with its expense, the state before the same words (AC-22a). A request in quotation reads "a partir de R$ 180,00 · 2 lojas". "Novo pedido" goes under the title, full width, as the one primary button.

## The tabs of Compras

The sidebar entry **Compras** (group Comercial, route `/comercial/compras`) is one screen with two tabs, by the user's decision ("keep it on the same screen, with the grain purchases highlighted"):

| Tab | Route | Spec | Shown to |
|---|---|---|---|
| **Grão (produtores)** | `/comercial/compras` (unchanged) | `screens/finance/purchases.md` | owner or `purchase:read` |
| **Pedidos de compra** | `/comercial/compras/pedidos` | this file | owner or `purchase_request:read` |

- **Two routes drawn as tabs, with `SectionNav` (5.2), not `Tabs` and not `?aba=`.** `Tabs` is for panels of one page and is not used to navigate between routes (5.1); `SectionNav` is the component for "links styled as underlined tabs for sibling routes", so the person sees one screen with two tabs and the system sees two pages. The reasons: each list keeps **its own state in the URL** (`busca`, `situacao`, `periodo`, `produto`, `pagina` mean different things in the two lists, and a `?aba=` would have to reset them at every change of tab, or mix them); the back button and a saved link go to the exact list; each page has its own `<title>` and its own `ForbiddenState`; the detail pages of a request nest under the tab (`/comercial/compras/pedidos/{id}`). Every existing link to the grain purchases (`/comercial/compras`, `/comercial/compras/nova`, `/comercial/compras/{id}`, `/comercial/compras/{id}/impostos`) keeps working, because nothing about them moves. The literal segments `pedidos` and `nova` come before the dynamic `{id}` of the grain purchase in the router.
- **Where it sits and how it looks.** Right under the `PageHeader` of each of the two pages, before the strip and the filters (3.5). A `nav` named "Tipos de compra"; the current tab has `aria-current="page"` and the underline. Each tab has an icon (16 px) and its word: `Wheat` and "Grão (produtores)", `ClipboardList` and "Pedidos de compra".
- **The grain tab is the highlighted one**, as the main business: it is first, it is where the sidebar entry lands for who may read it, and its label is `font-semibold` and keeps its `Wheat` icon in `text-foreground` even when the other tab is the current one (the "Pedidos de compra" tab is regular weight and `text-muted-foreground` until it is current). The highlight is weight, order, and the icon, never a second brand color: the grain amber stays the sidebar's marker only (2.1).
- **Who sees which tab.** A member who may read only one of the two sees the page of that one and **no** `SectionNav` (a tab bar with a single tab says nothing). The sidebar entry shows when either permission is held (`purchase:read` or `purchase_request:read`) and opens the first tab the member may read, as "Códigos da balança" does. A direct link to `/comercial/compras` (the grain tab) by a member who holds only `purchase_request:read` redirects to `/comercial/compras/pedidos` (decided) instead of showing `ForbiddenState`. The redirect is on the client: the page shows its loading state, then replaces the entry (`router.replace`), so the back button does not return to the grain URL and loop. The sidebar entry never sends this member to the grain URL; the redirect exists only for typed or saved links. On a **farm** there is no grain tab: the sidebar entry "Compras" goes straight to `/comercial/compras/pedidos`, no `SectionNav` is drawn, and the grain URL shows `NotAvailableState`. The inverse link (to the pedidos tab by a member with only `purchase:read`) shows `ForbiddenState`, since the grain tab is the entry's default.
- **Each tab has its own primary button** in its `PageHeader`: "Registrar compra" on the grain tab, "Novo pedido" on this one. They are never on the screen together.
- **The `h1` of each page is its own**: "Compras de grão" on the grain tab (as its spec says) and "Pedidos de compra" here, with the `<title>` equal to it, so the two pages never share a title (WCAG 2.4.2). The count under the title is of the page's list.
- **Phone (360 px):** the two tabs share the width, 50/50, at 44 px high; a label that does not fit wraps to two lines; nothing scrolls sideways.
- **Changes to `screens/finance/purchases.md`** (the grain tab): the same `SectionNav` under its `PageHeader` and the line in "Purpose" saying the list is the first tab of Compras; its rules, filters, and actions do not change. This is the only edit to a spec of a screen that slice 1 or 2 does not otherwise touch.

## Components

`PageHeader` (count, description, "Configurações" as an `outline` button with `Settings`, "Novo pedido" as the primary), `SectionNav` (the tabs of Compras), `Alert` (the attention strip, 6.16), `FilterBar` (`SearchInput`, `Select`, `PeriodFilter` with "Todo o período", a combobox of names, `ProductCombobox`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `StatusBadge` (the statuses and marks below), `Money`, `DateTime` (date only), `DropdownMenu`, `Dialog` (`quote-dialog.md`, `approval-dialog.md`, `cancel-and-undo-dialogs.md`, all opened from the row menu), `Empty`, `Skeleton`, `Button`, `RequirePermission`. Local to `features/procurement`: `RequestStatusBadge` (a `StatusBadge` with the table below).

## The statuses as badges

Every badge has an icon and the word (6.9, "Purchase requests"); this table repeats them with the API values the filter sends.

| Situation | API value (`status`) | Variant | Icon |
|---|---|---|---|
| Aguardando | `waiting` | `outline` neutral | `CircleDashed` |
| Em cotação | `quoting` | `info` | `Store` |
| Aguardando aprovação | `awaiting_approval` | `warning` | `Clock` |
| Aprovado | `approved` | `success` | `ThumbsUp` |
| Não aprovado | `rejected` | `destructive` | `XCircle` |
| Comprado | `bought` | `success` | `CheckCircle2` |
| Cancelado | `canceled` | `outline` neutral | `Ban` |

Marks that sit beside the situation and never replace it: **Falta lançar** (`warning`, `FilePlus2`; `pending_expense` is true) and **Despesa desfeita** (`secondary`, `Undo2`; the expense's `recorded` is `false`, which is also "Falta lançar", so the two marks never show together: "Despesa desfeita" wins). "Falta lançar" and "Despesa desfeita" are drawn only for a member who is an owner or holds `quote:read`, `title:create`, or `input_purchase:create` (the people who deal with money: a requester sees "Comprado" and nothing about the expense). The statuses "Aguardando aprovação", "Aprovado", and "Não aprovado" exist whatever the setting is (AC-11): a request keeps its status when the owner turns approval off.

## Filters

The default view is **Em andamento**: every request that is not yet bought and not canceled (Aguardando, Em cotação, Aguardando aprovação, Aprovado, Não aprovado), with no period, newest number first (the API's order: year, then sequence, both descending), 20 per page. The bought and the canceled ones are one choice away. Why: the people who open this screen came to do something, and what is finished only gets in the way; the "Falta lançar" queue has its own line in the strip and its own option.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Busca | placeholder "Buscar por item ou número (12/2026)"; hidden label "Buscar pedidos" | free text; finds the requests whose item contains the term, or whose number is the term (`12/2026` finds `012/2026`) | `busca` | `search` |
| Situação | "Situação: Em andamento" | **Em andamento** (default; sends the five open statuses); **Todas** (no `status`); **Falta lançar** (sends `pending_expense=true`, no `status`; only for who sees the mark above); then, after a `Separator`, one status each: Aguardando (`waiting`), Em cotação (`quoting`), Aguardando aprovação (`awaiting_approval`), Aprovado (`approved`), Não aprovado (`rejected`), Comprado (`bought`), Cancelado (`canceled`). The three approval statuses are listed only while the company requires approval (`GET /procurement/settings`), or when the URL already names one | `situacao` (`em-andamento`, `todas`, `falta-lancar`, or the API's value) | `status` (comma-separated, one or more: `status=waiting,quoting`), `pending_expense` |
| Período | "Período: Todo o período"; on `requested_on` | the presets of 6.2 plus "Todo o período" (default); "Mês passado" included | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included) |
| Solicitado por | "Solicitado por: Todos" | a combobox over `GET /purchase-requests/person-names?search=` (the distinct names of who asked or bought, at most 20, alphabetical); first options "Todos" and, for a logged member, "Meus pedidos ({nome})" (the member's own name, so the typed name has to be the same one: the suggestions are what keeps it so); no free text: the filter takes an exact name | `solicitante` (the name) | `requested_by` |
| Produto | "Produto: Todos" | `ProductCombobox`, first option "Todos os produtos"; the requests that name that stock product | `produto` (the id) | `product_id` |

- Choosing "Falta lançar" and then another situation replaces it (one control, so the two never conflict: `pending_expense` only exists on a bought request).
- A change in any filter or in the search goes back to page 1. "Limpar filtros" puts the situation back to Em andamento and the period to Todo o período.
- The search is not turned off during the typing (it is not a whole-value search: it also looks inside the item); the pager and the count follow it.
- A link from the shell, the strip, or another page (`situacao=falta-lancar`) opens with `periodo=todos`.
- The URL carries a typed name in `solicitante` (a person's name, with no subject: Pending 1 in `procurement/CLAUDE.md`). It is not logged by the screen. `security-qa` decides whether it should stay out of the URL.

## The attention strip

Between the header and the filters (6.16), title "Pedidos que precisam de você". One line per kind of case, **only for the member who can act on it**, shown when the count is above 0 and the list is not already filtered to that situation. Counts are of the whole company, whatever the filters say.

| Line | Shown to | Text | Button |
|---|---|---|---|
| Waiting for approval | owner or `purchase_approval:create` | "{n} pedidos esperam a sua aprovação." ("1 pedido espera a sua aprovação.") | "Ver pedidos" (sets `situacao=awaiting_approval`, `periodo=todos`) |
| Approved, not bought | owner or `quote:update` | "{n} pedidos aprovados esperam a compra." ("1 pedido aprovado espera a compra.") | "Ver pedidos" (`situacao=approved`) |
| Not approved | owner or `quote:update` | "{n} pedidos não foram aprovados e esperam outra loja." ("1 pedido não foi aprovado e espera outra loja.") | "Ver pedidos" (`situacao=rejected`) |
| Falta lançar | owner, or `title:create`, or `input_purchase:create` | "Falta lançar a despesa de {n} pedidos comprados." ("Falta lançar a despesa de 1 pedido comprado.") | "Ver pedidos" (`situacao=falta-lancar`) |

Each count is `GET /purchase-requests?status=…&per_page=1` (or `pending_expense=true`) and reads `meta.total`. The strip is what the person finds when he opens the screen; the notices (see Open points) are what tell him to open it. A failed count leaves its line out; the list works. The table waits for the counts before leaving its skeleton, so the page does not move under the finger.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Pedido | `number` (`012/2026`) as the link to `/comercial/compras/pedidos/{id}`; below it "{data} · {quem pediu}" | left | `number`, `requested_on`, `requested_by` |
| Item | `item`; below it the quantity and the unit ("10 Saco", "2,5 Metro": up to 3 decimals without trailing zeros, decimal comma); a stock product adds the small `Package` icon with the hidden text "Produto do estoque" | left | `item`, `quantity`, `unit`, `product_id` |
| Situação | the badge, then the mark "Falta lançar" or "Despesa desfeita" | left | `status`, `pending_expense`, `expense.recorded` |
| Valor | `Money` of the store chosen or bought (`choice.amount`); below it "{loja}, cotação" when the store came from a quote, or "{loja}, sem cotação" when it was typed at the choice or at the purchase (`choice.quote_id` is `null`). While no store is chosen and there are quotes, "a partir de {R$}" in `text-muted-foreground` (the lowest total) with "{n} lojas" ("1 loja") below; "—" without quotes and no choice, and when canceled. Not drawn without `quote:read` | right, `tabular-nums` | `choice.amount`, `choice.store_name`, `choice.quote_id`, `lowest_total`, `quotes_count` |
| Despesa | "Despesa lançada: {R$}" while `expense.payment` is `open` or `null`, "Pago em parte" when `partial`, "Pago: {R$}" when `paid`; "—" when none; "Despesa desfeita" in `text-muted-foreground` when `recorded` is `false`. Not drawn without `quote:read` | right, `tabular-nums` | `expense.amount`, `expense.recorded`, `expense.payment` |
| (Ações) | `MoreHorizontal` menu | right | — |

For a request bought and then undone, "Valor" reads again as a request in quotation (or "—" when it has no quote). A name the other module no longer finds is not shown here (the list shows no product names).

## Row actions

The menu button is named "Ações do pedido {número}" ("Ações do pedido 012/2026"). Each item shows only when the member may do it and the status allows it (section 8).

| Item | Visible when | What it does |
|---|---|---|
| Ver pedido | always | goes to the request |
| Adicionar cotação | owner or `quote:create`; status Aguardando, Em cotação, or Não aprovado | opens the dialog of `quote-dialog.md`; the quantity and the unit come from the row |
| Marcar compra sem cotação (the company does not require approval), Escolher loja sem cotação (it does), or Compra sem cotação (it does from an amount on) | owner or `quote:update`; status Aguardando or Não aprovado, and the request has no quote (`quotes_count` is 0) | opens the dialog of `choose-buy-dialog.md` in its "sem cotação" face: the store and the value are typed, and the bill may be created too; the item and the quantity come from the row |
| Aprovar; Não aprovar | owner or `purchase_approval:create`; status Aguardando aprovação | opens the dialog of `approval-dialog.md` with what the row carries (`choice`) |
| Lançar despesa | `pending_expense` and the member may register that expense (`expense-from-request.md`) | goes to the finance form of the suggested kind with the request (an input purchase for a stock product, a payable otherwise; the other kind is a button on the request's page) |
| Editar | owner or `purchase_request:update`; not Cancelado | goes to the edit page |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=purchase_request&registro={id}` |
| Cancelar pedido | owner or `purchase_request:delete`; any status but Comprado and Cancelado; after a `Separator`, `text-destructive` | opens the dialog of `cancel-and-undo-dialogs.md` |

Choosing a quoted store, marking a quoted purchase, and undoing them are not in the row menu: they need the prices side by side, so they live on the request's page. The one exception is the purchase typed without any quote, which has no prices to compare and is the fast path for a small purchase.

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo pedido (`purchase_request:create`) | goes to `/comercial/compras/pedidos/novo` | none |
| Configurações | goes to `/comercial/compras/pedidos/configuracoes` | none |
| Open the list; search; filter; page | changes the URL, then the query | `GET /purchase-requests?page=&per_page=&status=&pending_expense=&from=&to=&requested_by=&product_id=&search=` (`procurement_purchase_request_list`); the answer is `{ data, meta: { page, per_page, total } }` |
| The attention strip | up to four counts | `GET /purchase-requests?status=…&per_page=1`, `GET /purchase-requests?pending_expense=true&per_page=1` |
| The status options | reads whether the company requires approval | `GET /procurement/settings` (`procurement_settings_get`; any member) |
| The "Solicitado por" options | suggestions as the person types, debounced 300 ms | `GET /purchase-requests/person-names?search=` |
| Row actions | as above | see each dialog's spec |

After a row action the list, the count, and the strip are fetched again. The API sends the list in the order of the number; the screen never sorts. An unknown `status` is a 422 `invalid`; the screen sends only the values of its own controls, so it would be a defect and shows as a toast.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone). The strip's place stays empty until its counts arrive; the table waits for them too |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, the company has no request | `Empty` with icon `ClipboardList`, title "Nenhum pedido de compra ainda", text "Aqui ficam os pedidos de quem precisa de algo para a lavoura, a oficina ou o escritório, o que cada loja cotou e onde foi comprado.", and, only with `purchase_request:create`, the button "Novo pedido". Known when the default filters return none and the same call without filters (`per_page=1`) also returns none |
| Empty, default view | `Empty` with icon `ClipboardList`, title "Nenhum pedido em andamento", text "Todos os pedidos foram comprados ou cancelados. Veja-os em “Situação: Todas”.", buttons "Ver todos" (sets `situacao=todas`) and, only with `purchase_request:create`, "Novo pedido" |
| Empty, "Falta lançar" | `Empty` with icon `CheckCircle2`, title "Nenhuma despesa para lançar", text "Todo pedido comprado já tem a despesa lançada no financeiro.", button "Ver todos" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum pedido corresponde à busca e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Error in a strip count | that line is not drawn; the list works |
| No permission | `ForbiddenState` |
| Not available | the company's kind does not serve the module: `NotAvailableState` (6.7) |
| Without price permission | the list works with the columns "Valor" and "Despesa" absent (the phone item loses its money line); the strip has no line for the buyer; the situation "Falta lançar" is absent from the select unless the member also deals with money |
| A picker without permission | "Produto" is replaced by "Você não tem permissão para ver os produtos."; the other filters keep working |
| Success of a row action | the toast of that action and the refreshed list |

## Responsive

360 px as above. From 768 px the table shows its columns; between 768 and 1023 px "Valor" and "Despesa" share one cell. The pager is the phone version on phones. The three filters beyond the search, the situation, and the period are in the "Filtros" sheet (6.2).

## Accessibility

- Table `caption` "Lista de pedidos de compra"; the first column is the link; the actions column header is the hidden text "Ações".
- The situation is a word with an icon, and so are "Falta lançar" and "Despesa desfeita"; "a partir de" is text, not a tooltip. Every money value carries "R$".
- The result count is announced politely after a filter changes ("17 pedidos"). The strip is `role="status"`.
- A request number is read as written ("zero doze barra dois mil e vinte e seis" by the screen reader's own rules); the link's name is "Pedido 012/2026" (hidden prefix "Pedido ") so a list of links is not a list of bare numbers.
- The select "Situação" keeps its approval options out of the tab order when they are not listed; the combobox "Solicitado por" has the search label "Buscar quem pediu" and announces "1 nome" / "{n} nomes".

## Slice 1 and slice 2

The feature ships in two slices. Until slice 2 is built every bought request is "pending an expense" for the API (`pending_expense` is true and `expense` is `null`), so the screens of slice 1 **do not draw anything about the expense**: that is what "Between the slices" in the feature says. The frontend of slice 1 leaves out, and the frontend of slice 2 adds:

| Where | Slice 2 only |
|---|---|
| This list | the option "Falta lançar" of "Situação"; the marks "Falta lançar" and "Despesa desfeita"; the column "Despesa" (and the expense's state in the phone item); the strip line "Falta lançar"; the row action "Lançar despesa" |
| `purchase-request.md` | the section "A despesa" and the wait after `?despesa=lancada`; the mark in the header; the disabled "Desfazer compra" with its reason (in slice 1 it is always enabled, there is no expense) |
| `choose-buy-dialog.md`, `cancel-and-undo-dialogs.md` | the words about "Falta lançar" in the consequences, and the `purchase_request_has_expense` state |
| `expense-from-request.md` and the "From a purchase request" sections of `screens/finance/title-form.md` and `input-purchase-form.md` | everything; and the "Pedido de compra" rows and the "Ver pedido" actions of `title.md`, `titles.md`, `input-purchase.md`, `input-purchases.md` |

The column "Valor", the whole detail page, the dialogs (including the purchase without a quote), the form, and the settings are slice 1.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (number `012/2026`, Aguardando) | the column "Pedido", the badge |
| AC-8, AC-9, AC-10, AC-11 (the statuses, "Falta lançar", the approval kept when the setting changes) | the badges, the situation filter, the strip |
| AC-14 (a canceled request stays, with its quotes) | "Situação: Cancelado" and "Todas"; the row menu has no way to remove |
| AC-15 (order, filters, search by item or by number) | Filters, Columns |
| AC-17 (a member without `quote:read` sees requests without prices) | "Without price permission" |
| AC-20 to AC-22, AC-24, AC-26 (the expense, "Cotado" and the expense's state, "Despesa desfeita", the button hidden without permission) | the columns "Valor" and "Despesa", the marks, the row action "Lançar despesa", the strip |
| AC-8a, AC-8c, AC-22a (a purchase or a choice without a quote; the expense's state with "sem cotação") | the column "Valor", the phone line, the row action "Marcar compra sem cotação" |
| AC-21a (either kind of expense; one suggested) | the row action "Lançar despesa" goes to the suggested kind; the other is on the request's page |

## Open points

- **The notices (the user's decision).** By WhatsApp, and by e-mail to whoever has one: the owners and the members with `purchase_approval:create` are told when a store is chosen (not whoever chose; nothing when nobody is left); whoever chose is told when it is approved or not (`Choice.chosen_by`; not when he decided it himself). The screens only promise that a notice **will be sent**, never that it arrived, as every screen that starts a message does (`design-system.md`, "Modules with no screen: notification"), and they name the recipient only when the response says who it is (`choice.chosen_by_name`). The texts are in `settings.md`, `choose-buy-dialog.md`, and `approval-dialog.md`.
- **"Meus pedidos"** compares the typed name with the member's name. If the employee types "Zé" on one day and "José" on another, he does not see all of his requests; the suggestions help but do not force. It depends on Pending 1 of the module (the typed names have no subject).
- The API takes `status` "one or more": the screen sends it comma-separated (`status=waiting,quoting`), and the API splits it on the comma (checked in `procurement/src/infra/http/purchase_request.rs`). The default "Em andamento" (five open statuses) relies on it; this is confirmed, no longer an expectation.
- The buttons of the strip are `outline` `sm`, so "Novo pedido" stays the one primary button of the page.
- The status options of the select are 10 in the longest case (approval on), above the 7 of 5.1; the list is a `Select` with a `Separator` because the statuses are short words that the clerk already knows, and the option "Em andamento" is what spares the multi-select.

## Shared pieces this module uses

The design system holds them; this module only names where it uses each and what it passes:

- **`NameInput`** (6.12, 5.2): "Loja" (`quote-dialog.md`), "Solicitado por" (`purchase-request-form.md`), and "Quem comprou" (`choose-buy-dialog.md`, `purchase-request-form.md`). The screen passes `suggest(term)`: `GET /purchase-requests/store-names?search=` for the store and `/person-names?search=` for the people, at most 20 names.
- **`QuantityInput` in decimal mode** (7.2): the quantity of a request, with the 22 `PurchaseUnit`s of `purchase-request-form.md` as the `units` prop and 3 places. The messages are those of 7.2.
- **`PartnerCombobox` with `typeFirst="supplier"` and `initialSearch`** (6.12): used by the two finance forms when they come from a request (`expense-from-request.md`).
- **`SectionNav`** with a highlighted item and an icon (5.2) and the entry "Compras" with two tabs (navigation, section 4): "The tabs of Compras" above.
- **The badges** of a request, its marks, and the marks of a quote (6.9, "Purchase requests"); the labels and the hint lines of `purchase_request`, `quote`, and `purchase_approval` (6.10); the attention strip (6.16); the optional `extra` notice of `ReverseMovementDialog` (5.2); the entity and action labels (`screens/audit/change-records.md`); the type Fornecedor and the parameters `nome` and `retorno` of the partner form (`screens/party/partner-form.md`); the folder `features/procurement`.
