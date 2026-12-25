# Custo da secagem e limpeza

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/`, the home of each person. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/secagem/custo` · **Layout:** App · **Users:** the cerealista's owner or manager (does the fee pay for drying?); the financial clerk who feeds the bills · **Permission to open:** owner or `drying_cost:read`; changing what counts needs `drying_cost:update` · **Company kind:** grain merchant only (a farm gets the "not available" state, 6.7)

Rules: `backend/crates/drying/docs/drying-cost.md` (DryingCostItem, The figures, Usecases: report, Errors), `backend/crates/drying/docs/integration.md` (Ports), `backend/crates/weighing/docs/linking.md` (DiscountAlias, the moisture mark), `backend/crates/finance/docs/board-price-and-settings.md` (Settings: the fee). Feature: `docs/product/features/drying-cost.md` (slice 1: AC-1 to AC-11). Contract: `GET /drying/reports/cost?from=&to=` (`drying_cost_report`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.2 (period), 6.6, 7.1, 7.2, 8, 9.

## Purpose

The cerealista charges each producer a fee per saca (taxa de secagem e limpeza) when he takes his grain out, but did not know what drying costs per saca. This page answers, for a period: **how much did drying and cleaning cost, how much is that per saca, and does the fee pay for it.**

- **The cost** is the sum of the expense categories the owner chose (`cost-items-form.md`), each with the percentage that is the dryer's: firewood (bought "em metro", the metro estéreo), energy, water, the dryer staff's pay, maintenance, and any other. What counts from a category in the period is the installments of its contas a pagar **due in the period** (the "previsto"), plus its lançamentos de saída typed by hand **dated in the period** (bills paid on the spot).
- **The sacas** are the grain received at the scale in the period (inbound tickets with the second weighing in the period, not avulsa, not removed, of a product linked to a grain), by the **peso final**, the weight the fee is charged on. The part of it whose ticket has a moisture discount above 0 kg is the grain that **went through the dryer**.
- **Two costs per saca:** per saca **received** (the one the fee is compared with, because the fee is charged on every saca the producer takes out, wet or dry) and per saca **that went through the dryer** (the real cost of drying wet grain).

What the owner sets up once, and where each piece comes from:

```mermaid
flowchart LR
    A["Categorias de despesa (financeiro)"] --> B["O que entra no custo: categoria e percentual"]
    C["Contas a pagar e lançamentos de saída"] --> B
    D["Desconto de umidade marcado (Descontos da balança)"] --> E["Grão que passou no secador"]
    F["Tickets de entrada (balança)"] --> E
    B --> G["Custo da secagem e limpeza"]
    E --> G
    H["Taxa de secagem e limpeza (financeiro)"] --> I["A taxa cobre o custo?"]
    G --> I
```

Nothing is stored: the report is computed on each read, so a bill, a ticket, or a mark that changed is followed at once. The report compares per saca, not total against total, because the fee is charged only when a producer withdraws while the dryer dries everything received, the company's own purchases included.

## Layout

Desktop (`max-w-4xl`):

```
+------------------------------------------------------------------------------------+
| Custo da secagem e limpeza                       [ Mudar o que entra no custo ]    |
| Quanto custa secar e limpar cada saca, e se a taxa cobrada paga esse custo.        |
|                                                                                    |
| [ Período: Mês passado v ]  [ Datas da safra: Escolher v ]                         |
|                                                                                    |
| (v) A taxa cobre o custo: sobram R$ 0,70 por saca.                                 |
|     Taxa de secagem e limpeza: R$ 1,20 por saca. Custo por saca recebida: R$ 0,50. |
|     A taxa é cobrada em toda saca que o produtor retira, seca ou não. Por isso ela |
|     é comparada com o custo por saca recebida.                                     |
|                                                                                    |
| O custo no período                                                                 |
| R$ 100.000,00                                                                      |
|   Por saca recebida                R$ 0,50    200.000,00 sc (12.000.000 kg)        |
|   Por saca que passou no secador   R$ 0,80    125.000,00 sc (7.500.000 kg)         |
|                                                                                    |
| O que entra no custo                                                               |
| +--------------------------------------------------------------------------------+ |
| | Categoria              No período   Percentual   Entra no custo        [Ver contas v] | |
| | Lenha               R$ 50.000,00        100%     R$ 50.000,00          [..]    | |
| | Energia             R$ 30.000,00         80%     R$ 24.000,00          [..]    | |
| | Água                 R$ 2.000,00        100%      R$ 2.000,00          [..]    | |
| | Salários da secagem R$ 24.000,00        100%     R$ 24.000,00          [..]    | |
| |--------------------------------------------------------------------------------| |
| | Custo da secagem                                R$ 100.000,00                  | |
| +--------------------------------------------------------------------------------+ |
| Entram as parcelas das contas a pagar que vencem no período e os lançamentos de    |
| saída digitados à mão com data no período. Uma conta que vence depois do fim do    |
| período fica de fora.                                                              |
|                                                                                    |
| O grão do período                                                                  |
| +--------------------------------------------------------------------------------+ |
| | Produto        Recebido                     Passou no secador                  | |
| | Soja           150.000,00 sc (9.000.000 kg)   90.000,00 sc (5.400.000 kg)      | |
| | Milho           50.000,00 sc (3.000.000 kg)   35.000,00 sc (2.100.000 kg)      | |
| |--------------------------------------------------------------------------------| |
| | Total          200.000,00 sc (12.000.000 kg) 125.000,00 sc (7.500.000 kg)      | |
| +--------------------------------------------------------------------------------+ |
| Contam os tickets de entrada de grão com a segunda pesagem no período, sem pesagem |
| avulsa e sem ticket removido, pelo peso final. Passou no secador: os tickets com   |
| desconto de umidade acima de 0 kg. Marcar o desconto de umidade                    |
+------------------------------------------------------------------------------------+
```

(The numbers are the feature's example.) The answer to the owner's question comes first: the fee `Alert`; then the figures; then what they are made of.

Phone (360 px): the period button full width, the safra shortcut under it; the `Alert`; the figures stacked as label and value pairs ("Por saca recebida" over "R$ 0,50", with the sacas under it); the categories as blocks (the category as the heading, then "No período", "Percentual", and "Entra no custo" as labelled pairs, and the button "Ver contas" full width at 44 px); the products as blocks with "Recebido" and "Passou no secador" pairs; the totals as the last block of each. "Mudar o que entra no custo" goes under the title, full width, `outline`.

## Components

`PageHeader`, `PeriodFilter`, `HarvestSelect` (used as a shortcut), `Alert` (the fee), `LabeledValue` (`dl`), `Table` (not `DataTable`: no paging, with total rows), `Money`, `Quantity`, `DropdownMenu`, `Button`, `Empty`, `Skeleton`, `RequirePermission`.

## Filters

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Mês passado" | the presets of 6.2 (Hoje, Ontem, Últimos 7 dias, Últimos 30 dias, Este mês, Mês passado, Personalizado); **no "Todo o período"**: both dates are required; the default is Mês passado, a complete month, because the report counts the bills due in the period and a month still running would show a cost smaller than the grain it already received | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included and both required, so the screen always sends them) |
| Datas da safra | "Datas da safra: Escolher" | `HarvestSelect` of any crop; choosing a safra sets the period to its start and end (`periodo=personalizado`, `de` and `ate` are its `starts_on` and `ends_on`). The control is a shortcut: it shows the safra's name while the period equals that safra's dates, and "Escolher" otherwise | none of its own | `from`, `to` |

The safra shortcut exists because the owners think of the cost "of the safra" as often as "of the month" (D5). A safra whose end is in the future is accepted: the later bills are "previsto". `to` before `from` is refused by the period popover first ("A data final não pode ser antes da inicial."); the API's 422 `invalid` message is the same text. One cost is shown for all grains: the report does not split it by crop.

## The fee (`Alert`)

An `Alert` right under the filters, `role="status"`, whose title is an `h2`:

| Situation | Variant | Title and text |
|---|---|---|
| The fee covers the cost (`difference_per_sack` above 0) | `success` | "A taxa cobre o custo: sobram R$ 0,70 por saca." · "Taxa de secagem e limpeza: R$ 1,20 por saca. Custo por saca recebida: R$ 0,50." |
| Equal (`difference_per_sack` is 0) | `success` | "A taxa cobre o custo, sem sobra." · the same second line |
| The fee does not cover it (below 0) | `warning` | "A taxa não cobre o custo: faltam R$ 0,30 por saca." · the same second line |
| No fee set (`fee_per_sack` is `null`) | `info` | "Taxa de secagem e limpeza não definida." · "Defina a taxa para comparar com o custo por saca." and, for an owner, the link "Definir a taxa" (`/financeiro/configuracoes`); for a member, "Peça a um dono da companhia para definir a taxa." |
| No grain received in the period | `info` | "Nenhum grão recebido no período." · "Sem grão não há custo por saca para comparar com a taxa. Escolha outro período." |

Every case adds, under the second line, the explanation: "A taxa é cobrada em toda saca que o produtor retira, seca ou não. Por isso ela é comparada com o custo por saca recebida." The amounts are `Money` and the words say who is above whom, so the variant is never the only signal.

## Content

**O custo no período:**

| Label | Content | API field |
|---|---|---|
| (main figure) | `Money`, large (`text-2xl`, `tabular-nums`): the cost | `cost` |
| Por saca recebida | `Money`; beside it, in `text-muted-foreground`, "200.000,00 sc (12.000.000 kg)"; "—" with "Nenhum grão recebido no período." when there is none | `cost_per_received_sack`, `received_sacks`, `received_kg` |
| Por saca que passou no secador | `Money`; beside it "125.000,00 sc (7.500.000 kg)"; "—" when none went through | `cost_per_dried_sack`, `dried_sacks`, `dried_kg` |

`received_sacks` and `dried_sacks` come in hundredths of a saca (`kg × 100 ÷ 60`) and are shown with 2 decimals; the cost per saca is in cents. When grain was received and **no kilo went through the dryer**, an `Alert` (`info`) under the figures says "Nenhum ticket do período tem desconto de umidade. Confira se o código da umidade está marcado em Descontos da balança." with the link to `/balanca/codigos/descontos` (owner or `discount_alias:read`).

**O que entra no custo** (the table of the items in the list's order):

| Column | Content | Alignment | API field |
|---|---|---|---|
| Categoria | the category's name; a category removed in `finance` reads "Categoria removida" in `text-muted-foreground` (name `null`), with nothing to count | left | `category_name`, `category_id` |
| No período | `Money`: the category's amount in the period | right, `tabular-nums` | `total` |
| Percentual | "80%" (7.3: percent is written without a space) | right, `tabular-nums` | `share` |
| Entra no custo | `Money`: `total × percentual ÷ 100` | right, `tabular-nums` | `counted` |
| (Ver contas) | a `DropdownMenu` on an `outline` `sm` button with the visible text "Ver contas", named "Ver contas de {categoria}" | right | — |
| Custo da secagem (last row) | `Money` | right | `cost` |

The menu of "Ver contas" opens the bills behind the number (AC-8), in `finance`'s own lists, with the period and the category already set:

| Item | Visible when | Goes to |
|---|---|---|
| Contas a pagar da categoria | owner or `title:read` | `/financeiro/contas-a-pagar?categoria={id}&situacao=todas&periodo=personalizado&de={from}&ate={to}` (the contas that have a parcela due in the period, paid or not) |
| Lançamentos da categoria | owner or `transaction:read` | `/financeiro/lancamentos?categoria={id}&periodo=personalizado&de={from}&ate={to}` |

A line under the menu's items says "Aqui entram só as parcelas que vencem no período; a lista mostra a conta inteira." for the first item, because the list of contas shows the whole conta of a parcela due in the period. For a category removed in `finance` the button is not drawn.

**O grão do período** (reference; the report does not split the cost by crop):

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | the product's name; "Produto removido" in `text-muted-foreground` when the name came `null` | left | `product_name` |
| Recebido | `Quantity` in sacas with the kilograms in parentheses | right, `tabular-nums` | `received_kg` |
| Passou no secador | the same | right, `tabular-nums` | `dried_kg` |
| Total (last row) | the response's totals | right | `received_kg`, `dried_kg` |

Ordered by product name (the API's order). A product removed since its tickets arrived is not found, so its grain is not counted (the module says so); the table's note does not repeat it.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page; change the period or the safra | changes the URL, then the query | `GET /drying/reports/cost?from=&to=` (`drying_cost_report`) → `{ from, to, items: [{ category_id, category_name, total, share, counted }], cost, received_kg, dried_kg, received_sacks, dried_sacks, cost_per_received_sack, cost_per_dried_sack, fee_per_sack, difference_per_sack, products: [{ product_id, product_name, received_kg, dried_kg }] }` |
| Mudar o que entra no custo (`drying_cost:update`) | goes to `/secagem/custo/o-que-entra` | none |
| Ver contas | the two links above | none |
| Definir a taxa (owner) | goes to `/financeiro/configuracoes` | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filters; skeletons shaped like the `Alert`, the figures, and a 4-row table |
| Loading, again | the content at `opacity-60`, `aria-busy` |
| Nothing counts yet (`items` is empty) | `Empty` with icon `Calculator`, title "Nada entra no custo ainda", text "Escolha as categorias de despesa que são gastos de secar e limpar: lenha, energia, água, o salário de quem trabalha no secador. Cada uma pode entrar inteira ou em parte.", button "Escolher o que entra no custo" (only with `drying_cost:update`); for a member without it, "Peça a um dono da companhia para escolher." The `Alert` and the figures are not drawn |
| No grain in the period | the `Alert` of the table above; the costs per saca are "—"; the cost and the categories still show |
| No fee set | the `info` `Alert` above |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| 502 `gateway_error` (the bills, the tickets, or the settings could not be read) | `ErrorState` with the API's message and "Tentar de novo" (a first load) or a toast (a later read) |
| 422 `invalid` for the period | the period popover's message ("A data final não pode ser antes da inicial."); the report is not requested |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |

## Responsive

360 px as above. From 768 px the two tables fit without scrolling; the "Ver contas" button moves into the row.

## Accessibility

- `h1` "Custo da secagem e limpeza"; the sections are `h2` ("O custo no período", "O que entra no custo", "O grão do período"); each table has a hidden `caption` ("Categorias que entram no custo da secagem", "Grão recebido e grão que passou no secador") and the total in the `tfoot`.
- Every money value carries "R$"; "sc" has `title`/`abbr` "saca de 60 kg" the first time on the page.
- The fee `Alert` is read as a status when the period changes ("Atualizado para Mês passado"). Its words, not its color, say whether the fee covers the cost.
- The explanations under the tables are text, not tooltips.

## Acceptance criteria covered

`docs/product/features/drying-cost.md`: **AC-3** (the period 01/02/2026 to 30/04/2026: Lenha R$ 50.000,00, Energia R$ 30.000,00 at 80 % counting R$ 24.000,00, Água, and Salários da secagem: cost R$ 100.000,00), **AC-4** (R$ 0,50 per saca received and R$ 0,80 per saca that went through the dryer, the period by the second weighing in Brasília dates), **AC-5** ("A taxa cobre o custo: sobram R$ 0,70 por saca."; "A taxa não cobre o custo: faltam R$ {valor} por saca."; "Taxa de secagem e limpeza não definida." with the link for the owner), **AC-6** ("Nenhum grão recebido no período." and "—" for the costs per saca), **AC-7** (the note under the grain table: outbound tickets, avulsas, removed tickets, and products not linked or not grain do not count), **AC-8** ("Ver contas" opens the payables and lançamentos of the category in the period), **AC-9** (the report follows a changed bill: it is read each time the page opens), **AC-10** (the period is required; the popover refuses `to` before `from`), **AC-11** (a farm: not available), **AC-20** (`drying_cost:read`, `:update`).

## Open points

- The category's amount counts **parcelas** due in the period, while `finance`'s list of contas shows the whole conta of any parcela due in the period; the line in the menu says so. Showing the exact parcelas would need a list of them from `finance`, which the module does not give.
- The lançamentos list does not filter to "typed by hand": the category filter already leaves out the baixas' lançamentos (only a manual lançamento carries a category), so the list matches what the report counts.
- The fee comparison is per saca received (D4). The report compares per saca and not total against total on purpose (Out of scope in the feature).
- Firewood kept in the stock by the metro estéreo, each employee's share of pay, and a cost weighted by the moisture points are out of scope; the page does not hint at them.
