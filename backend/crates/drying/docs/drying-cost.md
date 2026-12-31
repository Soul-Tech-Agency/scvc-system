# Custo de secagem e limpeza

What drying and cleaning cost per saca in a period: the expenses the owner chose, each with the part of it that is the dryer's, over the grain received at the scale. It is compared with the drying and cleaning fee the company charges per saca (`finance`'s settings), which is charged on every saca a producer withdraws, wet or dry; so the report shows both the cost per saca received (the one the fee is compared with) and the cost per saca that went through the dryer.

- **The costs** come from `finance`'s expense categories: firewood (bought by the metro, the metro estéreo, as is usual for firewood; about R$ 175 to R$ 180 each), energy, water, the dryer staff's pay (a category such as "Salários da secagem", until backlog #37 records each employee's pay), maintenance, and any other the owner adds. A category counts in full or in part (Energia 80 %, when part of the energy isn't the dryer's); a dryer with its own meter can have its own category at 100 %.
- **A category's amount in the period** is what `finance` gives (`FinanceDirectory.category_expenses`): the installments of its payables due in the period (the category report's `due`, "previsto"), plus its manual outgoing lançamentos dated in the period (bills paid on the spot, without a payable). A bill due after the period's end falls out of it, unless the period is widened.
- **The grain** comes from `weighing` (`TicketDirectory.inbound_totals`): the inbound tickets with their second weighing in the period (Brasília dates, both included), not removed and not pesagem avulsa, with a final weight above 0 and a product linked to a `Grain` product (`ProductCatalog`). Their final weight (after the discounts), the weight the stock takes and the producer's withdrawals and the fee are counted on, is the grain received; the part of it whose ticket has a discount that was marked as moisture when the ticket arrived (or later, when the person chose to reach the tickets already received), with more than 0 kg is the grain that went through the dryer. A scale's moisture code is marked once, in `weighing` (see DiscountAlias in `crates/weighing/docs/linking.md`).
- **One cost for all grains:** the report doesn't split the cost between crops; it lists the grain received of each product, for reference.
- Nothing is stored but the items: the report is computed on each read, so a changed bill or ticket changes it at once.

## Entities

### DryingCostItem

One category that counts in the cost. The company's items form a list, replaced as a whole.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| category_id | `Uuid` | an `Expense` category of the company, not removed (`FinanceDirectory.categories`); at most once in the list |
| share | `i16` | the percentage that counts, from 1 to 100 |
| position | `i16` | its order in the list |

The list has at most 50 items. A category removed later in `finance` stays in the list, with its name `null` and nothing to count.

## The figures

| Figure | Formula | Unit |
|---|---|---|
| each item's `total` | the category's amount in the period | cents |
| each item's `counted` | `total × share / 100` | cents |
| `cost` | sum of the items' `counted` | cents |
| `received_kg`, `dried_kg` | sums over the tickets (see the grain above) | kg |
| `received_sacks`, `dried_sacks` | `kg × 100 / 60` | hundredths of a saca |
| `cost_per_received_sack`, `cost_per_dried_sack` | `cost × 60 / kg` | cents; `null` with 0 kg |
| `fee_per_sack` | `finance`'s `drying_cleaning_fee_per_sack` | cents; `null` while not set |
| `difference_per_sack` | `fee_per_sack − cost_per_received_sack` | cents; positive when the fee covers the cost; `null` when either is |

Example: from 01/02/2026 to 30/04/2026, Lenha R$ 50.000,00 at 100 %, Energia R$ 30.000,00 at 80 %, Água R$ 2.000,00 at 100 %, and Salários da secagem R$ 24.000,00 at 100 % cost R$ 100.000,00; 12.000.000 kg received (200.000,00 sacas), 7.500.000 kg of them with a moisture discount (125.000,00 sacas): R$ 0,50 per saca received, R$ 0,80 per saca that went through the dryer; with a fee of R$ 1,20, the fee covers the cost with R$ 0,70 per saca to spare.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| cost items get | owner or `drying_cost:read` | the list, in order, with each category's name |
| cost items update | owner or `drying_cost:update` | `UpdateDryingCostItemsUseCase`, `PUT /drying/cost-items` with `{ items: [{ category_id, share }] }`: replaces the list; an empty list clears it |
| report | owner or `drying_cost:read` | `DryingCostReportUseCase`, `GET /drying/reports/cost?from=&to=`: `from` and `to` are dates, `from` not after `to`; answers `from`, `to`, `items` (`category_id`, `category_name`, `total`, `share`, `counted`), `cost`, `received_kg`, `dried_kg`, `received_sacks`, `dried_sacks`, `cost_per_received_sack`, `cost_per_dried_sack`, `fee_per_sack`, `difference_per_sack`, and `products` (`product_id`, `product_name`, `received_kg`, `dried_kg`), ordered by product name. In a call of the assistant whose period isn't whole months that ended, no payroll: a payroll category has no line, and neither it nor an employee's pay in another category is in any figure, as the total of a day could be one person's pay (2026-12-31, as in `finance`'s reports); the answer then has `payroll_left_out: true`, which only the assistant ever gets, and `backend/mcp` says in words that the cost, the cost per saca and the difference to the fee are without it |

The screens: each item's line opens `finance`'s payables of that category due in the period and its lançamentos in the period; with no fee set, the report says "Taxa de secagem e limpeza não definida." with a link to the settings for the owner; with no grain received, the costs per saca show "—" and "Nenhum grão recebido no período.".

## Errors

`invalid` messages: a share outside 1 to 100 "Informe um percentual entre 1 e 100." (`items.<index>.share`); an income category "Só categorias de despesa entram no custo da secagem." (`items.<index>.category_id`); a category twice "Esta categoria já está no custo."; more than 50 items; `from` after `to` "A data inicial não pode ser depois da final.".

## Tables

| Table | Description |
|---|---|
| `drying.cost_items` | the list; primary key `(company_id, category_id)`; `CHECK (share BETWEEN 1 AND 100)` |
