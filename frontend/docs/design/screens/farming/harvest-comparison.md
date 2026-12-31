# Comparação da safra

**Route:** `/lavoura/comparacao` · **Layout:** App · **Users:** the farm owner or manager (which talhão costs more, which yields more, what a saca cost on each, and how to plan the next safra) · **Permission to open:** owner or `field_cost:read`; adding a plantio needs `field:create` · **Company kind:** farm only

Rules: `backend/crates/farming/docs/costs-and-yield.md` (the figures, Usecases: harvest comparison), `backend/crates/farming/docs/fields-and-plantings.md` (Area). Feature: `docs/product/features/fields.md` (F10, F11; slice 4: AC-28; also AC-24, AC-25). Contract: `GET /farming/reports/harvest?harvest_id=` (`farming_harvest_comparison`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.2, 6.6, 7.1, 7.2, 8, 9. Area units: 7.13.

## Purpose

For one safra, put every talhão side by side: how much it cost, how much it produced, and what each saca cost. It answers "which talhão costs more, which yields more, what was my cost per saca on each", so the owner compares talhões and plans the next safra (the user stories of the feature).

Each line is a plantio. Its **cost** is what the talhão spent in the safra: the products of its applications lançadas no estoque, at their average cost, plus the expenses tied to it (paid or not). Only the talhão's own costs count: the farm's general expenses are not shared among talhões; they are on a line of their own, outside the costs (Outside the talhões). Its **productivity** and **cost per saca** use the **peso final** of its colheitas (after the discounts). A plantio without colheita shows its cost and "—" for the rest.

The page is a reading page. The way to change a number is the applications, the expenses, and the colheitas; each line is a link to its plantio (`planting.md`), where the applications are listed with their dates.

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Comparação da safra                                                      [ + Adicionar plantio ]     |
| 12 talhões na safra                                                                                  |
| Quanto cada talhão custou e produziu na safra.                                                       |
|                                                                                                      |
| [ Safra: Soja 2025/26 v ]  [ Área: Alqueire paulista v ]                                             |
| +--------------------------------------------------------------------------------------------------+ |
| | Talhão   Área plantada       Custo          Custo por alq.   Colhido       Sacas por alq.  Custo por saca [..]| |
| |--------------------------------------------------------------------------------------------------| |
| | Talhão A   100,00 alq.   R$ 653.400,00   R$ 6.534,00   14.520,00 sc   145,20 sc/alq.   R$ 45,00    | |
| | Paraúna                                                                                           | |
| | Talhão B    50,00 alq.   R$ 310.000,00   R$ 6.200,00    7.100,00 sc   142,00 sc/alq.   R$ 43,66    | |
| | Paraúna                                                                                           | |
| | Baixada      4,00 alq.    R$ 25.000,00   R$ 6.250,00   —              —               —            | |
| | Sem propriedade                                                                                   | |
| |--------------------------------------------------------------------------------------------------| |
| | Total da safra 154,00 alq. R$ 988.400,00 R$ 6.418,18   21.620,00 sc   140,39 sc/alq.   R$ 45,72    | |
| +--------------------------------------------------------------------------------------------------+ |
| O custo é o que o talhão gastou na safra: os produtos das aplicações lançadas no estoque e as       |
| despesas ligadas a ele, pagas ou não, menos os descontos e o que o fornecedor não cobrou. A          |
| produtividade e o custo por saca usam o peso final, depois dos descontos.                            |
+------------------------------------------------------------------------------------------------------+
```

(The numbers are an example; the area column reads "alq." for "alq. paulista" here only to fit the drawing.) "Total da safra" is the table's `tfoot`, from the API's own totals. The view opens in **alqueire paulista**, the unit the team talks in; with "Área: Hectare" the columns read "Área plantada" in ha, "Custo por ha", and "Sacas por ha" (242,00 ha, R$ 2.700,00, 60,00 sc/ha for Talhão A), and with "Área: Alqueire mineiro" the same in alq. mineiro (50,00 alq., R$ 13.068,00, 290,40 sc/alq.).

When at least one line has no colheita, a line under the table says "A produtividade do total conta a área de todos os talhões da safra, inclusive os que ainda não têm colheita." (the totals are computed over the totals, as the module says).

Phone (360 px): the two filters inline, then **one block per plantio** (a comparison of many numbers does not fit a 360 px table): the talhão as the link and the propriedade under it, then labelled pairs "Área plantada", "Custo", "Custo por alq. paulista" (or ha, or alq. mineiro, by the chosen unit), "Colhido", "Sacas por alq. paulista" (the same), "Custo por saca" (two columns of pairs from 400 px, one below); the actions button at the top right. The total of the safra is the last block, headed "Total da safra". "Adicionar plantio" goes under the title, full width.

## Components

`PageHeader`, `FilterBar` (`HarvestSelect`, `Select`), `Table` (not `DataTable`: no paging, with a total row), `Area` (`value`), `Money`, `Quantity`, `DropdownMenu`, `PlantingDialog`, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Safra | "Safra: Soja 2025/26" | `HarvestSelect` of any crop, **no "Todas"**: the report needs one safra | `safra` (the id) | `harvest_id` (required) |
| Área | "Área: Hectare" | Alqueire paulista (`alq-paulista`, the default); Hectare (`ha`); Alqueire mineiro (`alq-mineiro`) | `unidade` | none: the screen chooses which figure to show |

The default safra is the one in progress that started last (else the latest); the default unit is Alqueire paulista (the same default as every area field of the module). A page opened with `safra` (from the harvests list or from the costs of a safra) keeps it. A safra the person does not find (`safra` unknown) is dropped from the URL and the default applies, with no message (Q106).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Talhão | the talhão's name as a link to `/lavoura/plantios/{planting_id}`; below it the propriedade ("Sem propriedade" in `text-muted-foreground`) | left | `field_name`, `property_name`, `planting_id` |
| Área plantada | `Area` (`value`) in the chosen unit | right, `tabular-nums` | `planted_area_m2` |
| Custo | `Money`: the plantio's `total` | right, `tabular-nums` | `total` |
| Custo por {ha / alq. paulista / alq. mineiro} | `Money` | right, `tabular-nums` | `cost_per_hectare`, `cost_per_alqueire_paulista`, `cost_per_alqueire_mineiro` (the API adds the two alqueire fields to the row and to the totals; decided) |
| Colhido | `Quantity` in sacas; "—" without colheita | right, `tabular-nums` | `sacks` |
| Sacas por {ha / alq. paulista / alq. mineiro} | "60,00 sc/ha", "145,20 sc/alq. paulista", "290,40 sc/alq. mineiro"; "—" without colheita | right, `tabular-nums` | `sacks_per_hectare`, `sacks_per_alqueire_paulista`, `sacks_per_alqueire_mineiro` |
| Custo por saca | `Money`; "—" without colheita | right, `tabular-nums` | `cost_per_sack` |
| (Ações) | `MoreHorizontal` menu named "Ações do plantio {talhão}" | right | — |
| Total da safra (last row) | the same columns from the API's totals: the planted area, `total`, the cost per area, `final_grams` as sacas, the productivity, the cost per saca | right | the response's totals |

The order is the API's: by the propriedade's name (those without one first), then the talhão's. A figure the API gives as `null` is "—" with the hidden text "sem colheita" (colheita columns) or "não informado". The totals line is the API's, never the sum of the rows on the screen. A plantio of a removed talhão still appears, as history.

Row actions: **Ver custos e aplicações** (goes to `/lavoura/plantios/{planting_id}`), **Registrar aplicação** (owner or `field_application:create` with `harvest:read`, `field:read` and `product:read`; `/lavoura/aplicacoes/nova?plantio={id}`), **Registrar colheita** (owner or `field_harvest:create`; `/lavoura/colheitas/nova?plantio={id}`), **Editar plantio** (owner or `field:update`; opens `PlantingDialog`).

## Outside the talhões

A section after the notes, `h2` "Fora dos talhões", for whoever opens the page (user, 2026-12-29). Four labelled `Money` values, two by two from 768 px, side by side from 1024 px, and one below the other on a phone:

| Label | API field |
|---|---|
| "Produtos aplicados nos talhões" | `applications_total` |
| "Usado na safra, fora dos talhões" | `used_outside_fields`; with the products applied, it is the cost Safras shows |
| "Despesas gerais do período" | `general_expenses` |
| "Juros e multas das contas dos talhões" | `interest_total` |

Below them: "Destes valores, só os produtos aplicados entram no custo dos talhões. As despesas gerais são as contas a pagar e as saídas sem talhão, com data dentro da safra. Outra safra no mesmo período mostra as mesmas despesas. Uma entrada no estoque com custo e a conta dela digitada à parte contam nas duas linhas." The section is not shown in the empty states. Its texts are proposals.

With `payroll_hidden`, a line after the notes of the table says "Sem os gastos com pessoal: você não tem permissão para ver." (the dashboard's text).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page; change the safra or the unit | changes the URL, then the query (the unit changes only the display) | `GET /farming/reports/harvest?harvest_id=` (`farming_harvest_comparison`) → the plantios (`planting_id`, `field_name`, `property_name`, `planted_area_m2`, `total`, `cost_per_hectare`, `sacks`, `sacks_per_hectare`, `sacks_per_alqueire_paulista`, `sacks_per_alqueire_mineiro`, `cost_per_sack`) and the safra's totals; not paginated |
| Adicionar plantio (`field:create`) | opens `PlantingDialog` with the safra chosen; on success the report reads again | `POST /plantings` (`planting-dialog.md`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filters; a skeleton table of 5 rows (5 blocks on a phone) |
| Loading, again | table at `opacity-60`, `aria-busy` |
| No safra registered | `Empty` with icon `Sprout`, title "Nenhuma safra cadastrada", text "A comparação é feita por safra. Cadastre a safra e depois adicione o plantio de cada talhão.", button "Cadastrar safra" (owner or `harvest:create`; `/estoque/safras/nova`) |
| Empty, the safra has no plantio | `Empty` with icon `LandPlot`, title "Nenhum talhão nesta safra", text "Adicione o plantio de cada talhão nesta safra para ver o que cada um custou e produziu.", button "Adicionar plantio" (owner or `field:create`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| 502 `gateway_error` (finance, inventory, or the harvests could not be read) | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (grain merchant) | `NotAvailableState` |
| Success | the toast "Plantio adicionado." from the dialog |

## Responsive

360 px as above. From 768 px the table fits without scrolling down to 1024 px, where "Custo por {unidade}" and "Sacas por {unidade}" keep their columns and "Área plantada" moves under the talhão's name. Between 768 and 1023 px the table is allowed to scroll inside its own container with a visible scrollbar and a sticky first column (the exception of 6.1 for reports).

## Accessibility

- `h1` "Comparação da safra"; the table has a hidden `caption` "Talhões da safra {nome}: custo e produtividade", `th scope="col"`, and the total in the `tfoot`.
- Every money value carries "R$", every quantity its unit; "sc" has `title`/`abbr` "saca de 60 kg" the first time; "alq." has `title`/`abbr` "alqueire paulista" or "alqueire mineiro".
- The result is announced politely after the safra or the unit changes ("Comparação atualizada para a safra Soja 2025/26, em alqueires paulistas").
- There is no chart: the table already gives the exact numbers. A chart can be added later with the `--chart-*` tokens and a label on every bar.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-24** and **AC-25** (the columns carry the sacas, sc/ha, sc/alq., the cost per saca, and the cost per ha: 14.520,00 sc, 60,00 sc/ha, R$ 45,00, R$ 2.700,00), **AC-28** (the safra's plantios with area, cost, cost per ha, sacas, sc/ha, sc/alq., and cost per saca, ordered by propriedade and talhão, with the safra's totals; a plantio without colheita shows its cost and "—" for the rest), **AC-29** (`field_cost:read`).

## Open points

- The comparison row of `backend/crates/farming/docs/costs-and-yield.md` lists `cost_per_hectare` only; the user decided that the API adds `cost_per_alqueire_paulista` and `cost_per_alqueire_mineiro` to each row and to the totals, as the plantio's costs already have them. This spec is built after that change; until the generated types have the two fields, the screen does not compute them itself (the unit "Hectare" works, the alqueire columns show "—").
- Sorting by a column is not offered, as in every list whose order is the API's; the report is short enough to be read. If the owners want "the talhão that costs most first", it is a request for a sort parameter.
- A comparison of several safras (soja this year against last) is not in the module.
