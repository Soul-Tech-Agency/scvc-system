# Costs, productivity, and the safra's comparison

A plantio's cost is what its talhão spent in that safra: the products of its `Posted` applications, at the cost `inventory` gave them, plus the expenses `finance` keeps with that plantio (manual payables and manual outgoing lançamentos, see `crates/finance/docs/titles-and-settlements.md` and `crates/finance/docs/accounts-and-transactions.md`). Only the talhão's own costs count: the farm's general expenses (salaries, energy) aren't shared among talhões; the comparison shows them on lines of their own (Outside the talhões).

- An expense counts at what it costs (user, 2026-12-30): a payable's installments summed, less the discounts of its live settlements and what the supplier didn't charge ("Não cobrar"); a lançamento's amount. Paid or not, whatever its due date, in the plantio's safra. A payable of R$ 10.000 paid with R$ 500 of discount costs R$ 9.500. Reversing the settlement, or the "Não cobrar", gives the value back.
- Interest and fines come from paying late, not from the field: they are summed on their own (`interest_total`) and enter no other figure.
- A product already in the stock keeps its cost: a discount on the payable of an input purchase doesn't change it.
- A product that entered the stock at R$ 0,00 (an opening stock typed without cost) costs R$ 0,00 when applied; the screen marks it "Sem custo no estoque".
- The same spending may be typed as an expense and come again in an application. The screens warn and never block (`crates/finance/docs/planting-expenses.md`, The same expense twice).
- Nothing is stored: every figure is computed on each read, so a canceled application or a changed expense changes it at once.

## The figures

Every division is computed in `i128` and rounded half up; a figure whose divisor is 0 is `null`. The sums (costs and weights) are read as `NUMERIC` into `i128`; a total that doesn't fit answers 422 `planting_cost_overflow` with the message "O custo do plantio passa do limite suportado." (the rule in `backend/docs/http.md`).

| Figure | Formula | Unit |
|---|---|---|
| `applications_total` | sum of the `cost` of the items of the plantio's `Posted` applications | cents |
| `expenses_total` | sum of the amounts of its `finance` expenses, already less discounts and what wasn't charged (`FinanceDirectory.planting_expenses`) | cents |
| `interest_total` | sum of the interest and fines of the live settlements of those expenses; in no other figure | cents |
| `total` | `applications_total + expenses_total` | cents |
| `cost_per_hectare`, `cost_per_alqueire_paulista`, `cost_per_alqueire_mineiro` | `total × unit_m2 / planted_area_m2` (unit_m2: 10.000, 24.200, 48.400) | cents |
| `net_grams`, `final_grams` | sums of the plantio's colheitas not removed | grams |
| `sacks` | `final_grams × 100 / 60.000` | hundredths of a saca |
| `sacks_per_hectare`, `sacks_per_alqueire_paulista`, `sacks_per_alqueire_mineiro` | `final_grams × 100 × unit_m2 / (60.000 × planted_area_m2)` | hundredths of a saca |
| `cost_per_sack` | `total × 60.000 / final_grams` | cents |

The safra's totals in the comparison are the exception to the last row: their `cost_per_sack` is the `total` of only the plantios that have at least one colheita not removed (final weight > 0), summed, × 60.000 / the totals' `final_grams`. A plantio without colheita adds nothing to the weight, so it doesn't add its cost either; the totals' cost per area keeps every plantio.

Example: Talhão A in Soja 2025/26, 2.420.000 m² planted (242 ha, 100 alqueires paulistas), cost R$ 653.400,00, colheitas of 871.200 kg peso final: 14.520,00 sacas; 60,00 sc/ha, 145,20 sc/alq. paulista, 290,40 sc/alq. mineiro; R$ 2.700,00 per ha; R$ 45,00 per saca.

## Outside the talhões (user, 2026-12-29)

The harvest comparison carries four amounts of the safra that change no other figure:

| Field | What it is |
|---|---|
| `applications_total` | the products of the `Posted` applications of the plantios listed |
| `used_outside_fields` | the products used in the safra without an application (`StockDirectory.used_outside_fields`). With `applications_total` it gives the products' cost of `GET /harvests/{id}/costs`, as long as no plantio with an application was removed |
| `general_expenses` | the company's expenses of no plantio dated from the safra's start to its end, both included (`FinanceDirectory.general_expenses`, rules in `crates/finance/docs/planting-expenses.md`). They belong to the period, so two safras over the same dates show the same amount |
| `interest_total` | the interest and fines paid on the expenses of the plantios listed |

## Payroll

An expense in a payroll category is left out of the list and of every total, before any sum, for who lacks `payroll:read` (the owner has it) and for the assistant, whatever the member may, in the plantio's costs and in the comparison. `payroll_hidden`: true when the person lacks `payroll:read` or asks through the assistant, whether or not there is any payroll expense. `general_expenses` never has payroll, for anyone, so the difference between two readers is never a salary of no talhão. The check that a plantio is unused still counts every expense.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| planting costs | owner or `field_cost:read` | `PlantingCostsUseCase`, `GET /plantings/{id}/costs`: the plantio (talhão, propriedade, safra, crop, type, planted area); its `Posted` applications, newest first, each with its dates, operation, and items (product, dose, unit, quantity, cost) and its total; its expenses (`kind` `title` or `transaction`, `id`, `description`, `category_name`, `date`: a payable's first due date or a lançamento's date, `amount`), by date; `interest_total`; every figure of The figures, and `payroll_hidden` (Payroll) |
| harvest comparison | owner or `field_cost:read` | `HarvestComparisonUseCase`, `GET /farming/reports/harvest?harvest_id=` (required): one row per plantio not removed of that safra (talhão, propriedade, planted area, `total`, `cost_per_hectare`, `cost_per_alqueire_paulista`, `cost_per_alqueire_mineiro`, `sacks`, `sacks_per_hectare`, `sacks_per_alqueire_paulista`, `sacks_per_alqueire_mineiro`, `cost_per_sack`), ordered by the propriedade's name (`None` first) and the talhão's; and the safra's totals: the planted area, `total`, `final_grams`, and the same ratios over the totals (the three costs per area included, and `cost_per_sack` over the plantios with a colheita only, see The figures); and the amounts of Outside the talhões, with `payroll_hidden`. A plantio without colheita has its cost, and `null` for the rest |

A plantio of a removed talhão still appears in both, as history.
