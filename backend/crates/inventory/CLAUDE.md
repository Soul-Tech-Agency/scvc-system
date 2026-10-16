# Module: inventory

Products, harvests, and the stock of each product per owner (and, for grain, per harvest), kept as a ledger of movements: entries, exits, transfers (also between companies), adjustments, and losses. It also records the entry or exit of every scale ticket, reverses it when the ticket is reverted, registers the entries of `finance`'s input purchases and the transfers of its grain purchases, keeps the average cost of every product outside grain, and tells `finance` about every movement.

**Not this module's responsibility:**
- Registering partners (the owners of the stock): `party` module
- Weighing trucks and deciding what a ticket moves: `weighing` module
- Prices, purchases, sales, and money: `finance` module, which follows the movements

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Produto | `Product` |
| Categoria | `ProductCategory` |
| Sub-item da categoria (ex.: milho, ureia, diesel S10) | `subcategory` |
| Cultura (milho, soja...) em grãos e sementes | `Crop` |
| Safra | `Harvest` |
| Sem safra | `harvest_id` is `None` |
| Custo médio | a `StockBalance`'s `value` divided by its `quantity` |
| Modo de armazenagem (kg, L, unidade) | `MeasurementUnit` |
| Movimento | `Movement` |
| Linha do movimento (cada saldo que ele muda) | `MovementLine` |
| Origem do movimento (manual, ticket, compra, compra de insumo, estorno) | `MovementOrigin` |
| Entrada | `MovementKind::Entry` |
| Saída | `MovementKind::Exit` |
| Transferência | `MovementKind::Transfer` |
| Transferência entre companhias | a `Transfer` whose destination line is in another company |
| Objetivo da transferência (compra, venda, correção) | `TransferPurpose` |
| Ajuste | `MovementKind::Adjustment` |
| Perda | `MovementKind::Loss` |
| Estorno | `MovementKind::Reversal` |
| Local | the company (`company_id`) |
| Dono | `owner_id` (a `party` partner) |
| Saldo | `StockBalance` |
| Comprador (na saída de venda) | `counterparty_id` |

## Quantities

- Every quantity is an integer (`i64`, `BIGINT` in the database) in the smallest unit of the product's `MeasurementUnit`: grams for `Kilogram`, milliliters for `Liter`, units for `Unit`.
- The API receives and returns quantities in that smallest unit. Converting to kg or L for display is the frontend's job.

## Stock and owners

- Stock is kept per company (the location), product, and owner, and grain also per harvest (see Harvests). A movement happens in the active company; only a transfer between companies also reaches another one (see Transfer between companies).
- The owner is a `party` partner (`owner_id`). `None` means the company's own stock.
- `inventory` stores only partner ids and never reads `party`'s tables. A movement checks its owners through the `PartnerDirectory` port (see Ports), and the stock responses embed the partners' names through the same port (see Routes).
- The balance of a product for an owner is never negative. A movement that would make it negative is rejected, and nothing is written.

## Entities

### Product

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company |
| category | `ProductCategory` | required; carries the sub-item (see Value objects); cannot change after creation |
| unit | `MeasurementUnit` | required; must be allowed by the category or sub-item; cannot change after creation |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Invariants:**
- Every category except `Other` has a list of sub-items, and a product in it always carries one. In code, `ProductCategory` is an enum with data (`ProductCategory::Grain(Crop)`, `ProductCategory::Fuel(FuelType)`, and so on), so an invalid combination can't exist.
- The category or the sub-item can restrict the product's unit (see Value objects).
- In the API and in the database, the category and its sub-item are two fields: `category` and `subcategory` (`NULL` only for `Other`).

### Harvest

A harvest (safra) of one crop, registered by the company, farm or grain merchant alike (e.g., "Soja 2025/26", from 2025-09-01 to 2026-04-30).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among harvests not removed |
| crop | `Crop` | required; the crop of the `Grain` products whose stock it holds; cannot change after creation |
| starts_on | `NaiveDate` | required |
| ends_on | `NaiveDate` | required; not before `starts_on` |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Invariant:** two harvests of the same crop in the company never overlap (`DomainError::Rule` with code `harvest_overlap`); harvests of different crops can.

### Movement

An entry in the stock ledger. Aggregate: a header and its lines, one per balance it changes. Movements are never edited or deleted: a mistake is corrected with a new movement (a `Correction` transfer to the right owner or harvest, an adjustment, or a reversal; see Reversing a movement and Tickets). The one exception is the company purge (`CompanyPurged`), which deletes the purged company's movements (see Transfer between companies).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | the active company where it was registered; for a transfer between companies, the origin |
| kind | `MovementKind` | required |
| origin | `MovementOrigin` | where it comes from (see Value objects) |
| transfer_purpose | `Option<TransferPurpose>` | required for a `Transfer` inside one company; absent for the other kinds and for a transfer between companies; must match the lines (see Transfer purposes) |
| reason | `Option<String>` | required for `Adjustment` and `Loss`; optional for the other kinds |
| counterparty_id | `Option<Uuid>` | only for `Exit`: the buyer, when the exit is a sale; must exist in the company (checked with `PartnerDirectory`); from a ticket, the event's `counterparty_id` |
| used_in_harvest_id | `Option<Uuid>` | only for an `Exit` or a `Loss` of a product outside `Grain`: the harvest the item was used in, of any crop (see Harvests) |
| occurred_at | `DateTime<Utc>` | when the movement happened; defaults to now; cannot be in the future |
| created_at | `DateTime<Utc>` | set in `new` |
| lines | `Vec<MovementLine>` | the balances it changes: two for a `Transfer` (and its reversal), one for the other kinds |

### MovementLine

One balance a movement changes. Exists only inside a `Movement`.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | the balance's company: the movement's, except on the destination line of a transfer between companies |
| product_id | `Uuid` | a product of that company, not removed (except an input purchase's entry, see Input purchases) |
| owner_id | `Option<Uuid>` | whose stock it is; `None` = the company's own stock; a partner must exist in the line's company (`PartnerDirectory`) |
| harvest_id | `Option<Uuid>` | for a `Grain` product: the balance's harvest, a harvest of the line's company of the product's crop, or `None` (sem safra); always `None` for other products (see Harvests) |
| quantity | `i64` | never 0; positive adds to the balance, negative takes out |
| cost | `i64` | for a product outside `Grain`: the value in cents it adds to or takes out of the balance, with the sign of `quantity` (see Average cost); 0 for grain |

The lines of each kind:

| Kind | Lines |
|---|---|
| `Entry` | one, positive |
| `Exit` | one, negative |
| `Transfer` | two with opposite quantities: the origin (negative), then the destination (positive): another owner, another harvest, or both in the same company, or a balance of another company |
| `Adjustment` | one, positive for an increase and negative for a decrease (the request says `direction`) |
| `Loss` | one, negative |
| `Reversal` | the lines of the movement it reverses, with their signs flipped |

### StockBalance

The current quantity of a product for an owner and, for grain, a harvest. It is maintained by the movement lines, in the same transaction, and never written any other way.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| product_id | `Uuid` | |
| owner_id | `Option<Uuid>` | `None` = the company's own stock |
| harvest_id | `Option<Uuid>` | only for `Grain` products: the harvest; `None` = sem safra, and always `None` for other products |
| quantity | `i64` | greater than or equal to 0 |
| value | `i64` | only for products outside `Grain`: the stock's value in cents, for the average cost (see Average cost); always 0 for grain |

### Value objects

- `ProductCategory`: fixed enum. Every category except `Other` has its own list of sub-items, and some restrict the product's unit. **The sub-item lists are in `docs/product-categories.md` (in this module): read that file when working on `ProductCategory` or its sub-items.** Adding a category, a sub-item list, or a sub-item means changing the enums and adding a migration that updates the `CHECK` constraint on `inventory.products`.

| Variant | Stored as | Business term (pt-BR) | Sub-items | Allowed units |
|---|---|---|---|---|
| `Grain` | `grain` | Grãos | `Crop` | `Kilogram` |
| `Seed` | `seed` | Sementes | `Crop` | `Kilogram` or `Unit` |
| `Fertilizer` | `fertilizer` | Fertilizantes | `FertilizerType` | any |
| `SoilAmendment` | `soil_amendment` | Corretivos de solo | `SoilAmendmentType` | any |
| `Agrochemical` | `agrochemical` | Defensivos agrícolas | `AgrochemicalType` | any |
| `Biological` | `biological` | Biológicos e inoculantes | `BiologicalType` | any |
| `AnimalFeed` | `animal_feed` | Rações e nutrição animal | `FeedType` | any |
| `Veterinary` | `veterinary` | Saúde animal | `VeterinaryType` | any |
| `Fuel` | `fuel` | Combustíveis | `FuelType` | set by each sub-item |
| `Lubricant` | `lubricant` | Lubrificantes | `LubricantType` | any |
| `Packaging` | `packaging` | Embalagens | `PackagingType` | any |
| `Parts` | `parts` | Peças e manutenção | `PartType` | any |
| `Ppe` | `ppe` | EPI | `PpeType` | any |
| `Other` | `other` | Outros | — | any |

- `MeasurementUnit`: `Kilogram` (kept in grams), `Liter` (kept in milliliters), or `Unit` (kept in units). Stored as `kilogram` / `liter` / `unit`.
- `MovementKind`: from `shared_kernel`, because `finance` reads it in `MovementRegistered`: `Entry`, `Exit`, `Transfer`, `Adjustment`, `Loss`, or `Reversal`, stored as `entry` / `exit` / `transfer` / `adjustment` / `loss` / `reversal`.
- `MovementOrigin`: an enum with data, stored as two columns, `origin` and `origin_id`:

| Variant | `origin` | `origin_id` | Kinds |
|---|---|---|---|
| `Manual` | `manual` | `NULL` | any but `Reversal`; registered through the API |
| `Ticket(ticket_id)` | `ticket` | the `weighing` ticket | `Entry` and `Exit` (see Tickets); not unique, because a ticket can be posted, reversed, and posted again |
| `Purchase(purchase_id)` | `purchase` | the `finance` purchase | a `Transfer` with purpose `Purchase` (see Purchases); unique |
| `InputPurchase(input_purchase_id)` | `input_purchase` | the `finance` input purchase | `Entry`, one per item (see Input purchases) |
| `Reversal(movement_id)` | `reversal` | the movement it reverses, in the same company | `Reversal`; unique, so a movement is reversed at most once |

- `AdjustmentDirection`: `Increase` or `Decrease`; only in an adjustment's request, to set its line's sign.
- `TransferPurpose`: from `shared_kernel`, because `finance` reads it in `MovementRegistered`: `Purchase`, `Sale`, or `Correction`, stored as `purchase` / `sale` / `correction` (see Transfer purposes).

## Harvests

- **Grain is kept per harvest.** A balance of a `Grain` product also has a `harvest_id`: a harvest of the product's crop, or `None` (sem safra). João's soybean of 2024/25 and of 2025/26 are two balances.
- **An inbound ticket** goes to the company's harvest of the product's crop whose period contains the date of the ticket's `occurred_at` (its second weighing, in Brasília time), not the date it reached the system, so a retroactive ticket falls in the right harvest. When no harvest contains that date, it goes in without one (`None`), to be fixed with a `Correction` transfer.
- **An outbound ticket** comes out of the most recent harvest of the product's crop (latest `starts_on`) that started on or before that date and in which the owner has enough for the whole quantity; failing that, of the owner's balance without harvest. If none has enough, it is `insufficient_stock`. A user can choose another harvest for the ticket in `weighing`.
- **Other movements of grain** carry the harvest the user chooses, or `None`. The frontend suggests one by the same rules as tickets (for an exit, the most recent harvest), and the user can pick an earlier one. A `Purchase` or `Sale` transfer keeps the harvest on both lines; a `Correction` can change it.
- **Other products** (fuel, fertilizer, seeds, parts...) aren't kept per harvest: their lines and balances have `harvest_id` `None`. An `Exit` or a `Loss` of one can say which harvest the item was used in (`used_in_harvest_id`, optional), so the company knows how much of each item went to each harvest; the same stock can be used in several harvests.
- Changing a harvest's dates doesn't move stock already in it.

## Average cost

Products outside `Grain` (fuel, fertilizer, seeds, parts...) are valued at the weighted average cost (custo médio): each balance keeps its `value` in cents next to its `quantity`, and the average cost is `value / quantity`. Grain isn't valued here: its prices are in `finance`.

- A positive line of an `Entry` adds its `cost` to the value: its item's cost, for an input purchase's entry (see Input purchases); the cost the user types, for a manual one (e.g., the opening stock; it can be 0). An `Adjustment` increase does the same, with the cost the user types.
- A negative line (an `Exit`, a `Loss`, an `Adjustment` decrease, a `Transfer`'s origin) takes `round(value × moved quantity / quantity)` out of its balance (half up, computed in `i128`); that is the line's `cost`, and a `Transfer`'s destination line adds the same amount to its balance.
- A `Reversal`'s lines carry the reversed lines' costs with their signs flipped: the reversal of an `Entry` takes the entry's cost out, and that of an `Exit` puts its cost back.
- When a balance's quantity reaches 0, its value becomes 0, so rounding leftovers don't pile up. The value is never negative: a reversal that would take out more than there is leaves it at 0.
- The cost of an `Exit` or a `Loss` with a `used_in_harvest_id` is what that harvest spent on the item (see the harvest `costs` usecase).

Example: the company buys 2,000 L of diesel for R$ 12.000,00, then 1,000 L for R$ 6.300,00: 3,000 L worth R$ 18.300,00, an average of R$ 6,10 per liter. An exit of 1,200 L used in Soja 2025/26 costs R$ 7.320,00, which goes to that harvest, and 1,800 L worth R$ 10.980,00 remain.

## Input purchases

`finance` registers purchases of supplies and publishes `InputPurchaseRegistered` (see Events). `RegisterInputPurchaseEntriesUseCase` registers one `Entry` per item, with origin `InputPurchase(input_purchase_id)`, the event's `occurred_at`, and one line in the company's own stock (`owner_id` is `None`) with the item's `quantity` and `cost`, all in one transaction. The purchase already happened, so it registers them even if a product was removed since, but not if it was purged (see Concurrency). An item whose `quantity` isn't positive or whose `cost` is negative fails the event with a fixed error ("Um item da compra de insumos tem quantidade ou custo inválido."), registering nothing: there is no rejection event for input purchases, so the event is retried until it fails for good, to be investigated.

A purchase typed wrong is undone by reversing any of its entries (see Reversing a movement): all of its entries are reversed together, or none if the stock no longer has them all (`insufficient_stock`). `finance` then cancels the purchase.

## Purchases

A grain purchase is registered in `finance`, with its price and payment, which publishes `PurchaseRegistered`. `RegisterPurchaseTransferUseCase` carries it out: a `Transfer` with purpose `Purchase`, origin `Purchase(purchase_id)`, and the event's `occurred_at`, whose lines take the event's `quantity` from `(producer_id, harvest_id)` and add it to the company's own stock in the same harvest.

- It checks, in this order, and at the first failure answers `PurchaseRejected` with the code: the `quantity` is positive (`invalid`); the product exists in the company and isn't removed (`product_not_found`); the producer exists in the company (`owner_not_found`, `PartnerDirectory`); the harvest, when set, exists and is of the product's crop (`harvest_not_found`); the producer has the quantity (`insufficient_stock`). An answer without a movement writes only the inbox entry and the event, with `outbox::enqueue_events`, as for tickets.
- A purchase registered by mistake is undone by reversing its transfer (see Reversing a movement).

## Transfer purposes

A transfer inside one company says why the stock changes owner or harvest, so `finance` never guesses it from the lines.

| Purpose | Business term (pt-BR) | Origin line → destination line | For `finance` |
|---|---|---|---|
| `Purchase` | Compra | a partner → the company's own stock, in the same harvest; only from `finance` (see Purchases) | the company buys that grain from the partner |
| `Sale` | Venda | the company's own stock → a partner, in the same harvest | the company sells that grain to the partner |
| `Correction` | Correção | any owner and harvest → another owner, another harvest, or both | neither: it fixes stock recorded under the wrong owner or harvest |

A purpose whose lines don't match its row is `DomainError::Invalid` with field `transfer_purpose`. Inside one company, a transfer's two lines always differ in owner, harvest, or both.

## Reversing a movement

A `Purchase` or `Sale` transfer, or an input purchase's entry, registered by mistake is undone with `ReverseMovementUseCase` (`POST /movements/{id}/reverse`):

- Only for a `Transfer` with purpose `Purchase` or `Sale`, or an `Entry` with origin `InputPurchase`, that wasn't reversed yet; otherwise `DomainError::Rule` with code `movement_not_reversible`. A `Correction` is undone with another `Correction`, and a ticket's movement through `weighing`.
- It registers a `Reversal` with origin `Reversal(movement_id)`, the reversed movement's lines with their signs flipped, and `occurred_at` = now. For an input purchase's entry, it does so for every entry of that purchase, in one transaction (see Input purchases). If a balance no longer has the quantity (e.g., the company already sold the grain it bought), it is `insufficient_stock`, and nothing is written.
- `finance` then cancels the purchase, the sale, or the input purchase and removes its title; if the title already has settlements, it keeps both, marked `Reverted`. To undo a purchase already paid, remove the settlement first (estorno da baixa), then reverse the transfer.

## Transfer between companies

A `Transfer` whose destination line is in another company moves stock from the active company to another company of the same owner.

- Two companies have the same owner when their documents have the same root (the kernel's `Document::root()`): the same CPF, or CNPJs with the same first 8 characters (matriz and filiais). The documents come from the `CompanyDirectory` port. Otherwise, it returns `DomainError::Rule` with code `companies_not_same_owner`: between different owners, grain moves as a sale, with nota fiscal and freight, and those notes aren't defined yet (see Pending in `crates/fiscal/CLAUDE.md`).
- Only a user can do it, with `movement:create` (or as owner) in both companies: in the active one through `actor.require`, and in the destination through the `MembershipDirectory` port. Otherwise, and for integrations and `System`, it returns `UseCaseError::Forbidden`.
- The destination line's product is read from this module's own tables with the destination's `company_id`, after the membership check: a product of the destination company, not removed, with the same category, sub-item, and unit as the origin line's. So is its harvest, for grain: a harvest of the destination company with the same crop, or `None`. Its owner, when set, must exist in the destination company (`PartnerDirectory` with the destination's `company_id`).
- The movement is visible in both companies: movement `get` and `list` return the movements with a line in the active company. These reads, and the checks above, are the only ones in this module outside the active company.
- When the grain is weighed at both ends, the origin's outbound ticket and the destination's inbound ticket already record the exit and the entry (see Tickets). A transfer between companies is for moves without tickets.
- **Purging a company (`CompanyPurged`):** while any company of a transfer between companies still exists, the movement and both its lines stay unchanged, as that company's history. The purge of the last of its companies, in either order, deletes the movement with all its lines. This module tells a purged company from its own tables, never from `party`: the product `purge` usecase never purges a product in a movement line (see Usecases and Concurrency), but the company purge deletes every product of the company, those in kept transfers included. So a line whose product no longer exists belongs to a company already purged, and that is how a purge sees that the other end of a transfer is gone.

## Tickets

`weighing` asks for the entry or exit of each ticket with `TicketStockRequested`, and for its reversal with `TicketStockReversalRequested` (payloads in Events). The subscribers call these usecases with `Actor::system(event.request_id, company_id)`.

`PostTicketStockUseCase`:
1. It checks, in this order, and at the first failure answers `TicketStockRejected` with the code: `quantity_grams` is positive (`invalid`); the product exists in the company and isn't removed (`product_not_found`); it is measured in kilograms (`product_unit_not_kilogram`); the owner exists in the company, checked with `PartnerDirectory` (`owner_not_found`); for a `Grain` product, the event's `harvest_id`, when set, is a harvest of the company of the product's crop, not removed (`harvest_not_found`).
2. Otherwise, it registers the `Entry` or `Exit` (origin `Ticket(ticket_id)`; `occurred_at` = the event's, or now if that is in the future; for an `Exit`, `counterparty_id` = the event's; one line with the product, the owner, `quantity_grams` with the kind's sign, and, for a `Grain` product, the event's `harvest_id` or else the one Harvests gives) and answers `TicketStockPosted` with the movement's id, in the same transaction. If an `Exit` hits `insufficient_stock` (see Concurrency), the movement is not written, and it answers `TicketStockRejected` with that code.

`ReverseTicketStockUseCase`:
1. It checks that the movement is an `Entry` or `Exit` with origin `Ticket` of that ticket in the company, and answers `TicketStockReversalRejected` with `movement_not_found` otherwise.
2. If that movement was already reversed, it answers `TicketStockReversed` with that reversal's id and does nothing else.
3. It checks that the movement's product isn't removed, and answers `TicketStockReversalRejected` with `product_not_found` otherwise. A reversal that can't be built from the stored lines answers `invalid`.
4. Otherwise, it registers the `Reversal` (origin `Reversal(movement_id)`; `occurred_at` = now) and answers `TicketStockReversed` with the reversal's id, in the same transaction. Reversing an `Entry` takes the quantity back out of the owner's balance: if it hits `insufficient_stock`, nothing is written, and it answers `TicketStockReversalRejected` with that code.

An answer without a movement changes no data: it writes only the inbox entry and the event, with `outbox::enqueue_events` and no `ActionPerformed`. `weighing` records the result on the ticket.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
product:create  product:read  product:update  product:delete
harvest:create  harvest:read  harvest:update  harvest:delete
movement:create  movement:read
stock_balance:read
```

## Usecases

### Product

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `product:create` | name unique within the company; see the invariants in Product |
| get / list | owner or `product:read` | `list` filters: `category`, `subcategory`, and `search` (by name) |
| update | owner or `product:update` | only the name can change; `category` (with its sub-item) and `unit` cannot |
| remove | owner or `product:delete` | blocked while any of its balances is not zero |
| purge | owner only | only for products that are in no movement line; publishes `ProductPurged` |

### Harvest

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `harvest:create` | name unique within the company; see the invariant in Harvest |
| get / list | owner or `harvest:read` | `list` is ordered by `starts_on DESC, id DESC`; filters: `crop`, and a date (the harvests that contain it) |
| update | owner or `harvest:update` | the name and the dates, with the same rules; `crop` cannot change |
| remove | owner or `harvest:delete` | blocked while any of its balances is not zero (`harvest_has_stock`) |
| purge | owner only | only for a harvest no movement ever used, in a line or as `used_in_harvest_id` (`harvest_in_use`) |
| costs | owner or `harvest:read` | `HarvestCostsUseCase`, `GET /harvests/{id}/costs`: for each product outside `Grain`, the quantity and the cost used in the harvest (the `Exit`s and `Loss`es with that `used_in_harvest_id`, minus their reversals), and their total |

### Movement

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `movement:create` | origin `Manual`; see Movement, Stock and owners, and Transfer between companies; a `Reversal` never comes in its request (see Tickets and Reversing a movement), nor a `Purchase` transfer, which comes only from `finance` (see Purchases); for a product outside `Grain`, a manual `Entry` and an `Adjustment` increase carry the `cost` the user types (see Average cost); updates the balances in the same transaction (see Concurrency) |
| get / list | owner or `movement:read` | with its lines; see Transfer between companies for what each company sees; `list` filters: `product_id`, `owner_id`, and `harvest_id` (in any line of the active company), `kind`, `used_in_harvest_id`, `origin` with `origin_id` (e.g., the movements of a ticket or of an input purchase), and a period by `occurred_at` |
| post_ticket_stock | `System` only | `PostTicketStockUseCase`; see Tickets |
| reverse_ticket_stock | `System` only | `ReverseTicketStockUseCase`; see Tickets |
| reverse | owner or `movement:create` | `ReverseMovementUseCase`; see Reversing a movement |
| register_input_purchase_entries | `System` only | `RegisterInputPurchaseEntriesUseCase`, called by the `InputPurchaseRegistered` subscriber; see Input purchases |
| register_purchase_transfer | `System` only | `RegisterPurchaseTransferUseCase`, called by the `PurchaseRegistered` subscriber; see Purchases |
| update / remove / purge | — | not exposed: the ledger is never changed (see Movement) |

### StockBalance

| Usecase | Who can | Rules |
|---|---|---|
| list | owner or `stock_balance:read` | each balance with its `value` and average cost; filters: `product_id`, `owner_id`, `harvest_id`, and the product's `category` and `subcategory` |
| get / register / update / remove / purge | — | not exposed |

## Routes

The standard routes (`/products`, `/harvests`, `/movements`, `/stock-balances`), plus `GET /harvests/{id}/costs` and `POST /movements/{id}/reverse`. Movements have no update, remove, or purge route, and balances only `GET /stock-balances`.

- Stock responses embed what the screens show: each movement line and each balance carries its product's `product_name`, `category`, `subcategory`, and `unit`, the owner's `owner_name` (`PartnerDirectory.names`), and the `harvest_name`; a movement also carries `counterparty_name` and `used_in_harvest_name`. Names come only for the lines of the active company: a line in another company carries only its ids. The API keeps those ids for now, while the data export leaves out the other company's product, owner, and harvest ids (see `export_company` in Public queries); hiding them in the API too is an open question (see Pending). A removed product or harvest keeps its name; a partner `party` no longer finds has `owner_name` `null`.
- The categories, sub-items, and allowed units are bundled in the frontend; the API validates them (`invalid` on `category`, `subcategory`, or `unit`).
- `GET /stock-balances` and `GET /movements` take `company_stock=true` (only the company's own stock) and `without_harvest=true` (only stock without harvest) besides `owner_id` and `harvest_id`; an `owner_id` with `company_stock`, or a `harvest_id` with `without_harvest`, is `invalid`. In movements, `product_id`, the owner, and the harvest match one same line of the active company; `from` and `to` are ISO 8601 times with an offset on `occurred_at`, both included; `origin_id` needs `origin`.
- Balances at zero are hidden unless `include_zero=true`. A balance shows whatever the removal of its product or harvest (e.g., the stock an input purchase puts into a product removed since), with their names. Each balance has its `value` in cents and its `average_cost` in cents per kilogram, liter, or unit (rounded half up), `null` for grain and for an empty balance. They are ordered by product name, then product, owner, and harvest (`None` first).
- Movements are ordered by `created_at DESC, id DESC`. A movement carries `reversed_by_id`, the reversal that undid it; a reversal's `origin_id` is the movement it undid.
- `POST /movements` takes `kind`, `transfer_purpose`, `direction`, `reason`, `counterparty_id`, `used_in_harvest_id`, `occurred_at`, and `lines`: one line, or two for a transfer (the origin, then the destination), each with `company_id` (only on a destination in another company), `product_id`, `owner_id`, `harvest_id`, a positive `quantity`, and `cost` (only on an entry or an increase of a product outside `Grain`). The kind and `direction` give the signs. An `invalid` error on a line names its field as `lines.<index>.<field>` (`lines.1.quantity`).
- `POST /movements/{id}/reverse` has no body and answers the reversed movement, with its `reversed_by_id`.
- `GET /harvests/{id}/costs` answers `{ harvest_id, items, total }`, each item with the product's name, category, sub-item, and unit, ordered by product name. An item's quantity and cost, and the total, are summed without overflow and capped at the largest `BIGINT`.
- `PATCH` bodies carry only the fields that change; an unknown field (such as `category`, `unit`, or `crop`) answers 400 `bad_request`. An update that changes nothing writes nothing.
- Product and harvest names and the movements' `reason` are trimmed, and are `invalid` when they hold a control character or exceed 200 characters, the same technical guard as `party`'s text fields.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/CLAUDE.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `product_name_in_use` | 409 | Já existe um produto com este nome nesta companhia. | product `register` or `update` with the name of another product of the company, not removed |
| `harvest_name_in_use` | 409 | Já existe uma safra com este nome nesta companhia. | harvest `register` or `update` with the name of another harvest of the company, not removed |
| `harvest_overlap` | 422 | O período se sobrepõe ao da safra {nome}, da mesma cultura. | harvest `register` or `update` whose period crosses another harvest of the same crop |
| `harvest_has_stock` | 422 | A safra ainda tem estoque. Zere os saldos dela antes de remover. | harvest `remove` while a balance of it is not zero |
| `harvest_in_use` | 422 | A safra já foi usada em movimentos de estoque e não pode ser apagada. | harvest `purge` of a harvest a movement used |
| `product_has_stock` | 422 | O produto ainda tem estoque. Zere os saldos dele antes de remover. | product `remove` while a balance of it is not zero |
| `product_in_use` | 422 | O produto já está em movimentos de estoque e não pode ser apagado. | product `purge` of a product in a movement line |
| `insufficient_stock` | 422 | Saldo insuficiente. | a movement that would make a balance negative |
| `movement_not_reversible` | 422 | Este movimento não pode ser estornado. | `reverse` of a movement that isn't reversible or already was |
| `companies_not_same_owner` | 422 | A companhia de destino não é do mesmo dono. Entre donos diferentes, o grão vai como venda. | a transfer to a company of another owner |

A product, harvest, or partner that doesn't exist where the request says answers 404 `not_found`. A destination company that doesn't exist, or where the user lacks `movement:create`, answers 403 `forbidden`, so the answer never tells whether a company exists.

A movement whose line would take a balance's quantity or value past the largest number a `BIGINT` holds writes nothing and answers 422 `invalid` on that line's quantity (`lines.<index>.quantity`; for `reverse`, the index of the reversal's line).

The answers to `weighing` and `finance` (`TicketStockRejected`, `TicketStockReversalRejected`, `PurchaseRejected`) carry the codes of Tickets and Purchases, plus `invalid` for an event whose quantity isn't positive or would take a balance past that limit. An input purchase that would take a balance past it fails with its fixed error (see Input purchases). Two requests at the same time can still get the kernel's generic 409 `conflict` from a unique index, the harvests' exclusion constraint (also when writers of the same crop deadlock on it), a removal that finds the stock a movement just put in, or a purge that finds a movement that just used the product or harvest (instead of `product_in_use` or `harvest_in_use`, which the usecase answers before; see Concurrency).

## Concurrency

Each line updates its balance with a single atomic SQL statement, never read and then written:

- Increase: `INSERT ... ON CONFLICT (company_id, product_id, owner_id, harvest_id) DO UPDATE SET quantity = stock_balances.quantity + EXCLUDED.quantity`, with a `WHERE` that writes only while the new quantity and value fit in a `BIGINT`. If no row is affected, roll back the whole movement and answer `invalid` (see Errors).
- Decrease: `UPDATE ... SET quantity = quantity - $q WHERE ... AND quantity >= $q`. If no row is affected, the stock is insufficient: return `DomainError::Rule` with code `insufficient_stock` and roll back the whole movement.
- To match the company's own stock (`owner_id` is `NULL`), compare with `owner_id IS NOT DISTINCT FROM $n`, never with `=`, which is never true for `NULL`. The same goes for `harvest_id`, which is `NULL` for grain without harvest and for every other product.
- A movement with two lines touches two balances. Update them in a consistent order, by `(company_id, product_id, owner_id, harvest_id)` with `None` first, so that two opposite transfers can't deadlock.
- For a product outside `Grain`, the same statements update `value`: an increase adds the cost; a decrease computes the cost from the row's `quantity` and `value` before the update, takes it out (setting `value` to 0 when the quantity reaches 0), and returns it.
- `stock_balances` also has `CHECK (quantity >= 0)` and `CHECK (value >= 0)` as a safety net.
- Removing a product or a harvest locks its row (`FOR UPDATE`) and checks its balances in the same transaction. Purging one locks its row the same way, then checks in a separate statement that no movement uses it, and only then deletes it. A movement locks the rows of its lines' products and harvests, and of its `used_in_harvest_id` (`FOR SHARE`, in id order), before touching the balances. It writes nothing when one of them was purged meanwhile, or, unless it is an input purchase's entry or a reversal, removed: a request answers `not_found`; a ticket or a purchase answers `product_not_found` or `harvest_not_found` (a ticket's reversal, `product_not_found`); an input purchase fails the event as for a product that doesn't exist. So a product or harvest with stock is never removed, one a movement uses is never purged by the product or harvest `purge`, and no movement points to a purged one, whatever runs at the same time. The company purge is the exception: a transfer between companies kept as the other company's history keeps its line in the purged company, pointing to that company's purged product and harvest (see Transfer between companies). A removed product can still gain stock afterwards from an input purchase's entry or a reversal (see Input purchases).
- Purging a company first locks its movements that have a line in another company (`FOR UPDATE`, in id order), then deletes, in a separate statement, the movements whose other companies were all purged, with the company's balances, harvests, and products, and counts what that statement deleted. So when the two ends of a transfer are purged at the same time, the second waits for the first and deletes the transfer, instead of both keeping it, and the counts in the purge's audit record are the rows actually deleted.
- Registering a harvest or saving one (update or remove) first takes a transaction-level advisory lock per company and crop (`pg_advisory_xact_lock(hashtextextended('inventory.harvests:<company_id>:<crop>', 0))`), so writers of the same crop run one at a time and the exclusion constraint answers a plain 409 `conflict` instead of deadlocking. A deadlock (`40P01`) on that path still answers 409 `conflict`, as a safety net.

## Audit

Every movement's `ActionPerformed` (`inventory.movement.<usecase>`, see Audit in `backend/CLAUDE.md`) has the movement in `after`, with its lines:

- `personal_fields` is `["/reason"]`: the reason is free text the user types, and may name people.
- `subject_ids` are the partners it names: the owners of its lines, in either company, and the buyer (`counterparty_id`), so a partner's purge anonymizes them.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `exists(company_id, partner_id)`, `names(company_id, ids)` | `party::find_partners` |
| `MembershipDirectory` | `allows(company_id, user_id, permission)`: whether the user is the owner of that company, or a member with that permission | `party::find_membership` |
| `CompanyDirectory` | `documents(ids)`: the document of each company that exists and isn't removed | `party::find_companies` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_products(company_id, ids)` | `Vec<ProductSummary>` (`id`, `name`, and `category`, `subcategory`, and `unit` as stored, e.g., `grain`, `corn`, `kilogram`) of the products that exist and are not removed | `weighing`, `finance`, and `fiscal`, through their `ProductCatalog` ports |
| `find_harvests(company_id, ids)` | `Vec<HarvestSummary>` (`id`, `name`, `crop` as stored, `starts_on`, `ends_on`) of the harvests that exist and are not removed | `weighing` and `finance`, through their `HarvestCatalog` ports |
| `find_balances(company_id, keys)` | the `quantity` of each balance asked for, by `(product_id, owner_id, harvest_id)`; 0 when there is none | `finance`, through its `StockDirectory` port |
| `export_company(company_id)` | the company's files for its data export, in `estoque/`: `produtos.csv`, `safras.csv`, `movimentos.csv`, `linhas_dos_movimentos.csv` (with each line's cost), and `saldos.csv` (on the day of the export, with the value and the average cost), in the format of `crates/data_export/CLAUDE.md`; it reads a removed company. It carries what the company sees on its own screens: the line of a transfer between companies that is in the other company keeps that company's id, its quantity, and its cost (the company's own line's, with the opposite sign), and leaves the other company's product, owner, and harvest ids empty | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `ProductPurged` | after product `purge` | `product_id`, `company_id` | `weighing` (unlinks product aliases) |
| `MovementRegistered` | every movement, in the same transaction: `register`, `post_ticket_stock`, `reverse_ticket_stock`, `reverse`, `register_input_purchase_entries`, and `register_purchase_transfer` | `movement_id`, `company_id`, `product_id` (the first line's), `category` (the product's, as stored, e.g., `grain`), `kind`, `transfer_purpose`, `counterparty_id`, `source_ticket_id`, `input_purchase_id`, `purchase_id`, `reverses_id`, `occurred_at`, and `changes`: its lines, with `company_id`, `product_id`, `owner_id`, `harvest_id`, and the signed `delta`. The ids come from `origin`; for a `Reversal`, `reverses_id` is its origin, and `source_ticket_id`, `input_purchase_id`, and `purchase_id` are those of the movement it reverses | `finance` (purchases, sales, and withdrawals) |
| `TicketStockPosted` | a ticket's movement exists (see Tickets) | `ticket_id`, `company_id`, `movement_id` | `weighing` (marks the ticket `Posted`) |
| `TicketStockRejected` | a ticket's movement was refused (see Tickets) | `ticket_id`, `company_id`, `code` | `weighing` (marks the ticket `Rejected`) |
| `TicketStockReversed` | a ticket's movement was reversed (see Tickets) | `ticket_id`, `company_id`, `movement_id` (the reversal) | `weighing` (marks the ticket `Reverted`) |
| `TicketStockReversalRejected` | a ticket's reversal was refused (see Tickets) | `ticket_id`, `company_id`, `code` | `weighing` (puts the ticket back in `Posted`) |
| `PurchaseRejected` | a purchase's transfer was refused (see Purchases) | `purchase_id`, `company_id`, `code` | `finance` (cancels the purchase) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `TicketStockRequested` | `weighing` | records the ticket's entry or exit (see Tickets); payload: `ticket_id`, `company_id`, `kind` (`Entry` or `Exit`), `product_id`, `owner_id`, `counterparty_id`, `harvest_id` (the harvest a user chose for the ticket, if any), `quantity_grams`, `occurred_at` |
| `TicketStockReversalRequested` | `weighing` | reverses the ticket's movement (see Tickets); payload: `ticket_id`, `company_id`, `movement_id` |
| `InputPurchaseRegistered` | `finance` | registers the purchase's entries (see Input purchases); payload: `input_purchase_id`, `company_id`, `occurred_at`, and `items` (`product_id`, `quantity`, `cost`) |
| `PurchaseRegistered` | `finance` | moves the purchased grain (see Purchases); payload: `purchase_id`, `company_id`, `producer_id`, `product_id`, `harvest_id`, `quantity`, `occurred_at` |
| `CompanyPurged` | `party` | purges the company's products, harvests, balances, and movements (already in its data export); a transfer to or from another company stays unchanged while that company exists, and is deleted with all its lines by the purge of the last of its companies (see Transfer between companies) |

`PartnerPurged` is not consumed: movements and balances keep the partner id as history.

## Tables

All tables live in the `inventory` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `inventory.products` | products; unique `(company_id, name)` among those not removed; a `CHECK` constraint allows only valid `(category, subcategory)` pairs: each category accepts only its own sub-items, and `Other` requires `subcategory` to be `NULL` |
| `inventory.harvests` | harvests; unique `(company_id, name)` among those not removed; an exclusion constraint (`btree_gist`) so that harvests of the same crop in a company, not removed, never overlap: `EXCLUDE USING gist (company_id WITH =, crop WITH =, daterange(starts_on, ends_on, '[]') WITH &&) WHERE (deleted_at IS NULL)`, a safety net behind the usecase's `harvest_overlap` check |
| `inventory.movements` | the ledger's headers; rows are only inserted, and deleted only by the company purge; `origin` and `origin_id` (`NULL` only for `manual`), with a `CHECK` tying the origin to the kind; `CHECK` constraints tying `transfer_purpose`, `reason`, `counterparty_id`, and `used_in_harvest_id` to the kind; unique `origin_id` among the `purchase` origins and among the `reversal` origins (partial unique indexes); indexes on `(company_id, occurred_at)`, `(origin, origin_id)`, and `used_in_harvest_id` |
| `inventory.movement_lines` | one row per balance a movement changes; primary key `(movement_id, line)`, where `line` is 1 for the origin and 2 for a transfer's destination; `CHECK (quantity <> 0)`; indexes on `(company_id, product_id)`, `owner_id`, and `harvest_id` |
| `inventory.stock_balances` | current balances; unique `(company_id, product_id, owner_id, harvest_id)` with `NULLS NOT DISTINCT` (PostgreSQL 15+), because `owner_id` is `NULL` for the company's own stock and `harvest_id` for stock without harvest; `CHECK (quantity >= 0)` and `CHECK (value >= 0)` |
| `inventory.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

A `CHECK` constraint passes when its expression evaluates to `NULL`. So, in the `(category, subcategory)` check, the branch of each category with sub-items must test `subcategory IS NOT NULL` explicitly. Without it, a grain product with no sub-item is accepted.

## Pending (do not implement until defined)

1. **Storage fee (taxa de armazenagem), a planned feature:** decided: not charged for now, but it will be, so nothing built now may block it. Implement nothing about it; for now, a producer pays only the drying and cleaning fee when he takes his grain out, in `finance`. Where it will plug in:
   - A fee taken in grain will be a `Transfer` with a purpose of its own (a new `TransferPurpose`, e.g. `StorageFee`: from the producer to the company's own stock, in the same harvest), so `finance` never reads it as a `Purchase`, whose lines look the same. A fee charged in money will be a receivable in `finance`, like the drying and cleaning fee.
   - Its base (how much grain each producer kept, and for how long) comes from the movements' lines and `occurred_at`, which never change.
   - What keeps the way open: movements stay immutable, with their real dates; `TransferPurpose` values are only ever added; and `finance` changes nothing for a transfer purpose it doesn't handle (step 6 of Applying a movement in `crates/finance/docs/stock-and-pricing.md`).
   - In the backlog: `docs/product/backlog.md` (at the repository root).
2. **The other company's ids in movement responses:** `GET /movements` and `GET /movements/{id}` still return the line of a transfer between companies that is in the other company with its `product_id`, `owner_id`, and `harvest_id`, while the data export leaves them out. Whether the API hides them too is a question for the user; until then, the API stays as it is.
