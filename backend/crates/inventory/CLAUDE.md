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
| Transferência entre empresas | a `Transfer` whose destination line is in another company |
| Objetivo da transferência (compra, venda, correção) | `TransferPurpose` |
| Ajuste | `MovementKind::Adjustment` |
| Perda | `MovementKind::Loss` |
| Estorno | `MovementKind::Reversal` |
| Local | the company (`company_id`) |
| Dono | `owner_id` (a `party` partner) |
| Saldo | `StockBalance` |
| Saldo negativo (grão que o dono deve) | a `Grain` `StockBalance` with `quantity` below 0 |
| Comprador (na saída de venda) | `counterparty_id` |

## Quantities

- Every quantity is an integer (`i64`, `BIGINT` in the database) in the smallest unit of the product's `MeasurementUnit`: grams for `Kilogram`, milliliters for `Liter`, units for `Unit`.
- The API receives and returns quantities in that smallest unit. Converting to kg or L for display is the frontend's job.

## Stock and owners

- Stock is kept per company (the location), product, and owner, and grain also per harvest (see Harvests). A movement happens in the active company; only a transfer between companies also reaches another one (see Transfer between companies).
- The owner is a `party` partner (`owner_id`). `None` means the company's own stock.
- `inventory` stores only partner ids and never reads `party`'s tables. A movement checks its owners through the `PartnerDirectory` port (see Ports); the frontend gets partner names from `party`'s API.
- **Negative balances (decided 2026-11-23, #32, `docs/product/features/negative-grain-balance.md` at the repository root):**

| Product | May its balance go negative? | Rule |
|---|---|---|
| category `Grain` (N1) | yes, for any owner, the company's own stock included (N2) | every grain movement may take a balance below 0 (outbound tickets, manual exits, losses, adjustment decreases, transfers of any purpose or between companies, reversals: N3, N6), except a `Purchase` transfer, which still needs the producer's quantity (N5, see Purchases). No limit and no refusal: the warnings are the frontend's (N9) |
| any other category, `Seed` included (N1) | never | a movement that would make a balance negative is `DomainError::Rule` with code `insufficient_stock`, and nothing is written |

- A grain balance below 0 is grain its owner owes (e.g., a producer who withdrew more than he delivered); later entries add to it as to any balance. Netting harvests (a negative harvest against a positive one) is a `Correction` transfer made by a user; nothing does it automatically.

## Entities

### Product

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among products not removed, ignoring case, accents, punctuation, and spaces: compared through `normalized_name` with its spaces dropped (decided 2026-11-22, board question 22), so "Diesel S10", "diesel s10", "Diesel S-10", and "Diesel S 10" can't coexist (`DomainError::Rule` with code `name_in_use`). Only new names are checked: `register`, and `update` when the name changes. Duplicates registered before the rule stay as they are, so no unique index is created; the check runs under an advisory lock keyed by the company and the compared name (`normalized_name` with its spaces dropped), as harvests' |
| normalized_name | `String` | derived from `name`, used only for uniqueness: lowercase, accents removed (Unicode NFD, dropping combining marks), punctuation replaced by a space, spaces trimmed and collapsed, as `party`'s partner `normalized_name`. The stored value keeps its spaces; only the uniqueness comparison drops them, so existing rows are not rewritten |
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

An entry in the stock ledger. Aggregate: a header and its lines, one per balance it changes. Movements are never edited or deleted: a mistake is corrected with a new movement (a `Correction` transfer to the right owner or harvest, an adjustment, or a reversal; see Reversing a movement and Tickets).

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
| quantity | `i64` | greater than or equal to 0 for products outside `Grain`; any sign for `Grain` (see Stock and owners) |
| value | `i64` | only for products outside `Grain`: the stock's value in cents, for the average cost (see Average cost); always 0 for grain; never negative |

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
- **An outbound ticket** comes out of the most recent harvest of the product's crop (latest `starts_on`) that started on or before that date and in which the owner has enough for the whole quantity; failing that, of the owner's balance without harvest. If none has enough, the whole quantity comes out of the most recent harvest of the crop that started on or before that date, or, when there is none, of the balance without harvest, which goes negative: one line, never split across harvests (decided 2026-11-23, #32 N4). A user can choose another harvest for the ticket in `weighing`, and the exit comes out of it even if it goes negative.
- **Other movements of grain** carry the harvest the user chooses, or `None`. The frontend suggests one by the same rules as tickets (for an exit, the most recent harvest), and the user can pick an earlier one. A `Purchase` or `Sale` transfer keeps the harvest on both lines; a `Correction` can change it.
- **Other products** (fuel, fertilizer, seeds, parts...) aren't kept per harvest: their lines and balances have `harvest_id` `None`. An `Exit` or a `Loss` of one can say which harvest the item was used in (`used_in_harvest_id`, optional), so the company knows how much of each item went to each harvest; the same stock can be used in several harvests.
- Changing a harvest's dates doesn't move stock already in it.

## Average cost

Products outside `Grain` (fuel, fertilizer, seeds, parts...) are valued at the weighted average cost (custo médio): each balance keeps its `value` in cents next to its `quantity`, and the average cost is `value / quantity`. Grain isn't valued here: its prices are in `finance`.

- A positive line of an `Entry` adds its `cost` to the value: its item's cost, for an input purchase's entry (see Input purchases); the cost the user types, for a manual one (e.g., the opening stock): required, 0 allowed (decided 2026-11-22, design Q25); a manual `Entry` of a product outside `Grain` without it is `DomainError::Invalid` with field `cost`, "Informe o custo total. Use 0 se não houver." (approved 2026-11-22). An `Adjustment` increase does the same, with the cost the user types, required too, with the same error.
- A negative line (an `Exit`, a `Loss`, an `Adjustment` decrease, a `Transfer`'s origin) takes `round(value × moved quantity / quantity)` out of its balance (half up, computed in `i128`); that is the line's `cost`, and a `Transfer`'s destination line adds the same amount to its balance.
- A `Reversal`'s lines carry the reversed lines' costs with their signs flipped: the reversal of an `Entry` takes the entry's cost out, and that of an `Exit` puts its cost back.
- When a balance's quantity reaches 0, its value becomes 0, so rounding leftovers don't pile up. The value is never negative: a reversal that would take out more than there is leaves it at 0.
- Only grain can go negative (see Stock and owners), and grain has no value here, so a valued balance never has a negative quantity and the average cost is never computed over one.
- The cost of an `Exit` or a `Loss` with a `used_in_harvest_id` is what that harvest spent on the item (see the harvest `costs` usecase).

Example: the company buys 2,000 L of diesel for R$ 12.000,00, then 1,000 L for R$ 6.300,00: 3,000 L worth R$ 18.300,00, an average of R$ 6,10 per liter. An exit of 1,200 L used in Soja 2025/26 costs R$ 7.320,00, which goes to that harvest, and 1,800 L worth R$ 10.980,00 remain.

## Input purchases

`finance` registers purchases of supplies and publishes `InputPurchaseRegistered` (see Events). `RegisterInputPurchaseEntriesUseCase` registers one `Entry` per item, with origin `InputPurchase(input_purchase_id)`, the event's `occurred_at`, and one line in the company's own stock (`owner_id` is `None`) with the item's `quantity` and `cost`, all in one transaction. The purchase already happened, so it registers them even if a product was removed since. If any item can't be registered (its product doesn't exist in the company, `product_not_found`; a quantity or cost the movement refuses, `invalid_quantity` or `invalid_cost`), it registers none and answers `InputPurchaseRejected` (`input_purchase_id`, `company_id`, `code`) with only the inbox entry and the event, as for tickets (decided 2026-11-22, board question 28).

A purchase typed wrong is undone by reversing any of its entries (see Reversing a movement): all of its entries are reversed together, or none if the stock no longer has them all (`insufficient_stock`). `finance` then cancels the purchase.

## Purchases

A grain purchase is registered in `finance`, with its price and payment, which publishes `PurchaseRegistered`. `RegisterPurchaseTransferUseCase` carries it out: a `Transfer` with purpose `Purchase`, origin `Purchase(purchase_id)`, and the event's `occurred_at`, whose lines take the event's `quantity` from `(producer_id, harvest_id)` and add it to the company's own stock in the same harvest.

- It checks, in this order, and at the first failure answers `PurchaseRejected` with the code: the product exists in the company and isn't removed (`product_not_found`); the producer exists in the company (`owner_not_found`, `PartnerDirectory`); the harvest, when set, exists and is of the product's crop (`harvest_not_found`); the producer has the quantity (`insufficient_stock`): a purchase is the one grain movement that never makes a balance negative (decided 2026-11-23, #32 N5). An answer without a movement writes only the inbox entry and the event, with `outbox::enqueue_events`, as for tickets.
- A purchase registered by mistake is undone by reversing its transfer (see Reversing a movement).
- A delivery under a purchase contract a fixar (decided 2026-11-22, #29) is such a purchase, registered without a price: the transfer is the same, and the grain is the company's from then; the producer gets it back only by reversing the transfer. Nothing changes in this module.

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
- It registers a `Reversal` with origin `Reversal(movement_id)`, the reversed movement's lines with their signs flipped, and `occurred_at` = now. For an input purchase's entry, it does so for every entry of that purchase, in one transaction (see Input purchases). Every partner owning a line (`owner_id` set) must still exist in the company, removed (soft-deleted) or not, checked with `PartnerDirectory::exists_including_removed`: only a purged partner is refused, and a removed partner's movements can be reversed (decided 2026-11-22, audit questions from Dev C). A purged partner is `UseCaseError::NotFound("partner")` (404 `not_found`, no text of its own), and nothing is written (decided 2026-11-22, partner purge review and block L: accepting it would give a balance back to a purged partner, which party's purge rule prevents). A grain reversal is written even if a balance goes negative (e.g., the company already sold the grain it bought; decided 2026-11-23, #32 N6). For a product outside `Grain` (an input purchase's entries), if a balance no longer has the quantity, it is `insufficient_stock`, and nothing is written.
- `finance` then cancels the purchase, the sale, or the input purchase and removes its title; if the title already has settlements, it keeps both, marked `Reverted`. To undo a purchase already paid, remove the settlement first (estorno da baixa), then reverse the transfer.

## Transfer between companies

A `Transfer` whose destination line is in another company moves stock from the active company to another company of the same owner.

- Two companies have the same owner when their documents have the same root (the kernel's `Document::root()`): the same CPF, or CNPJs with the same first 8 characters (matriz and filiais). The documents come from the `CompanyDirectory` port. Otherwise, it returns `DomainError::Rule` with code `companies_not_same_owner`: between different owners, grain moves as a sale, with nota fiscal and freight, and those notes aren't defined yet (see Pending in `crates/fiscal/CLAUDE.md`).
- Only a user can do it, with `movement:create` (or as owner) in both companies: in the active one through `actor.require`, and in the destination through the `MembershipDirectory` port. Otherwise, and for integrations and `System`, it returns `UseCaseError::Forbidden`.
- The destination line's product is read from this module's own tables with the destination's `company_id`, after the membership check: a product of the destination company, not removed, with the same category, sub-item, and unit as the origin line's. So is its harvest, for grain: a harvest of the destination company with the same crop, or `None`. Its owner, when set, must exist in the destination company (`PartnerDirectory` with the destination's `company_id`).
- The movement is visible in both companies: movement `get` and `list` return the movements with a line in the active company. These reads, and the checks above, are the only ones in this module outside the active company.
- Its change record is visible in both companies' audits too (decided 2026-11-22, board question 23; see Records of two companies in `crates/audit/CLAUDE.md`).
- When the grain is weighed at both ends, the origin's outbound ticket and the destination's inbound ticket already record the exit and the entry (see Tickets). A transfer between companies is for moves without tickets.

## Tickets

`weighing` asks for the entry or exit of each ticket with `TicketStockRequested`, and for its reversal with `TicketStockReversalRequested` (payloads in Events). The subscribers call these usecases with `Actor::system(event.request_id, company_id)`.

`PostTicketStockUseCase`:
1. It checks, in this order, and at the first failure answers `TicketStockRejected` with the code: the product exists in the company and isn't removed (`product_not_found`); it is measured in kilograms (`product_unit_not_kilogram`); the owner exists in the company, checked with `PartnerDirectory` (`owner_not_found`); for a `Grain` product, the event's `harvest_id`, when set, is a harvest of the company of the product's crop, not removed (`harvest_not_found`).
2. Otherwise, it registers the `Entry` or `Exit` (origin `Ticket(ticket_id)`; `occurred_at` = the event's, or now if that is in the future; for an `Exit`, `counterparty_id` = the event's; one line with the product, the owner, `quantity_grams` with the kind's sign, and, for a `Grain` product, the event's `harvest_id` or else the one Harvests gives) and answers `TicketStockPosted` with the movement's id, in the same transaction. An `Exit` of a `Grain` product is always written, even if the balance goes negative (see Stock and owners and Harvests). If an `Exit` of a product outside `Grain` hits `insufficient_stock` (see Concurrency), the movement is not written, and it answers `TicketStockRejected` with that code.

`ReverseTicketStockUseCase`:
1. If the movement in `movement_id` was already reversed, it answers `TicketStockReversed` with that reversal's id and does nothing else.
2. It checks that the movement is an `Entry` or `Exit` with origin `Ticket` of that ticket in the company (`movement_not_found`), that its product isn't removed (`product_not_found`), and that its line's owner, when set, still exists in the company, removed or not, checked with `PartnerDirectory::exists_including_removed` (`owner_not_found` only for a purged partner, decided 2026-11-22, block L and audit questions from Dev C: a purged partner's balance never comes back), and answers `TicketStockReversalRejected` with the code at the first failure.
3. Otherwise, it registers the `Reversal` (origin `Reversal(movement_id)`; `occurred_at` = now) and answers `TicketStockReversed` with the reversal's id, in the same transaction. Reversing an `Entry` takes the quantity back out of the owner's balance: for a `Grain` product it is written even if the balance goes negative (#32 N6); for a product outside `Grain`, if it hits `insufficient_stock`, nothing is written, and it answers `TicketStockReversalRejected` with that code.

An answer without a movement changes no data: it writes only the inbox entry and the event, with `outbox::enqueue_events` and no `ActionPerformed`. `weighing` records the result on the ticket.

## Rule error texts

Approved by the user (2026-11-22, board question 11):

| Code | Text |
|---|---|
| `insufficient_stock` | Saldo insuficiente. (products outside `Grain`, and a grain purchase; see Stock and owners) |
| `harvest_overlap` | Já existe uma safra desta cultura neste período. |
| `harvest_has_stock` | A safra ainda tem saldo em estoque. |
| `harvest_in_use` | A safra já foi usada em movimentos e não pode ser apagada. |
| `product_has_stock` | O produto ainda tem saldo em estoque. |
| `product_in_use` | O produto já foi usado em movimentos e não pode ser apagado. |
| `movement_not_reversible` | Este movimento não pode ser estornado. |
| `companies_not_same_owner` | Só é possível transferir entre empresas do mesmo dono (mesmo CPF ou raiz de CNPJ). |
| `name_in_use` | Já existe um produto com este nome. (product) / Já existe uma safra com este nome. (harvest) |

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
| get / list | owner or `product:read` | `list` filters: `category`, `subcategory`, `search` (by name), and `ids` (see The `ids` filter) |
| update | owner or `product:update` | only the name can change; `category` (with its sub-item) and `unit` cannot |
| remove | owner or `product:delete` | blocked while any of its balances is not zero |
| purge | owner only | only for products that are in no movement line; publishes `ProductPurged` |

### Harvest

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `harvest:create` | name unique within the company; see the invariant in Harvest |
| get / list | owner or `harvest:read` | `list` is ordered by `starts_on DESC, id DESC`; filters: `crop`, a date (the harvests that contain it), and `ids` (see The `ids` filter) |
| update | owner or `harvest:update` | the name and the dates, with the same rules; `crop` cannot change |
| remove | owner or `harvest:delete` | blocked while any of its balances is not zero (`harvest_has_stock`) |
| purge | owner only | only for a harvest no movement ever used, in a line or as `used_in_harvest_id` (`harvest_in_use`) |
| costs | owner or `harvest:read` | `HarvestCostsUseCase`, `GET /harvests/{id}/costs`: for each product outside `Grain`, the quantity and the cost used in the harvest (the `Exit`s and `Loss`es with that `used_in_harvest_id`, minus their reversals), and their total |

### Movement

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `movement:create` | origin `Manual`; see Movement, Stock and owners, and Transfer between companies; a `Reversal` never comes in its request (see Tickets and Reversing a movement), nor a `Purchase` transfer, which comes only from `finance` (see Purchases); for a product outside `Grain`, a manual `Entry` and an `Adjustment` increase carry the `cost` the user types (see Average cost); updates the balances in the same transaction (see Concurrency) |
| get / list | owner or `movement:read` | with its lines and `reversed_by`: the id of the `Reversal` whose origin is the movement, or `None` when it wasn't reversed; see Transfer between companies for what each company sees; `list` filters: `product_id`, `owner_id`, and `harvest_id` (in any line of the active company), `own_stock` (a line of the active company in the company's own stock; together with `owner_id` it is `DomainError::Invalid` with field `own_stock`), `kind`, `used_in_harvest_id`, `origin` with `origin_id` (e.g., the movements of a ticket or of an input purchase), and a period by `occurred_at` |
| post_ticket_stock | `System` only | `PostTicketStockUseCase`; see Tickets |
| reverse_ticket_stock | `System` only | `ReverseTicketStockUseCase`; see Tickets |
| reverse | owner or `movement:create` | `ReverseMovementUseCase`; see Reversing a movement |
| register_input_purchase_entries | `System` only | `RegisterInputPurchaseEntriesUseCase`, called by the `InputPurchaseRegistered` subscriber; see Input purchases |
| register_purchase_transfer | `System` only | `RegisterPurchaseTransferUseCase`, called by the `PurchaseRegistered` subscriber; see Purchases |
| update / remove / purge | — | not exposed: the ledger is never changed (see Movement) |

### The `ids` filter

Decided (2026-11-22, U1): product and harvest `list` take `ids`, a comma-separated list of at most 100 UUIDs (more, or a value that isn't a UUID, is `DomainError::Invalid` with field `ids` and the text "Requisição inválida."), and return only those records of the active company, combined with the other filters. With `ids`, removed products and harvests are returned too, with `deleted_at` set, so history screens show their name with "(excluído)"; without `ids`, `list` keeps ignoring removed records. A purged record is gone and is simply absent. The parsing is the kernel's shared helper (`docs/architecture/frontend-api-gaps.md`, section 2.1, at the repository root).

### StockBalance

| Usecase | Who can | Rules |
|---|---|---|
| list | owner or `stock_balance:read` | each balance with its `value` and `average_cost`: cents per kg, L, or unit (the product's `MeasurementUnit`), `value × 1000 / quantity` for kg and L and `value / quantity` for units, rounded half up, for display only; the stock keeps using `value` and `quantity` (decided 2026-11-22, board question 12). By default it hides balances with quantity 0 and balances of removed products or harvests; `include_hidden=true` shows them too (decided 2026-11-22, board question 21). Negative grain balances are never hidden by default: only quantity 0 is (decided 2026-11-23, #32 N9). Filters: `product_id`, `owner_id`, `own_stock` (only the company's own stock; together with `owner_id` it is `DomainError::Invalid` with field `own_stock`), `harvest_id`, the product's `category` and `subcategory`, and `negative` (`true`: only balances with quantity below 0; the "Saldos negativos" filter, #32 N9) |
| summary | owner or `stock_balance:read` | `SummarizeStockUseCase`, `GET /stock-balances/summary`, for the home dashboard (`docs/product/features/home-dashboard.md`, at the repository root; contract in `docs/architecture/dashboard-contract.md` section 4.1); changes nothing and takes no parameters. For each `Grain` product not removed, ordered by name and then id, all harvests and sem safra together: the total quantity, the company's own (`owner_id` `None`), and the partners' (every other owner), in grams, each a net sum of the balances, so a negative balance lowers it; and `partners_owing`: the sum of the partners' balances below 0, as a quantity of 0 or less ("Produtores devendo", decided 2026-11-23, #32 N10). Totals only: no owner. A grain product with no balance, or with all balances zero, is returned with zeros, and the screen hides it (board question 21, AC-20; the visible behavior is unchanged, only where the zero rows are filtered: decided 2026-11-23 for #27); removed products don't appear, so a card over a product absent from the response shows "Este dado não existe mais." (Q17); balances of removed harvests can't exist (`harvest_has_stock`). The response also carries `date` (today in Brasília) and `as_of` (the time of the read, with the Brasília offset), and `Cache-Control: no-store`. Not paginated: one row per grain product of the company, the one exception to `list`'s pagination in this module. Integration keys holding `stock_balance:read` may call it |
| totals | owner or `stock_balance:read` | `TotalStockBalancesUseCase`, `GET /stock-balances/totals`, the balances screen's "Total do filtro" (design gap Q26, `docs/architecture/design-api-gaps.md` section 2.1); changes nothing. `product_id` is required (absent: `DomainError::Invalid` with field `product_id`); the other filters are exactly `list`'s, with the same meanings, defaults, and errors: `owner_id`, `own_stock` (with `owner_id`: invalid `own_stock`), `harvest_id`, `include_hidden`, and `negative`; `category` and `subcategory` are not taken (the product fixes them). Returns `product_id`, `quantity` and `value`: the sums over the balances `list` would return (in the product's smallest unit and in cents; a negative grain balance lowers `quantity`), and `count`: `list`'s `meta.total` |
| get / register / update / remove / purge | — | not exposed |

## Concurrency

Each line updates its balance with a single guarded SQL statement. The one exception to "never read and then written" is the average cost: before its lines, a movement locks the existing balances it touches with `SELECT ... FOR UPDATE`, in the canonical order below, and computes each decrease's cost from the locked row.

- First, the movement takes `SELECT ... FOR SHARE` on the products and the harvests it uses, ordered by id. Product and harvest `remove` and `purge` take `FOR UPDATE` on their row, so their "no stock" or "never used" check can't pass while a movement is being written.

- Increase: `INSERT ... ON CONFLICT (company_id, product_id, owner_id, harvest_id) DO UPDATE SET quantity = stock_balances.quantity + EXCLUDED.quantity`.
- Decrease of a product outside `Grain`, and of a `Purchase` transfer's origin: `UPDATE ... SET quantity = quantity - $q WHERE ... AND quantity >= $q`. If no row is affected, the stock is insufficient: return `DomainError::Rule` with code `insufficient_stock` and roll back the whole movement.
- Decrease of any other grain line (see Stock and owners): `INSERT ... ON CONFLICT (company_id, product_id, owner_id, harvest_id) DO UPDATE SET quantity = stock_balances.quantity + EXCLUDED.quantity`, with the negative quantity, so a missing or short balance becomes negative; no guard.
- To match the company's own stock (`owner_id` is `NULL`), compare with `owner_id IS NOT DISTINCT FROM $n`, never with `=`, which is never true for `NULL`. The same goes for `harvest_id`, which is `NULL` for grain without harvest and for every other product.
- A movement with two lines touches two balances. Lock and update them in the canonical order `(company_id, product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST)`, so that two opposite transfers can't deadlock.
- For a product outside `Grain`, the same statements update `value`: an increase adds the cost; a decrease's cost is `round(value::numeric * $q / quantity)` (half up, in `numeric`) from the locked row, and the `UPDATE ... WHERE quantity >= $q` sets `value` to `GREATEST(value - cost, 0)`, or 0 when the quantity reaches 0.
- Harvest overlap is checked without a database extension: harvest `register` and `update` take `pg_advisory_xact_lock(hashtextextended('inventory.harvest:' || company_id || ':' || crop, 0))`, then look for an overlapping harvest of the same crop not removed (`harvest_overlap`), then write, in one transaction.
- `stock_balances` also has the trigger `stock_balances_quantity_guard`, which refuses a quantity below 0 for products outside `Grain` (SQLSTATE `23514`, constraint name `stock_balances_quantity_check`), and `CHECK (value >= 0)`, as a safety net (see Tables).
- An outbound ticket's harvest choice (see Harvests) first takes `FOR SHARE` on every candidate harvest, by id, then `FOR UPDATE` on all the producer's candidate balances (those harvests and sem safra) in the canonical order, and only then picks one (a harvest with enough, else the fallback of Harvests); for a grain product its decrease has no guard, for any other it is guarded by `quantity >= $q`.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `exists(company_id, partner_id)`, `names(company_id, ids)`; `exists_including_removed(company_id, partner_id)`, only for reversals (see Reversing a movement and Tickets) | `party::find_partners`; `party::find_partner_ids_including_removed` for `exists_including_removed` |
| `MembershipDirectory` | `allows(company_id, user_id, permission)`: whether the user is the owner of that company, or a member with that permission | `party::find_membership` |
| `CompanyDirectory` | `documents(ids)`: the document of each company that exists and isn't removed | `party::find_companies` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_products(company_id, ids)` | `Vec<ProductSummary>` (`id`, `name`, and `category`, `subcategory`, and `unit` as stored, e.g., `grain`, `corn`, `kilogram`) of the products that exist and are not removed | `weighing`, `finance`, and `fiscal`, through their `ProductCatalog` ports |
| `find_products_including_removed(company_id, ids)` | `Vec<(ProductSummary, bool)>`: the same summaries for the products that exist, removed or not, with `true` when removed | `finance`, through its `ProductCatalog` port (names for titles of movements whose product was removed since) |
| `find_harvests(company_id, ids)` | `Vec<HarvestSummary>` (`id`, `name`, `crop` as stored, `starts_on`, `ends_on`) of the harvests that exist and are not removed | `weighing` and `finance`, through their `HarvestCatalog` ports |
| `find_balances(company_id, keys)` | the `quantity` of each balance asked for, by `(product_id, owner_id, harvest_id)`; 0 when there is none | `finance`, through its `StockDirectory` port |
| `owner_has_stock(company_id, owner_id)` | `bool`: whether the partner owns a balance with quantity other than 0 in the company (any product or harvest, removed or not), negative grain balances included (#32 N12) | `party`, through its `StockDirectory` port, before purging a partner (board question 25) |
| `export_company(company_id)` | the company's files for its data export, in `estoque/`: `produtos.csv`, `safras.csv`, `movimentos.csv`, `linhas_dos_movimentos.csv` (with each line's cost), and `saldos.csv` (on the day of the export, with the value and the average cost), in the format of `crates/data_export/CLAUDE.md`; it reads a removed company | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `ProductPurged` | after product `purge` | `product_id`, `company_id` | `weighing` (unlinks product aliases) |
| `MovementRegistered` | every movement, in the same transaction: `register`, `post_ticket_stock`, `reverse_ticket_stock`, `reverse`, `register_input_purchase_entries`, and `register_purchase_transfer` | `movement_id`, `company_id`, `product_id` (the first line's), `category` (the product's, as stored, e.g., `grain`), `kind`, `transfer_purpose`, `counterparty_id`, `source_ticket_id`, `input_purchase_id`, `purchase_id`, `reverses_id`, `reversed_kind`, `reversed_transfer_purpose`, `occurred_at`, and `changes`: its lines, with `company_id`, `product_id`, `owner_id`, `harvest_id`, and the signed `delta`. The ids come from `origin`; for a `Reversal`, `reverses_id` is its origin, and `source_ticket_id`, `input_purchase_id`, and `purchase_id` are those of the movement it reverses, and `reversed_kind` and `reversed_transfer_purpose` are its `kind` and `transfer_purpose` (both `None` on any other kind) | `finance` (purchases, sales, and withdrawals) |
| `TicketStockPosted` | a ticket's movement exists (see Tickets) | `ticket_id`, `company_id`, `movement_id` | `weighing` (marks the ticket `Posted`) |
| `TicketStockRejected` | a ticket's movement was refused (see Tickets) | `ticket_id`, `company_id`, `code` | `weighing` (marks the ticket `Rejected`) |
| `TicketStockReversed` | a ticket's movement was reversed (see Tickets) | `ticket_id`, `company_id`, `movement_id` (the reversal) | `weighing` (marks the ticket `Reverted`) |
| `TicketStockReversalRejected` | a ticket's reversal was refused (see Tickets) | `ticket_id`, `company_id`, `code` | `weighing` (puts the ticket back in `Posted`) |
| `PurchaseRejected` | a purchase's transfer was refused (see Purchases) | `purchase_id`, `company_id`, `code` | `finance` (cancels the purchase) |
| `InputPurchaseRejected` | an input purchase's entries were refused (see Input purchases) | `input_purchase_id`, `company_id`, `code` | `finance` (cancels the input purchase) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `TicketStockRequested` | `weighing` | records the ticket's entry or exit (see Tickets); payload: `ticket_id`, `company_id`, `kind` (`Entry` or `Exit`), `product_id`, `owner_id`, `counterparty_id`, `harvest_id` (the harvest a user chose for the ticket, if any), `quantity_grams`, `occurred_at` |
| `TicketStockReversalRequested` | `weighing` | reverses the ticket's movement (see Tickets); payload: `ticket_id`, `company_id`, `movement_id` |
| `InputPurchaseRegistered` | `finance` | registers the purchase's entries (see Input purchases); payload: `input_purchase_id`, `company_id`, `occurred_at`, and `items` (`product_id`, `quantity`, `cost`) |
| `PurchaseRegistered` | `finance` | moves the purchased grain (see Purchases); payload: `purchase_id`, `company_id`, `producer_id`, `product_id`, `harvest_id`, `quantity`, `occurred_at` |
| `CompanyPurged` | `party` | purges the company's products, harvests, balances, and movements (already in its data export), except transfers to or from another company, which stay as that company's history |

`PartnerPurged` is not consumed: movements and balances keep the partner id as history.

**Technical notes on the consumed events**

- Audit actions of the movements they write: `inventory.movement.post_ticket_stock`, `inventory.movement.reverse_ticket_stock`, `inventory.movement.register_purchase_transfer`, and `inventory.movement.register_input_purchase_entries` (one per entry). An answer without a movement writes no `ActionPerformed`.
- A ticket's or a purchase's quantity not above 0, or above the maximum, is a rejection with code `invalid_quantity` (`TicketStockRejected`, `PurchaseRejected`), never an error.
- An outbound ticket's `counterparty_id`, when set, is checked with `PartnerDirectory` right after the owner: a partner missing in the company is a rejection with code `counterparty_not_found`.
- An input purchase has no rejection event: a bad quantity or cost, or a product that doesn't exist in the company (a removed one still exists), returns an error, so the event is retried and ends failed for the operator (an open question to the user in `docs/architecture/wave-2-contract.md`).
- An `occurred_at` in the future becomes now for tickets, purchases, and input purchases. A ticket's `harvest_id` is ignored for a product outside `Grain`.

## Tables

All tables live in the `inventory` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `inventory.products` | products; unique `(company_id, name)` among those not removed; a `CHECK` constraint allows only valid `(category, subcategory)` pairs: each category accepts only its own sub-items, and `Other` requires `subcategory` to be `NULL` |
| `inventory.harvests` | harvests; unique `(company_id, name)` among those not removed; `CHECK (ends_on >= starts_on)`; overlaps are prevented by the usecase under an advisory lock (see Concurrency), not by an exclusion constraint, so the module needs no extension |
| `inventory.movements` | the ledger's headers; rows are only inserted; `origin` and `origin_id` (`NULL` only for `manual`), with a `CHECK` tying the origin to the kind; `CHECK` constraints tying `transfer_purpose`, `reason`, `counterparty_id`, and `used_in_harvest_id` to the kind; unique `origin_id` among the `purchase` origins and among the `reversal` origins (partial unique indexes); indexes on `(company_id, occurred_at)`, `(origin, origin_id)`, and `used_in_harvest_id`; foreign key `used_in_harvest_id` → `harvests` |
| `inventory.movement_lines` | one row per balance a movement changes; primary key `(movement_id, line)`, where `line` is 1 for the origin and 2 for a transfer's destination; copies the movement's `occurred_at` and `created_at`; foreign keys to `products` and `harvests`; `CHECK (quantity <> 0)`; indexes on `(company_id, created_at DESC, movement_id DESC)`, `(company_id, product_id)`, `owner_id`, and `harvest_id` |
| `inventory.stock_balances` | current balances; unique `(company_id, product_id, owner_id, harvest_id)` with `NULLS NOT DISTINCT` (PostgreSQL 15+), because `owner_id` is `NULL` for the company's own stock and `harvest_id` for stock without harvest; foreign keys to `products` and `harvests`; `CHECK (value >= 0)`; the quantity may be negative only for `Grain` products (decided 2026-11-23, #32): the old `CHECK (quantity >= 0)` is widened, never narrowed, and no existing row is changed or deleted to do it (N13). A `BEFORE INSERT OR UPDATE` trigger (`stock_balances_quantity_guard`) refuses a quantity below 0 unless the product is `Grain`, raising `23514` with constraint name `stock_balances_quantity_check`; see `docs/architecture/negative-grain-balance-db.md` (at the repository root). Partial index `stock_balances_negative_idx (company_id, product_id) WHERE quantity < 0` for the `negative` filter |
| `inventory.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

A `CHECK` constraint passes when its expression evaluates to `NULL`. So, in the `(category, subcategory)` check, the branch of each category with sub-items must test `subcategory IS NOT NULL` explicitly. Without it, a grain product with no sub-item is accepted.

## Pending (do not implement until defined)

1. **Storage fee (taxa de armazenagem), a planned feature:** decided: not charged for now, but it will be, so nothing built now may block it. Implement nothing about it; for now, a producer pays only the drying and cleaning fee when he takes his grain out, in `finance`. Where it will plug in:
   - A fee taken in grain will be a `Transfer` with a purpose of its own (a new `TransferPurpose`, e.g. `StorageFee`: from the producer to the company's own stock, in the same harvest), so `finance` never reads it as a `Purchase`, whose lines look the same. A fee charged in money will be a receivable in `finance`, like the drying and cleaning fee.
   - Its base (how much grain each producer kept, and for how long) comes from the movements' lines and `occurred_at`, which never change.
   - What keeps the way open: movements stay immutable, with their real dates; `TransferPurpose` values are only ever added; and `finance` changes nothing for a transfer purpose it doesn't handle (step 6 of Applying a movement in `crates/finance/docs/stock-and-pricing.md`).
   - In the backlog: `docs/product/backlog.md` (at the repository root).

Items 2 to 5 come from the rules review of 2026-11-23. Options, recommendation, and impact for each are in `docs/product/decisoes-para-o-luan.md` (at the repository root), under the item's code. Until each one is decided, the rules above stand.

2. **Quebra técnica on third-party grain (PENDENTE — decisão do Luan; B1.3, backlog #35):** not modeled; a depositor's balance never shrinks with time. Open: a monthly rate per product, deducted from each depositor's balance (as a `Loss` on his balance, or a transfer to the company's own stock), or not now, specified with the storage fee (item 1), which uses the same base (each depositor's quantity over time, from the movement lines' `occurred_at`). Also open: average or month-end balance, and what happens to negative grain balances (#32). Recommended: not now, with item 1.
3. **Order of harvests for an outbound ticket, reopening proposal (PENDENTE — decisão do Luan; B3.9, backlog #41):** the rule in Harvests (the most recent harvest with enough, else the most recent started by the date) was decided 2026-11-23 (#32 N4: "an outbound ticket no harvest covers takes the whole quantity from the most recent harvest started on or before its date"; Q-N2: "the suggested harvest for a grain exit stays the most recent started by the date", rejected: "prefer a harvest that covers the quantity"). The review proposes the oldest harvest with enough first, as the market does. The decided rule is built (`pick_outbound_harvest`, `choose_harvest`) and stays until the user reopens it.
4. **Warning for grain sem safra (PENDENTE — decisão do Luan; B3.12, backlog #44):** an inbound ticket whose date no harvest contains goes in with no harvest, with no warning (see Harvests). Proposed: a "Lançado sem safra" mark on the ticket and a "Grão sem safra" figure (quantity per product) in `summary` for the home dashboard (#27). Today `TicketStockPosted` doesn't tell `weighing` which harvest the movement took.
5. **Pointers to items of other modules that would change this one:**
   - B1.1 (backlog #33, `crates/weighing/CLAUDE.md` Pending 1): the discounts would reduce the quantity of an inbound ticket's `Entry` (or a second movement would take them out).
   - B1.2 (backlog #34, `crates/finance/CLAUDE.md` Pending 2): a drying fee charged in grain on receipt would be a `Transfer` with a purpose of its own (only added, as for item 1).
   - B2.8 (backlog #40, `crates/finance/CLAUDE.md` Pending 7): the average cost of the company's own grain. Recommended as a derived figure in `finance`; this module would not change (a grain balance's `value` stays 0).
