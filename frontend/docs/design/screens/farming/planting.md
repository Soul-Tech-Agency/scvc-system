# Um plantio (o talhão numa safra)

**Route:** `/lavoura/plantios/{id}` · **Layout:** App · **Users:** the farm owner or manager (how much this talhão spent in this safra, and when each application was made; what it produced), the farm manager on the phone (checks what was applied) · **Permission to open:** owner or `field:read`; the costs and the figures need `field_cost:read`, the colheitas `field_harvest:read`; the actions need `field_application:create` (with `harvest:read`, `field:read` and `product:read`), `field_harvest:create`, `field:update`, `field:delete` · **Company kind:** farm only

Rules: `backend/crates/farming/docs/costs-and-yield.md` (the figures, Usecases: planting costs), `backend/crates/farming/docs/fields-and-plantings.md` (Planting), `backend/crates/farming/docs/applications.md`, `backend/crates/farming/docs/harvest-records.md`. Feature: `docs/product/features/fields.md` (slice 2: AC-18, AC-19; slice 3: AC-20, AC-21, AC-23; slice 4: AC-24, AC-25). Contract: `GET /plantings/{id}`, `GET /plantings/{id}/costs`, `GET /harvest-records` (`farming_planting_get`, `farming_planting_costs`, `farming_harvest_record_list`); confirmed against the API when the backend is built. Patterns: `design-system.md` 3.5 (Detail), 6.1, 6.6, 7.1, 7.2, 8, 9.

## Purpose

The answer to the farm's key question: **how much did this talhão spend in this safra, and when was each application made.** It also says what the talhão produced and what each saca cost.

A plantio's cost is the products of its applications (at the average cost the stock gave them when they left) plus the expenses the finance module ties to it. Only the talhão's own costs count: the farm's general expenses (salaries, energy) are not shared among talhões. Nothing is stored: every figure is computed when the page opens, so a canceled application or a changed expense changes it at once.

Applications are the page's main block: each one with its dates, operation, products, doses, quantities, and costs, newest first (AC-18).

## Slices

The page grows with the feature; `frontend-dev` builds it in this order and the sections that are not built yet are simply not drawn.

| Slice | Sections drawn |
|---|---|
| 2 | header, "O custo do talhão" (applications only), "Aplicações" |
| 3 | adds "Despesas" and the expenses in the totals |
| 4 | adds "A colheita" (the figures) and "Colheitas" (the loads) |

## Layout

Desktop (`max-w-4xl`):

```
+------------------------------------------------------------------------------------+
| Talhões / Talhão A / Soja 2025/26                                                  |
|                                                                                    |
| Talhão A · Soja 2025/26  [Soja]                  [ Registrar aplicação ] [ ... ]   |
| Paraúna · 242,00 ha plantados · plantio em 20/09/2025 · cultivar BMX Desafio       |
|                                         [ Registrar colheita ]                     |
|                                                                                    |
| O custo do talhão                                                                  |
| R$ 653.400,00                                                                      |
|   Aplicações        R$ 600.000,00                                                  |
|   Despesas           R$ 53.400,00                                                  |
|   Por hectare        R$ 2.700,00                                                   |
|   Por alq. paulista  R$ 6.534,00                                                   |
|   Por alq. mineiro  R$ 13.068,00                                                   |
|                                                                                    |
| A colheita                                                                         |
| 14.520,00 sc                       871.200 kg de peso final · 880.000 kg líquidos  |
|   Por hectare       60,00 sc/ha                                                    |
|   Por alq. paulista 145,20 sc/alq. paulista                                        |
|   Por alq. mineiro  290,40 sc/alq. mineiro                                         |
|   Custo por saca    R$ 45,00                                                       |
|                                                                                    |
| Aplicações (3)                                                                     |
| +--------------------------------------------------------------------------------+ |
| | Quando / Produto                  Dose                  Quantidade        Custo | |
| |--------------------------------------------------------------------------------| |
| | 10/11/2025 a 11/11/2025 · Pulverização · 242,00 ha (link)           R$ 2.500,00| |
| |   Disperse        100 ml por alq. paulista                 10 L        R$ 500,00| |
| |   Paxeo           130 g por alq. paulista               13 kg       R$ 1.300,00| |
| |   Aureo            800 ml por alq. paulista                 80 L       R$ 700,00| |
| | 02/11/2025 · Adubação · 242,00 ha (link)                           R$ 7.000,00 | |
| |   Ureia 46%       ...                                                          | |
| |--------------------------------------------------------------------------------| |
| | Total das aplicações                                              R$ 600.000,00| |
| +--------------------------------------------------------------------------------+ |
| Só as aplicações lançadas no estoque entram aqui. Veja as que esperam ou foram     |
| recusadas na lista de aplicações.                                                  |
|                                                                                    |
| Despesas (1)                                                                       |
| +--------------------------------------------------------------------------------+ |
| | Data         Descrição                    Categoria              Valor         | |
| | 15/11/2025   Pulverização aérea           Serviços               R$ 12.000,00  | |
| |   Conta a pagar (link)                                                         | |
| | Total das despesas                                               R$ 53.400,00  | |
| +--------------------------------------------------------------------------------+ |
| Entra o valor de cada conta, paga ou não, menos os descontos e o que o fornecedor   |
| não cobrou, na data do primeiro vencimento. Os juros e as multas não entram no custo.|
| Juros e multas pagos, fora do custo: R$ 150,00                                     |
|                                                                                    |
| Colheitas (últimas 10)                                      Ver todas as colheitas |
| +--------------------------------------------------------------------------------+ |
| | Data         Ticket   Destino              Peso líquido       Peso final       | |
| | 02/04/2026   48213    Cerealista Boa Safra   18.000 kg         17.460 kg       | |
| +--------------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------------+
```

The two figure blocks ("O custo do talhão", "A colheita") are definition lists (`dl`), not cards: a large main figure (`text-2xl`, `tabular-nums`) and the pairs under it. The total is the API's own (`total`), not a sum of the rows on the screen. The title is "{Talhão} · {Safra}" (the same text finance uses as `planting_name`). The badge beside it is the crop (`outline`); the type, when the safra has one, is part of the line under the title ("Paraúna · Milho · 2ª safra (safrinha) · 242,00 ha plantados…").

Phone (360 px): the figure blocks stack with the pairs as label and value on one line each; the applications are blocks, one per application: a heading line with the dates as the link, the operation and the total on the second line, and under it one line per product ("Disperse · 100 ml por alq. paulista · 10 L · R$ 500,00", the cost wrapping to the next line when it does not fit); the expenses and the colheitas are list items. "Registrar aplicação" and "Registrar colheita" go under the title, full width, the first `default` and the second `outline`; the rest is in the "Mais ações" menu.

## Components

`PageHeader` with `Breadcrumb` (talhões, then the talhão, then the safra), `Badge`, `Money`, `Quantity`, `Area`, `DateTime` (date only), `LabeledValue` (`dl`), `Table` (not `DataTable`: no paging, with groups and total rows), `Button`, `DropdownMenu`, `Alert`, `Empty`, `Skeleton`, `ConfirmDialog` (`simple`), `PlantingDialog`, `RequirePermission`.

## Content

**Header.** Title "{talhão} · {safra}". Under it, in `text-muted-foreground`: the propriedade (when there is one), the crop and the type, "{área} plantados" (`Area` `full`), "plantio em {data}" and "cultivar {texto}" (each only when set). The actions:

| Action | Visible when | What it does |
|---|---|---|
| Registrar aplicação (`default`) | owner or `field_application:create` with `harvest:read`, `field:read` and `product:read`: its form asks for them | goes to `/lavoura/aplicacoes/nova?plantio={id}`, which opens on the products |
| Registrar colheita (`outline`) | owner or `field_harvest:create`; from slice 4 | goes to `/lavoura/colheitas/nova?plantio={id}` |
| Mais ações (`MoreHorizontal`) | any of the below | Editar plantio (owner or `field:update`, opens `PlantingDialog`) · Ver o talhão (goes to `/lavoura/talhoes/{field_id}`) · Ver histórico (owner or `change_record:read`, `/auditoria/alteracoes?entidade=planting&registro={id}`) · after a `Separator`, Remover plantio (owner or `field:delete`; the confirmation of `planting-dialog.md`, and on success back to the talhão's page) |

**O custo do talhão** (needs `field_cost:read`):

| Label | Content | API field |
|---|---|---|
| (main figure) | `Money`, large | `total` |
| Aplicações | `Money` | `applications_total` |
| Despesas | `Money`; drawn from slice 3 | `expenses_total` |
| Por hectare | `Money` with "por ha" | `cost_per_hectare` |
| Por alq. paulista | `Money` | `cost_per_alqueire_paulista` |
| Por alq. mineiro | `Money` | `cost_per_alqueire_mineiro` |

A figure the API gives as `null` (divisor 0) is "—". A plantio with no application and no expense shows "R$ 0,00" and the empty states below.

**A colheita** (slice 4; needs `field_cost:read`):

| Label | Content | API field |
|---|---|---|
| (main figure) | `Quantity` in sacas (7.2), large: "14.520,00 sc"; beside it, in `text-muted-foreground`, "871.200 kg de peso final · 880.000 kg líquidos" | `sacks`, `final_grams`, `net_grams` |
| Por hectare | "60,00 sc/ha" | `sacks_per_hectare` |
| Por alq. paulista | "145,20 sc/alq. paulista" | `sacks_per_alqueire_paulista` |
| Por alq. mineiro | "290,40 sc/alq. mineiro" | `sacks_per_alqueire_mineiro` |
| Custo por saca | `Money` with "por sc" | `cost_per_sack` |

The productivity and the cost per saca use the **peso final**, after the moisture and impurity discounts; the peso líquido is beside it for reference (F10). With no colheita registered the block shows "Nenhuma colheita registrada." and, with `field_harvest:create`, the button "Registrar colheita"; its figures are "—".

**Aplicações.** `GET /plantings/{id}/costs` lists only the applications **lançadas no estoque** (`Posted`), newest first. Each application is a group of rows in one `tbody`:

| Row | Content |
|---|---|
| The application | its dates as the link to `/lavoura/aplicacoes/{id}` ("10/11/2025 a 11/11/2025", or "10/11/2025" when it ended the same day or has no end), "· {operação}" when there is one, "· {área aplicada}" (`Area` `value`, in ha), and, at the right, its total (`Money`) |
| One per product | the product's name (plain text), the dose as typed ("100 ml por alq. paulista", 7.2 of the doses), the quantity in the product's unit, and the cost. A cost of R$ 0,00 shows the text "Sem custo no estoque" with `AlertCircle` in `text-warning` beside the amount (AC-19): the product entered the stock without a cost |

The last row is the `tfoot` "Total das aplicações". Under the table: "Só as aplicações lançadas no estoque entram aqui. Veja as que esperam ou foram recusadas na lista de aplicações." with the link to `/lavoura/aplicacoes?safra={harvest_id}&talhao={field_id}` (needs `field_application:read`). Empty: "Nenhuma aplicação lançada neste talhão ainda." and, for who has the action of the header, the button "Registrar aplicação".

**Despesas** (slice 3). With `payroll_hidden`, a line under the list says "Sem os gastos com pessoal: você não tem permissão para ver.": who lacks `payroll:read` gets neither the payroll expenses nor their amount in any total. The manual payables and the manual outgoing lançamentos tied to this plantio, by date: the date (a payable's first due date or a lançamento's date), the description, the category, the amount: its total less the discounts and what the supplier didn't charge, paid or not (user, 2026-12-30). A payable's description is the link to `/financeiro/contas-a-pagar/{id}` and a line under it says "Conta a pagar"; a lançamento is plain text with "Lançamento de saída" under it (it has no page). The links need `title:read` (the lançamento's no permission). The last row is the `tfoot` "Total das despesas". The sentence under it: "Entra o valor de cada conta, paga ou não, menos os descontos e o que o fornecedor não cobrou, na data do primeiro vencimento. Os juros e as multas não entram no custo." When `interest_total` is above zero, one more line: "Juros e multas pagos, fora do custo: {Money}". Empty: "Nenhuma despesa ligada a este talhão. Ao registrar uma conta a pagar ou um lançamento de saída, escolha o talhão para ela aparecer aqui."

**Colheitas** (slice 4; needs `field_harvest:read`). The 10 newest loads (`GET /harvest-records?planting_id={id}&per_page=10`): the date, the ticket's code (or "—"), the destination (`destination_name`; "—" when none), the peso líquido and the peso final in kg. A link "Ver todas as colheitas" goes to `/lavoura/colheitas?safra={harvest_id}&talhao={field_id}`. Empty: "Nenhuma colheita registrada."

A member without `field_cost:read` sees the header, a line "Você pode ver o plantio, mas não os custos." in an `Alert` (info), and the links to the lists of applications and colheitas their permissions allow.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the plantio, its costs, and the latest colheitas | `GET /plantings/{id}` (`farming_planting_get`), `GET /plantings/{id}/costs` (`farming_planting_costs`; needs `field_cost:read`), `GET /harvest-records?planting_id={id}&per_page=10` (`farming_harvest_record_list`; needs `field_harvest:read`); a 404 `not_found` on the first is the not-found state |
| Registrar aplicação, Registrar colheita | go to the forms with the plantio chosen | none |
| Editar plantio, Remover plantio | `planting-dialog.md`; after a change the page reads again | `PATCH` / `DELETE /plantings/{id}` |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title at once; skeletons shaped like the two figure blocks and 3 groups of the applications table |
| Loading, again (after an edit) | content at `opacity-60`, `aria-busy` |
| Empty applications / expenses / colheitas | the lines above |
| Not found | the not-found state (6.7), "Voltar para talhões" |
| Costs refused (403 on `/costs` only) | the `Alert` info above; the rest of the page works |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| 502 `gateway_error` on the costs (the finance or inventory module could not be read) | the costs sections show an `Alert` destructive with the API's message and "Tentar de novo"; the header still shows |
| Plantio of a removed talhão | the page opens as history, with its costs. The response does not say that the talhão was removed, so the page does not know in advance: "Registrar aplicação" and "Registrar colheita" lead to forms that answer 422 `field_removed` ("Este talhão foi removido.") under the talhão, as `application-form.md` and `harvest-record-form.md` say |
| No permission | `ForbiddenState` |
| Not available (grain merchant) | `NotAvailableState` |

## Responsive

360 px as above. From 768 px the tables show all their columns; between 768 and 1023 px "Dose" moves under the product's name. The page is `max-w-4xl`; the tables may use the full width.

## Accessibility

- `h1` is the title; the sections are `h2` ("O custo do talhão", "A colheita", "Aplicações", "Despesas", "Colheitas"); each application's heading row is a `th scope="rowgroup"` so a screen reader reads the product lines under it; the `tfoot` rows are announced as totals.
- Every money value carries "R$", every quantity its unit, and "sc" has `title`/`abbr` "saca de 60 kg" the first time (section 10); "alq." has `title`/`abbr` "alqueire paulista" or "alqueire mineiro".
- "Sem custo no estoque" is text with an icon, never color alone.
- The explanations under the tables are text, not tooltips.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-18** (the posted applications, each with its dates, operation, products, doses, quantities, and costs, newest first, with the total and the cost per ha and per alqueire; canceled ones do not count), **AC-19** ("Sem custo no estoque"), **AC-20** and **AC-21** (the expenses under "Despesas" at their total, dated by the first due date or the lançamento's date), **AC-23** (the costs follow a changed or removed expense: the page reads again every time it opens), **AC-24** (14.520,00 sacas, 60,00 sc/ha, 145,20 sc/alq. paulista, 290,40 sc/alq. mineiro), **AC-25** (R$ 45,00 per saca, R$ 2.700,00 per ha), **AC-29** (`field_cost:read` for the costs).

## Open points

- The shape of the costs answer is the one in `backend/crates/farming/docs/costs-and-yield.md` (Usecases): the names of the application's and the expense's fields are confirmed when the backend is built.
- The page lists an application only once it is lançada. An application that is waiting or was refused is on the list of applications; this page says so under the table, and the attention strip of that list counts the refused ones.
- Where the Despesas of slice 3 are created: the form of a manual conta a pagar and the new lançamento of saída get an optional field "Talhão" (below).

## Later: the field "Talhão" in finance (slice 3 of the fields feature)

Built in slice 3; the fields and filters are in `screens/finance/title-form.md`, `transaction-form.md`, `titles.md`, and `transactions.md` (texts "Limpar safra" and "Só deste talhão (remover filtro)" confirmed by the designer on 2026-10-27). The rules:

- **Where.** `screens/finance/title-form.md`, **manual conta a pagar only** (never a conta a receber or a generated conta): "Talhão (opcional)" in step 1 "A conta". `transaction-form.md`, **manual lançamento de saída only**: put it inside "Mais detalhes (opcional)", because step 2 already has 4 questions and the picker counts 2. Both use `PlantingPicker` (6.12) and send `planting_id`. Shown to a farm company and to a member with `field:read`; never to a grain merchant (any id answers 404 there).
- **Helper text:** "Escolha o talhão se esta despesa é só dele (pulverização aérea, colheita terceirizada). Ela entra no custo do talhão, paga ou não, menos os descontos. Juros e multas não entram."
- **When it can change.** A conta's `planting_id` can be set, changed, or cleared (`null`) at any time, settled or not, in `title-form.md`'s edit; a lançamento's is set only when it is registered.
- **Display.** `title.md` shows "Talhão: Talhão A · Soja 2025/26" (`planting_name`) as a link to `/lavoura/plantios/{id}` (with `field:read`); `titles.md` (contas a pagar only) and `transactions.md` show it as a second-line piece and gain a filter "Talhão" (`plantio` in the URL → `planting_id`; a chip "Só deste talhão" when it comes from a link). This page already has the "Despesas" section.
- **Errors.** 404 `not_found` with no `field` (a plantio removed meanwhile): the form's `Alert` and a refresh of the picker (section 9). 422 `invalid` on `planting_id` ("Só contas a pagar e saídas lançadas à mão podem ser de um talhão.") cannot be reached from the screen.
- **Effect to tell the user:** a conta or lançamento with a talhão blocks the removal of the plantio (`planting_in_use`).
