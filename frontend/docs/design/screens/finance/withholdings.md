# Impostos retidos (as retenções do período)

**Route:** `/financeiro/impostos-retidos` · **Layout:** App · **Users:** the financial clerk (what to pay the government this month, what to hand the accountant), the owner · **Permission to open:** owner or `purchase:read`; the other tab ("Impostos cadastrados") needs `withholding_tax:read`; the link to the month's conta needs `title:read` · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/withholdings.md` (PurchaseWithholding, Competence, MonthlyWithholding, Undoing, The payable to the government, The due date, Usecases: purchase withholdings list, Routes), `docs/product/features/purchase-tax-withholding.md` (AC-14, AC-19 to AC-24), `docs/product/features/funrural-due-date.md` (AC-13, AC-14, DD-8; slice 5b). Patterns: `design-system.md` 3.5 (List, `SectionNav`), 6.1, 6.2, 6.9, 7.1, 7.3, 8, 9. The routes are the module's own, as documented; they are not in `openapi.json` yet, so the operation names below follow the module's pattern (`finance_purchase_withholding_list`) and are confirmed when the backend is built.

## Purpose

For a period, show every tax the company withheld from the producers' purchases, with the total of each tax, so the financial clerk knows what the month's DARF should be and the accountant gets what he declares. The list is a reading page: the way to change a withholding is the purchase (`purchase-withholding-form.md`), and the way to change what is withheld by default is the registry (`withholding-taxes.md`) and each producer's setting (`screens/party/producer-withholdings.md`).

What the page makes clear, because it is where the clerk looks when the numbers do not match:

- Each month's tax is **one conta a pagar to the government**, which grows with every purchase of the month (AC-19). The last column names the month (its **competência**, the month of the nota fiscal, not of the purchase) and the day the guide **vence**, and leads to the conta. A month can come to have more than one conta, and a conta can lose a purchase (#155): `guides-history.md`.
- The date shown is the conta's own: the earliest parcela still open, or the last one when all are paid (DD-8). A date the clerk moved by hand is the one shown.
- A purchase that was **undone after its month was paid** leaves its amount in that conta, marked **Revertido**, so the accountant compensates it by hand (AC-22). The system never takes it off another month by itself.
- A canceled withholding (its purchase was undone before the month was paid) is not listed: it already left the conta.

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Impostos retidos                                                                                     |
| O que a companhia reteve dos produtores nas compras de grão e paga ao governo.                       |
|                                                                                                      |
| Retenções   Impostos cadastrados                                                                     |
| ---------                                                                                            |
| [ Este mês v ] [ Período por: Competência v ] [ Imposto v ] [ Produtor v ] [ Situação v ]  Limpar filtros |
|                                                                                                      |
| Totais do período                                                                                    |
| +--------------------------------------------------------------------------+                         |
| | Imposto                      Retido no período          Revertido        |                         |
| | Funrural                         R$ 939,00               R$ 0,00         |                         |
| | PIS                              R$ 60,00                R$ 0,00         |                         |
| +--------------------------------------------------------------------------+                         |
|                                                                                                      |
| +--------------------------------------------------------------------------------------------------+ |
| | Compra     Produto  Valor da compra  Imposto           Retido     Situação    Competência e vencimento | |
| |--------------------------------------------------------------------------------------------------| |
| | Pedro      Soja     R$ 30.000,00     Funrural · 1,63%  R$ 489,00  [Retido]    Competência 11/2026 ·   | |
| | 10/11/2026                                                                    vence 18/12/2026     | |
| |                                                                               [Em aberto]          | |
| | Luiz       Milho    R$ 21.960,00     Funrural · 1,63%  R$ 357,95  [Revertido] Competência 10/2026 ·   | |
| | 25/10/2026                                                                    vence 19/11/2026     | |
| |                                                                               [Paga]               | |
| | Ana        Soja     R$ 12.000,00     Funrural · 1,63%  R$ 195,60  [Retido]    Competência 11/2026     | |
| | 02/11/2026                                                                                         | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–3 de 3                                                                                             |
|                                                                                                      |
| O que já foi retido de cada compra também está em Contas a pagar, na categoria “Impostos retidos”.   |
+------------------------------------------------------------------------------------------------------+
```

Between the `SectionNav` and the filters comes the block "Compras à espera de nota" (`missing-notes.md`), which these filters don't touch. Between the filters and the totals comes the block "Guias do período" (`guides-history.md`, section 1), which follows the period and the tax.

`SectionNav` ("Retenções" is current, `aria-current="page"`; "Impostos cadastrados" goes to `/financeiro/impostos-retidos/impostos`, drawn only with `withholding_tax:read`; with a single visible link it is not drawn). The totals sit in a small `Table` above the list: one row per tax that had something in the period (the API's `meta.totals`). The first column of the list has two lines: the producer's name as the link to the purchase and `purchased_on` below it in `text-muted-foreground`. "Imposto" is "{nome} · {percentual}%" with the rate the purchase copied. The last column, "Competência e vencimento", is the month's guide: the sentence "Competência {mm/aaaa} · vence {dd/mm/aaaa}" (the whole sentence is the link to the conta, with `title:read`) and its situation badge under it. The sentence breaks only at the "·": "Competência 11/2026" and "vence 18/12/2026" are each `whitespace-nowrap`. A row whose month has no conta (`title_id` null) shows "Competência {mm/aaaa}" only, as plain text, with no link and no badge. A row with a pending competence adds the mark described in "States and texts".

A **Revertido** row is not hidden or moved: it keeps its place by date, carries its badge, and the "Revertido" column of the totals counts it apart. When the totals have any revertido above zero, a line under the table explains it (see "States and texts").

Phone (360 px): the period and the situation inline, "Imposto" and "Produtor" in the "Filtros" sheet; the totals become one block per tax ("Funrural", then "Retido no período" and "Revertido" as pairs); each withholding is a list item:

```
+--------------------------------+
| Pedro                        [..]|
| 10/11/2026                      |
| Soja                            |
| Compra de R$ 30.000,00          |
| Funrural · 1,63%                |
| Retido R$ 489,00   [Retido]     |
| Competência 11/2026 ·           |
| vence 18/12/2026 [Em aberto]    |
+--------------------------------+
```

On the phone the month's block is the last item of the card and is a link of at least 44 px high (the sentence with a padded hit area); the badge sits beside it when it fits, under it when not. A row without a conta shows "Competência 11/2026" alone, and one with a pending competence has the mark under it.

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`PeriodFilter`, `WithholdingTaxSelect` (6.12), `Select`, `PartnerCombobox`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `Table` for the totals, `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Tooltip` (the pending mark), `Money`, `DateTime`, `DropdownMenu`, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is **this month** by **competência** (the API's default, `withholdings.md`, Routes), newest first, 20 per page. The API requires both dates, so the screen always sends them. A period by competência is read by month: the dates `from` and `to` select the competence months they fall in.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Este mês" | the presets of 6.2 (Hoje, Ontem, Últimos 7 dias, Últimos 30 dias, Este mês, **Mês passado**, Personalizado); **no "Todo o período"**; default Este mês | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`), both required |
| Período por | "Período por: Competência" | `Select`: Competência (default; `competence`); Data da compra (`purchased_on`). Helper under the closed control on the phone sheet: "Competência é o mês da nota fiscal." | `por` (`compra`; absent for Competência) | `period` |
| Imposto | "Imposto: Todos" | `Select` of the company's taxes (`GET /withholding-taxes?per_page=100`, needs `withholding_tax:read`), first option "Todos os impostos"; inactive ones are listed too, with "(inativo)". Without the permission the control is not drawn | `imposto` (the id) | `tax_id` |
| Produtor | "Produtor: Todos" | `PartnerCombobox`, first option "Todos os produtores" | `produtor` (the id) | `producer_id` |
| Situação | "Situação: Todas" | Todas; Retidas (`withheld`); Revertidas (`reverted`) | `situacao` | `status` |

A change in any filter goes back to page 1. "Limpar filtros" puts the period back to Este mês and "Período por" back to Competência (a chip shows "Período por: Data da compra" when chosen). `filterCount` is 5 (4 without `withholding_tax:read`). The unknown-id rule of the finance lists applies to `produtor` and `imposto`: the list stays filtered by that id and the closed control reads "Produtor: Parceiro não encontrado" or "Imposto: Imposto não encontrado" (only after the registry says it does not exist).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Compra | the producer's name as a link to `/comercial/compras/{purchase_id}` ("Produtor removido" when `producer_name` is `null`); below it `purchased_on` | left | `producer_name`, `purchased_on`, `purchase_id` |
| Produto | the product's name ("Produto removido" when `product_name` is `null`); the harvest is not in this response, so the cell has the product only | left | `product_name` |
| Valor da compra | `Money`: the purchase's gross value | right, `tabular-nums` | `gross_value` |
| Imposto | "{nome} · {percentual}%" (the name and the rate the purchase copied, 7.3) | left | `tax_name`, `rate` |
| Retido | `Money` | right, `tabular-nums` | `amount` |
| Situação | the badge of 6.9: **Retido** or **Revertido** | left | `status` (`withheld`, `reverted`) |
| Competência e vencimento (was "Conta do mês") | "Competência {mm/aaaa} · vence {dd/mm/aaaa}": the month of `competence` (from the nota fiscal, not `purchased_on`) and `due_on`, the conta's own date (DD-8). The sentence is the link to `/financeiro/contas-a-pagar/{title_id}` (with `title:read`; plain text without it), with the hidden suffix ", abrir a guia do mês"; under it the situation badge of the conta (Em aberto, Parcial, Paga, Estornada), the mark "R$ 163,00 a mais" (`title_difference`) and the mark Vencida when they apply (Vencida as 6.9 computes it from the conta's own situation, not from this column; never on an Estornada). From the second conta of a month on, "· guia {n}" (`title_number`) comes after the month; a tax split over two contas names the first too (`guides-history.md`, section 3). **No conta** (`title_id` and `due_on` `null`): "Competência {mm/aaaa}" only, plain text, no link, no badge, no dash. **Pending competence** (`competence_pending` not `null`): the mark under the sentence (see States) | left | `competence`, `due_on`, `title_id`, `title_status`, `title_number`, `title_difference`, `competence_pending`, `competence_pending_reason` |
| (Ações) | `MoreHorizontal` menu | right | — |

The totals table: "Imposto" (`name`), "Retido no período" (`amount`, which already holds the revertidos), "Revertido" (`reverted`), with a total row only when there is more than one tax. The order of the list is the API's (`purchased_on`, then the purchase's `created_at DESC`); so when the period is by competência, the rows are still newest purchase first, and the column is not sortable.

## Row actions

The menu button is named "Ações do imposto {nome} da compra de {produtor}".

| Item | Visible when | What it does |
|---|---|---|
| Ver compra | owner or `purchase:read` (always, for who sees the list) | goes to `/comercial/compras/{purchase_id}` |
| Ver a guia do mês | owner or `title:read`, and the row has a conta (`title_id`) | goes to `/financeiro/contas-a-pagar/{title_id}` |

There is no edit and no remove here: a withholding follows its purchase.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; filter; period; page | changes the URL, then the query | `GET /purchase-withholdings?from=&to=&period=&tax_id=&producer_id=&status=&page=&per_page=` (`finance_purchase_withholding_list`); `meta` carries `page`, `per_page`, `total`, and `totals` (one entry per tax: `tax_id`, `name`, `amount`, `reverted`) |
| The guides of the period | the block "Guias do período", by competência and with `title:read` | `GET /purchase-withholdings/guides?from=&to=&tax_id=` (`finance_guide_list`) |
| The taxes of the filter | fills the `Select` | `GET /withholding-taxes?per_page=100` (needs `withholding_tax:read`) |
| Limpar filtros | as above | same list call |

## What the response carries

As the module documents it (`withholdings.md`, Routes; Q118, answered by the docs): one row per withholding, with `purchase_id`, `purchased_on`, `producer_id`, `producer_name`, `product_id`, `product_name`, `gross_value`, `tax_id`, `tax_name` (the name copied on the purchase), `rate` (copied, a decimal string), `amount`, `status`, and its month's payable as `title_id` and `title_status` (`null` while the month has none); slice 5b adds `competence` (the first day of the month), `competence_source`, `competence_pending`, `competence_pending_reason` (why the move waits) and `due_on` (the payable's own date, `null` while the month has none); #155 adds `title_number` and `title_difference`, of that payable. The response has **no description of the conta**, so the column reads "Competência {mm/aaaa} · vence {dd/mm/aaaa}" as the link, with the situation badge under it. `competence` is a date: the screen formats only month and year ("11/2026") and never converts it through a time zone.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the `SectionNav`, and the filter bar; a skeleton for the totals and 8 skeleton rows (5 list items on a phone); the last column's skeleton is two short bars (the sentence and the badge) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, the period has none | `Empty` with icon `Percent`, title "Nenhum imposto retido neste período", text "As compras de grão com imposto retido aparecem aqui, com o total de cada imposto. Confira o período ou os filtros.", and, with `withholding_tax:read`, the link "Ver os impostos cadastrados" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma retenção corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Line under the table, when a revertido exists | "Revertido: a compra foi desfeita, ou deixou de reter o imposto, depois de a guia do mês ser paga, mesmo em parte. O valor continua nessa guia, para o contador compensar. O sistema não tira esse valor de outro mês." |
| Line under the table, always | "Compras desfeitas antes de o mês ser pago saem desta lista, e o valor sai da guia do mês." |
| Month with a conta (normal) | "Competência 11/2026 · vence 18/12/2026" as a link, and the conta's badge under it |
| Month with a conta, all parcelas paid | the same sentence, with the date of the last parcela, and the badge Paga; no Vencida mark |
| Month with a conta, overdue | the same sentence and the badge of the conta with the mark Vencida (a word and an icon) |
| Month without a conta (`title_id` null) | "Competência 11/2026" only: plain text, no link, no badge, no dash. The row menu has no "Ver a guia do mês" |
| Pending competence (`competence_pending` not null) | "Competência 11/2026" (and the sentence and badge, when the month has a conta) and under it a small `outline` badge with the `Clock` icon and the **mark** of the reason: "Mantida no mês já pago", "Não mudou de mês", "Mês fechado" (only while a month is closed now), or "Passa para 12/2026". The `Tooltip` (also reachable by focus and by tap on the phone, where the sentence is printed under the badge) says the **sentence** of that reason. Marks and sentences are the table "Why the tax stayed in a month" of `purchase.md` (#172, AC-1). No button: the row opens the purchase |
| Undone and still in the month (`competence_pending` equal to `competence`) | the same badge says "Compra desfeita", with the sentence of its reason (same place in `purchase.md`). No text says "recálculo forçado": the owner's action is called "Corrigir mesmo com guia paga", and it is on the purchase's page and on the month's, never in this list |
| Line under the table, one per month of the page's rows marked "Passa para" | "Passa para {mm/aaaa}: a nota fiscal indica outro mês, mas o valor ainda não foi movido para ele." A tax that stayed ("Mantida no mês já pago", "Não mudou de mês", "Mês fechado", "Compra desfeita") writes no line: nothing is on its way |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| The `Select` of taxes without permission | the control is not drawn; the other filters keep working |
| The conta of the month without permission | plain text instead of the link |

## Responsive

360 px as above. The totals are blocks, the pager is the phone version, and the menu opens as a normal dropdown with items at least 44 px high. From 768 px the table shows its columns; between 768 and 1023 px "Valor da compra" goes under the producer's name and "Competência e vencimento" goes under "Situação" (as in the card, 44 px link). On the phone the sentence never truncates: it wraps at the "·" and the dates stay whole (`whitespace-nowrap` per part, `wrap-anywhere` off). "Período por" is in the "Filtros" sheet.

## Accessibility

- Table `caption` "Impostos retidos no período"; the totals table has the hidden `caption` "Totais do período por imposto". The first column is the link; the situation and the marks are words in badges with icons.
- **Revertido** is a word with the `Undo2` icon and a `title` with the sentence above, never color alone. The result count is announced politely after a filter changes ("12 retenções encontradas").
- The period button is named "Período: Este mês" (hidden prefix, 6.2).
- The month's link has the visible text "Competência 11/2026 · vence 18/12/2026" and the hidden suffix ", abrir a guia do mês", so its name starts with what is seen (WCAG 2.5.3). The due date is a `time` element (`datetime="2026-12-18"`); the "·" stays in the accessible name as written.
- Overdue and pending are words with icons (`AlertCircle`, `Clock`), never color alone; the contrast of the text and badges is AA in light and dark. The pending badge is focusable (`tabIndex=0`) so the tooltip opens by keyboard; Escape closes it. The sentence of the tooltip is also in the line under the table, so touch users do not depend on it.
- A row without a conta is read as "Competência 11/2026" and nothing else: no empty cell with a dash that a reader announces as "não informado".
- Focus after a filter change stays on the control.

## Acceptance criteria covered

From `docs/product/features/purchase-tax-withholding.md`:

| AC | Where |
|---|---|
| AC-14 (the withheld amounts of a period: date, producer, product, gross value, tax, rate, amount, status, the month's payable, with the totals per tax and the reverted ones apart; canceled ones left out) | the list, the totals table, and the line under it |
| AC-19 (one conta `Funrural retido em 03/2026`, growing with each purchase) | the column "Competência e vencimento" and the line "O que já foi retido…" |
| AC-22 (a purchase canceled after the month was paid: the withholding becomes Revertido and shows apart) | the badge Revertido, the totals column, and the explanatory line |
| AC-24 (the report by category shows the month's payable under `Impostos retidos`) | the line "…na categoria “Impostos retidos”"; the report itself is `category-report.md`, which needs no change |
| AC-17 (a member without `withholding_tax:*` cannot change the registry) | the tab and the filter that need `withholding_tax:read` are absent for them; this list needs only `purchase:read` |

From `docs/product/features/funrural-due-date.md`:

| AC | Where |
|---|---|
| AC-13 (the row shows "Competência 11/2026 · vence 18/12/2026" from `competence` and `due_on`, not "Conta de MM/AAAA" from the purchase date; no payable: "Competência 11/2026" only) | the column "Competência e vencimento" and the states "Month with a conta" and "Month without a conta" |
| AC-14 (the date is the payable's own: moved by hand, or the earliest open parcela, or the last when all are paid) | the same column; the screen shows `due_on` as given, and computes nothing |

AC-20, AC-21, and AC-23 are about the month's conta and the purchase's change: `title.md` (the notice of a conta of withheld tax) and `purchase-withholding-form.md`.

## Open points

- A CSV of this list for the accountant is **later** and goes to the backlog (Q117, decided); today the screen only reads, and the company's data export has the four CSVs of AC-18.
- "Mês passado" is a preset of the shared `PeriodFilter` (Q115, decided), which this list and `category-report.md` both use; the build needs it in the component before this screen is finished.
- The response has no description of the month's conta, so the link reads "Competência {mm/aaaa} · vence {dd/mm/aaaa}"; the description itself ("Funrural retido em 03/2026") is on the conta's page.
- **Q-W1** "Período por": the API filters by competência by default and by `purchased_on` on request. The spec offers the choice (recommended: the accountant asks "what was bought on the 10th", the clerk asks "what is the November guide"). Option: drop the control and keep competência only.
- **Q-W2** With the period by competência, "Este mês" shows the guide that falls due next month. A clerk who wants "what vence this month" has no filter: it needs a `due_from`/`due_to` on the API (not in the docs). Recommended: not now; the sentence on each row already answers it.
- **Q-W3**, answered (#172, slice 1): the row carries `competence_pending_reason`, and the badge says it ("Mantida no mês já pago" and the others) instead of always "Passa para {mm/aaaa}". The owner makes the change from the purchase's page ("Simular a mudança"), or from the month's page in "Fechamento" while the month isn't closed (slice 2). A tax held by a guide already paid is corrected in those same two places, by the owner, with a reason (slice 5: `purchase.md`, "Correcting a month already paid"). This list gains no action: after the correction the mark goes away, and the guide's "Estornado" shows in "Guias do período".
