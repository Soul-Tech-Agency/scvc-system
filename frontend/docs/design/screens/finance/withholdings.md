# Impostos retidos (as retenções do período)

**Route:** `/financeiro/impostos-retidos` · **Layout:** App · **Users:** the financial clerk (what to pay the government this month, what to hand the accountant), the owner · **Permission to open:** owner or `purchase:read`; the other tab ("Impostos cadastrados") needs `withholding_tax:read`; the link to the month's conta needs `title:read` · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/withholdings.md` (PurchaseWithholding, MonthlyWithholding, Undoing, The payable to the government, Usecases: purchase withholdings list, Routes), `docs/product/features/purchase-tax-withholding.md` (AC-14, AC-19 to AC-24). Patterns: `design-system.md` 3.5 (List, `SectionNav`), 6.1, 6.2, 6.9, 7.1, 7.3, 8, 9. The routes are the module's own, as documented; they are not in `openapi.json` yet, so the operation names below follow the module's pattern (`finance_purchase_withholding_list`) and are confirmed when the backend is built.

## Purpose

For a period, show every tax the company withheld from the producers' purchases, with the total of each tax, so the financial clerk knows what the month's DARF should be and the accountant gets what he declares. The list is a reading page: the way to change a withholding is the purchase (`purchase-withholding-form.md`), and the way to change what is withheld by default is the registry (`withholding-taxes.md`) and each producer's setting (`screens/party/producer-withholdings.md`).

What the page makes clear, because it is where the clerk looks when the numbers do not match:

- Each month's tax is **one conta a pagar to the government**, which grows with every purchase of the month (AC-19). The last column leads to it.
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
| [ Este mês v ] [ Imposto: Todos v ] [ Produtor: Todos v ] [ Situação: Todas v ]      Limpar filtros |
|                                                                                                      |
| Totais do período                                                                                    |
| +--------------------------------------------------------------------------+                         |
| | Imposto                      Retido no período          Revertido        |                         |
| | Funrural                         R$ 939,00               R$ 0,00         |                         |
| | PIS                              R$ 60,00                R$ 0,00         |                         |
| +--------------------------------------------------------------------------+                         |
|                                                                                                      |
| +--------------------------------------------------------------------------------------------------+ |
| | Compra            Produto   Valor da compra  Imposto            Retido     Situação    Conta do mês           | |
| |--------------------------------------------------------------------------------------------------| |
| | Pedro             Soja      R$ 30.000,00     Funrural · 1,63%   R$ 489,00  [Retido]    Conta de 03/2026       | |
| | 10/03/2026                                                                                [Em aberto]| |
| | Luiz              Milho     R$ 21.960,00     Funrural · 1,63%   R$ 357,95  [Revertido] Conta de 03/2026       | |
| | 25/03/2026                                                                                [Paga]    | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–2 de 2                                                                                             |
|                                                                                                      |
| O que já foi retido de cada compra também está em Contas a pagar, na categoria «Impostos retidos».   |
+------------------------------------------------------------------------------------------------------+
```

`SectionNav` ("Retenções" is current, `aria-current="page"`; "Impostos cadastrados" goes to `/financeiro/impostos-retidos/impostos`, drawn only with `withholding_tax:read`; with a single visible link it is not drawn). The totals sit in a small `Table` above the list: one row per tax that had something in the period (the API's `meta.totals`). The first column of the list has two lines: the producer's name as the link to the purchase and `purchased_on` below it in `text-muted-foreground`. "Imposto" is "{nome} · {percentual}%" with the rate the purchase copied. The last column is the month's conta: its description as a link and its situation badge under it.

A **Revertido** row is not hidden or moved: it keeps its place by date, carries its badge, and the "Revertido" column of the totals counts it apart. When the totals have any revertido above zero, a line under the table explains it (see "States and texts").

Phone (360 px): the period and the situation inline, "Imposto" and "Produtor" in the "Filtros" sheet; the totals become one block per tax ("Funrural", then "Retido no período" and "Revertido" as pairs); each withholding is a list item:

```
+--------------------------------+
| Pedro                        [..]|
| 10/03/2026                      |
| Soja                            |
| Compra de R$ 30.000,00          |
| Funrural · 1,63%                |
| Retido R$ 489,00   [Retido]     |
| Conta de 03/2026 [Em aberto]    |
+--------------------------------+
```

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`PeriodFilter`, `WithholdingTaxSelect` (6.12), `Select`, `PartnerCombobox`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `Table` for the totals, `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Money`, `DateTime`, `DropdownMenu`, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is **this month** by `purchased_on`, newest first, 20 per page. The API requires both dates, so the screen always sends them.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Este mês" | the presets of 6.2 (Hoje, Ontem, Últimos 7 dias, Últimos 30 dias, Este mês, **Mês passado**, Personalizado); **no "Todo o período"**; default Este mês | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`), both required |
| Imposto | "Imposto: Todos" | `Select` of the company's taxes (`GET /withholding-taxes?per_page=100`, needs `withholding_tax:read`), first option "Todos os impostos"; inactive ones are listed too, with "(inativo)". Without the permission the control is not drawn | `imposto` (the id) | `tax_id` |
| Produtor | "Produtor: Todos" | `PartnerCombobox`, first option "Todos os produtores" | `produtor` (the id) | `producer_id` |
| Situação | "Situação: Todas" | Todas; Retidas (`withheld`); Revertidas (`reverted`) | `situacao` | `status` |

A change in any filter goes back to page 1. "Limpar filtros" puts the period back to Este mês. The unknown-id rule of the finance lists applies to `produtor` and `imposto`: the list stays filtered by that id and the closed control reads "Produtor: Parceiro não encontrado" or "Imposto: Imposto não encontrado" (only after the registry says it does not exist).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Compra | the producer's name as a link to `/comercial/compras/{purchase_id}` ("Produtor removido" when `producer_name` is `null`); below it `purchased_on` | left | `producer_name`, `purchased_on`, `purchase_id` |
| Produto | the product's name ("Produto removido" when `product_name` is `null`); the harvest is not in this response, so the cell has the product only | left | `product_name` |
| Valor da compra | `Money`: the purchase's gross value | right, `tabular-nums` | `gross_value` |
| Imposto | "{nome} · {percentual}%" (the name and the rate the purchase copied, 7.3) | left | `tax_name`, `rate` |
| Retido | `Money` | right, `tabular-nums` | `amount` |
| Situação | the badge of 6.9: **Retido** or **Revertido** | left | `status` (`withheld`, `reverted`) |
| Conta do mês | "Conta de {mm/aaaa}" (the month of `purchased_on`) as a link to `/financeiro/contas-a-pagar/{title_id}` (with `title:read`; plain text without it), and under it the situation badge of the conta (Em aberto, Parcial, Paga) and the mark Vencida when it applies; "—" when the month has no conta (`title_id` is `null`) | left | `title_id`, `title_status`, `purchased_on` |
| (Ações) | `MoreHorizontal` menu | right | — |

The totals table: "Imposto" (`name`), "Retido no período" (`amount`, which already holds the revertidos), "Revertido" (`reverted`), with a total row only when there is more than one tax. The order of the list is the API's (`purchased_on`, then the purchase's `created_at DESC`).

## Row actions

The menu button is named "Ações do imposto {nome} da compra de {produtor}".

| Item | Visible when | What it does |
|---|---|---|
| Ver compra | owner or `purchase:read` (always, for who sees the list) | goes to `/comercial/compras/{purchase_id}` |
| Ver a conta do mês | owner or `title:read` | goes to `/financeiro/contas-a-pagar/{title_id}` |

There is no edit and no remove here: a withholding follows its purchase.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; filter; period; page | changes the URL, then the query | `GET /purchase-withholdings?from=&to=&tax_id=&producer_id=&status=&page=&per_page=` (`finance_purchase_withholding_list`); `meta` carries `page`, `per_page`, `total`, and `totals` (one entry per tax: `tax_id`, `name`, `amount`, `reverted`) |
| The taxes of the filter | fills the `Select` | `GET /withholding-taxes?per_page=100` (needs `withholding_tax:read`) |
| Limpar filtros | as above | same list call |

## What the response carries

As the module documents it (`withholdings.md`, Routes; Q118, answered by the docs): one row per withholding, with `purchase_id`, `purchased_on`, `producer_id`, `producer_name`, `product_id`, `product_name`, `gross_value`, `tax_id`, `tax_name` (the name copied on the purchase), `rate` (copied, a decimal string), `amount`, `status`, and its month's payable as `title_id` and `title_status` (`null` while the month has none). The response has **no description of the conta**, so the column "Conta do mês" reads "Conta de {mm/aaaa}" (the month of `purchased_on`) as the link, with the situation badge under it.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the `SectionNav`, and the filter bar; a skeleton for the totals and 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, the period has none | `Empty` with icon `Percent`, title "Nenhum imposto retido neste período", text "As compras de grão com imposto retido aparecem aqui, com o total de cada imposto. Confira o período ou os filtros.", and, with `withholding_tax:read`, the link "Ver os impostos cadastrados" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma retenção corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Line under the table, when a revertido exists | "Revertido: a compra foi desfeita depois de o imposto do mês ser pago com ela. O valor continua na conta do governo daquele mês, para o contador compensar. O sistema não tira esse valor de outro mês." |
| Line under the table, always | "Compras desfeitas antes de o mês ser pago saem desta lista, e o valor sai da conta do mês." |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| The `Select` of taxes without permission | the control is not drawn; the other filters keep working |
| The conta of the month without permission | plain text instead of the link |

## Responsive

360 px as above. The totals are blocks, the pager is the phone version, and the menu opens as a normal dropdown with items at least 44 px high. From 768 px the table shows its columns; between 768 and 1023 px "Valor da compra" goes under the producer's name and "Conta do mês" goes under "Situação".

## Accessibility

- Table `caption` "Impostos retidos no período"; the totals table has the hidden `caption` "Totais do período por imposto". The first column is the link; the situation and the marks are words in badges with icons.
- **Revertido** is a word with the `Undo2` icon and a `title` with the sentence above, never color alone. The result count is announced politely after a filter changes ("12 retenções encontradas").
- The period button is named "Período: Este mês" (hidden prefix, 6.2).
- Focus after a filter change stays on the control.

## Acceptance criteria covered

From `docs/product/features/purchase-tax-withholding.md`:

| AC | Where |
|---|---|
| AC-14 (the withheld amounts of a period: date, producer, product, gross value, tax, rate, amount, status, the month's payable, with the totals per tax and the reverted ones apart; canceled ones left out) | the list, the totals table, and the line under it |
| AC-19 (one conta `Funrural retido em 03/2026`, growing with each purchase) | the column "Conta do mês" and the line "O que já foi retido…" |
| AC-22 (a purchase canceled after the month was paid: the withholding becomes Revertido and shows apart) | the badge Revertido, the totals column, and the explanatory line |
| AC-24 (the report by category shows the month's payable under `Impostos retidos`) | the line "…na categoria «Impostos retidos»"; the report itself is `category-report.md`, which needs no change |
| AC-17 (a member without `withholding_tax:*` cannot change the registry) | the tab and the filter that need `withholding_tax:read` are absent for them; this list needs only `purchase:read` |

AC-20, AC-21, and AC-23 are about the month's conta and the purchase's change: `title.md` (the notice of a conta of withheld tax) and `purchase-withholding-form.md`.

## Open points

- A CSV of this list for the accountant is **later** and goes to the backlog (Q117, decided); today the screen only reads, and the company's data export has the four CSVs of AC-18.
- "Mês passado" is a preset of the shared `PeriodFilter` (Q115, decided), which this list and `category-report.md` both use; the build needs it in the component before this screen is finished.
- The response has no description of the month's conta, so the link reads "Conta de {mm/aaaa}"; the description itself ("Funrural retido em 03/2026") is on the conta's page.
