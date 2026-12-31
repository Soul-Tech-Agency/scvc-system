# Applications

An application (aplicação) records products from the farm's own stock used on a plantio: when (start and end dates), how much of each (the dose per area and the quantity really taken), and, optionally, the area one bomba covers. The products leave the stock in `inventory`, at their average cost, and that cost becomes the plantio's.

## The stock

`farming` asks `inventory` for the exits by event, as `weighing` does for a ticket, and keeps each answer on the application.

| `stock_status` | Meaning |
|---|---|
| `Requested` | `FieldApplicationStockRequested` was published; waiting for `inventory` |
| `Posted` | `inventory` registered one `Exit` per item; each item keeps its `movement_id` and `cost` |
| `Rejected` | `inventory` refused it; nothing left the stock; `stock_rejection` has the code and `rejected_product_id` the product, when the code is about one |
| `ReversalRequested` | `cancel` published `FieldApplicationReversalRequested`; waiting for `inventory` |
| `Canceled` | canceled: its products, if they had left, are back in the stock; final |

- **`register`** checks the balances first: for each item, the farm's own stock of the product (`StockDirectory.quantity` with `owner_id` and `harvest_id` `None`) must hold the item's quantity, or it answers 422 `insufficient_stock` naming the product, and writes nothing. Otherwise it saves the application as `Requested` with the event, in one transaction. The check is a convenience: `inventory` checks again when it registers the exits, so a balance taken meanwhile still ends in `Rejected`.
- **The exits:** one `Exit` per item, in the company's own stock, with origin `FieldApplication(application_id)`, `occurred_at` the start of `started_on` in Brasília time, and `used_in_harvest_id` the plantio's safra, so the safra's costs in `inventory` include them (see Field applications in `crates/inventory/docs/tickets-and-purchases.md`). All the items leave together, or none.
- **The answers** change the application only in the status that waits for them (`Requested` or `ReversalRequested`); any other answer is ignored. `FieldApplicationStockPosted` → `Posted`, keeping each item's `movement_id` and `cost`; `FieldApplicationStockRejected` → `Rejected`; `FieldApplicationStockReversed` → `Canceled`; `FieldApplicationReversalRejected` → back to `Posted`, with the code in `stock_rejection`.
- **`resend`** ("Lançar de novo"), only for a `Rejected` application (`application_not_resendable`): the same check of the balances, then `Requested` with a new event, clearing `stock_rejection` and `rejected_product_id`. The items don't change: to change them, cancel and register again.
- **`cancel`**: a `Posted` application becomes `ReversalRequested` and publishes `FieldApplicationReversalRequested`; `inventory` reverses its exits, which return each product with the cost it left with. A `Rejected` one becomes `Canceled` at once, with no event. While `Requested` or `ReversalRequested`, `application_awaiting_stock`; a `Canceled` one, `application_canceled`.
- An application never changes otherwise: a mistake is canceled and registered again, and the canceled one stays listed, with its items and their costs as history.
- Only `Posted` applications count in a plantio's costs (see `docs/costs-and-yield.md`).
- **Closed month (#129 slice 2b):** exits whose `occurred_at` falls in a month closed in the financeiro are refused by `inventory` with `period_closed`: the application ends `Rejected` and is sent again after the owner reopens the month (`crates/inventory/docs/period-close.md`).

## Entities

### Application

Aggregate: loaded and saved with its items, with a `version`.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| planting_id | `Uuid` | a plantio of the company, not removed, whose talhão isn't removed (`field_removed`) |
| started_on | `NaiveDate` | required; not in the future (Brasília's today) |
| ended_on | `Option<NaiveDate>` | not before `started_on` and not in the future |
| applied_area_m2 | `i64` | greater than 0 and at most the plantio's `planted_area_m2`; starts as the plantio's |
| area_per_pump_m2 | `Option<i64>` | the area one bomba covers ("Q/bomba"), greater than 0; typed in alqueires or hectares and kept in m² |
| operation | `Option<FieldOperation>` | |
| machine_id | `Option<Uuid>` | the machine that did it (`docs/machines.md`), active when the application is registered; it changes no cost. The applications registered before the field have none |
| notes | `Option<String>` | |
| items | `Vec<ApplicationItem>` | 1 to 50, each product at most once |
| stock_status | `StockStatus` | see The stock |
| stock_rejection | `Option<String>` | the code of `inventory`'s last refusal |
| rejected_product_id | `Option<Uuid>` | the product that refusal was about, if any |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |

### ApplicationItem

| Field | Type | Rules |
|---|---|---|
| product_id | `Uuid` | a product of the company, not removed, outside the `Grain` category (`ProductCatalog`): seeds, fertilizers, soil amendments, agrochemicals, biologicals, fuel, and the others |
| dose_per_area | `i64` | greater than 0; in the product's smallest unit (milliliters, grams, units) per `dose_area_unit`, as typed: 100 ml per alqueire is `100`, 2,5 L per alqueire is `2500` |
| dose_area_unit | `AreaUnit` | the area unit of the dose; the form starts with `AlqueirePaulista` |
| quantity | `i64` | greater than 0; what leaves the stock, in the product's smallest unit |
| movement_id | `Option<Uuid>` | the item's `Exit`, once `Posted` |
| cost | `Option<i64>` | cents; the cost `inventory` gave the exit, once `Posted` |

- **The suggested quantity:** the form suggests `dose_per_area × applied_area_m2 / unit_m2` (rounded half up) and the user may change it to what was really used; the dose stays as typed.
- **Computed, never received** (answered when `area_per_pump_m2` is set): each item's `dose_per_pump` = `round(dose_per_area × area_per_pump_m2 / unit_m2)`, in the product's smallest unit, and the application's `pumps` = `applied_area_m2 × 100 / area_per_pump_m2`, in hundredths, rounded half up.

Example (their sheet): Talhão A in Soja 2025/26 with 100 alqueires paulistas (2.420.000 m²), 10 alqueires por bomba (242.000 m²), Disperse at 100 ml per alqueire paulista: suggested 10.000 ml (10 L), 1.000 ml (1 L) per bomba, 10,00 bombas. With 30 L of Disperse worth R$ 1.500,00 in stock, the exit of 10 L costs R$ 500,00, and 20 L worth R$ 1.000,00 remain.

### Value objects

- `StockStatus`: `Requested`, `Posted`, `Rejected`, `ReversalRequested`, or `Canceled`. Stored as `requested` / `posted` / `rejected` / `reversal_requested` / `canceled`.
- `FieldOperation`: `Planting` (Plantio), `Fertilizing` (Adubação), `Spraying` (Pulverização), `Fueling` (Abastecimento), or `Other` (Outra). Stored as `planting` / `fertilizing` / `spraying` / `fueling` / `other`.
- `AreaUnit`: see `docs/fields-and-plantings.md`.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `field_application:create` | see Application and The stock |
| get / list | owner or `field_application:read` | `list` ordered by `started_on DESC, created_at DESC, id DESC`; filters: `planting_id`, `field_id`, `harvest_id`, `property_id`, `product_id`, `stock_status`, and a period by `started_on` |
| resend | owner or `field_application:create` | `ResendApplicationUseCase`; see The stock |
| cancel | owner or `field_application:delete` | `CancelApplicationUseCase`; see The stock |
| apply_stock_result | `System` only | `ApplyApplicationStockResultUseCase`, called by the subscribers of `inventory`'s four answers (see `docs/integration.md`) |
| update / remove / purge | — | not exposed: an application is canceled, never changed or deleted (the company purge deletes it) |

## Routes

- `POST /field-applications` takes `planting_id`, `started_on`, `ended_on`, `applied_area_m2`, `area_per_pump_m2`, `operation`, `machine_id`, `notes`, and `items` (`product_id`, `dose_per_area`, `dose_area_unit`, `quantity`). An `invalid` error on an item names its field as `items.<index>.<field>`.
- An application carries its plantio's `field_name`, `property_name`, and `harvest_name`, `stock_status`, `stock_rejection`, `rejected_product_id` and its name, `pumps`, and each item's product names and unit, `dose_per_pump`, `movement_id`, and `cost`.
- `POST /field-applications/{id}/resend` and `/cancel` have no body and answer the application.

## Retries of a register

`POST /field-applications` takes an optional `Idempotency-Key` (`crates/shared_kernel/docs/register-retries.md`), kept in `farming.write_idempotency` for 7 days. The same key and body again answers 200 with the application it saved, and saves nothing: no other application, action or event to the stock. A caller with `field_application:read` gets the application as it is now. Without it, it comes as it was created, without what the stock answered since. An application canceled since answers `idempotency_record_removed`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `insufficient_stock` | 422 | Saldo insuficiente de {produto} no estoque. | `register` or `resend` when the farm's own stock doesn't hold an item's quantity (field `items.<index>.quantity`) |
| `application_not_resendable` | 422 | Só uma aplicação recusada pelo estoque pode ser lançada de novo. | `resend` of an application not `Rejected` |
| `application_awaiting_stock` | 422 | Aguarde o estoque responder antes de cancelar a aplicação. | `cancel` while `Requested` or `ReversalRequested` |
| `application_canceled` | 422 | Esta aplicação já foi cancelada. | `cancel` of a `Canceled` application |
| `field_removed` | 422 | Este talhão foi removido. | `register` on a plantio of a removed talhão |

`invalid` messages: a `Grain` product "Escolha um insumo do estoque da fazenda." (`items.<index>.product_id`); a product twice "Este produto já está na aplicação."; an inactive machine "Esta máquina está desativada. Escolha outra." (`machine_id`; one the company doesn't have is a 404); an end before the start "A data final não pode ser antes da inicial."; a date in the future "A data não pode ser no futuro."; an applied area above the plantio's "A área aplicada não pode passar da área plantada."; no items "Informe ao menos um produto.".

The screen shows a `Rejected` application's code in words: `insufficient_stock` "Saldo insuficiente de {produto} no estoque.", `product_not_found` "O produto {produto} não está mais no estoque.", `product_is_grain` "Grão não entra em aplicação.", `harvest_not_found` "A safra do plantio foi removida.", `invalid` "O estoque recusou a quantidade.", and any other code "O estoque recusou a aplicação. Código: {código}".

A cancellation `inventory` refused (`FieldApplicationReversalRejected`) puts the application back in `Posted`, with the code in `stock_rejection`; the screen says why, in words: `period_closed` "O mês mm/aaaa estava fechado. Se ainda estiver, um dono precisa reabrir o mês antes." (the month of the application's date; the refusal is stored, so it also shows after the month was reopened) (*proposed*; the cancellation takes the date of the application), `movement_not_found` "O estoque não encontrou as saídas desta aplicação. O cancelamento não foi feito.", `invalid` "O estoque não conseguiu devolver os produtos desta aplicação. O cancelamento não foi feito.", and any other code "O estoque recusou o cancelamento. Código: {código}". These are the only codes `ReverseFieldApplicationStockUseCase` answers (see Field applications in `crates/inventory/docs/tickets-and-purchases.md`); the cancel can be tried again.

## Tables

| Table | Description |
|---|---|
| `farming.applications` | applications; with `version`; `CHECK` constraints tying `stock_rejection` to `rejected`/`posted` and the dates (`ended_on >= started_on`); indexes on `(company_id, started_on)`, `planting_id`, and `machine_id` |
| `farming.application_items` | the items, in the order typed (`position`); primary key `(application_id, product_id)`; `CHECK (dose_per_area > 0)`, `CHECK (quantity > 0)`; `movement_id` and `cost` set together; index on `product_id` |
| `farming.write_idempotency` | the `Idempotency-Key`s of its registers (see `crates/shared_kernel/docs/register-retries.md`) |
