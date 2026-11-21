# Wave 2 contract: weighing (#6) and finance (#9)

What `weighing`, `finance`, the additions to `inventory` and `notification`, and `app` promise each other, so they can be built in parallel on top of wave 1 (integrated at `72b46697`). The rules stay in the module docs: [weighing](../../backend/crates/weighing/CLAUDE.md), [finance](../../backend/crates/finance/CLAUDE.md) and its [stock and pricing](../../backend/crates/finance/docs/stock-and-pricing.md), [inventory](../../backend/crates/inventory/CLAUDE.md), [notification](../../backend/crates/notification/CLAUDE.md), [backend](../../backend/CLAUDE.md), [app](../../backend/app/CLAUDE.md). Every convention of [slice-0-contract.md](slice-0-contract.md) and [wave-1-contract.md](wave-1-contract.md) holds: SQL from constants (`concat!`), runtime `FromRow` queries with `#[sqlx::test]` tests, `persistent(false)` on list queries, composite FKs with `company_id` inside a module, outcome enums from repositories that check rules under a lock, locks in a canonical order, `from`/`to` period filters, `deleted_at` in DTOs, schema names unique across the workspace.

## 1. Scope and what is excluded

| Module | In wave 2 | Out (with the feature that brings it) |
|---|---|---|
| `weighing` | scales; ticket `register` (import, resend, aliases), `get`, `list`, `repost`, `revert`, `remove`, `purge`; participant, product, and discount aliases (`get`, `list`, `update`); Stock (`request_stock` job, `apply_stock_result`); Alerts (`alert_awaiting` job); subscribers `PartnerPurged`, `ProductPurged`, and the four `TicketStock*` answers; `find_tickets` | ticket `update` and the `TicketCorrection` behavior (#7); `third_party` behavior (#8, see question 1); the `CompanyPurged` subscriber and `export_company` (#14) |
| `finance` | accounts (with `transfer`), transactions, titles, settlements, categories and the category report, settings, the lousa (`BoardPrice`), purchases (spot price or unpriced), sales, withdrawals (`ApplyMovementUseCase`), input purchases, freight; subscribers `MovementRegistered`, `PurchaseRejected` | contracts, fixations, contract links, and everything priced by them (#10); `find_sales`, `find_operation_ids` (#11 fiscal); the `CompanyPurged` subscriber and `export_company` (#14) |
| `inventory` (additions) | `post_ticket_stock`, `reverse_ticket_stock` (#6); `register_input_purchase_entries`, `register_purchase_transfer`, `PurchaseRejected` (#9); `reverse` now also meets `Purchase` transfers and `InputPurchase` entries | — |
| `notification` (addition) | `send_alert` (`TicketsAwaitingStockDetected`, template `TicketsAwaitingStock`) | the rest of section 1 of wave 1 |

- **Pending items:** `weighing` and `finance` have none. Still excluded from wave 1: SMS (`notification`), records without a company (`audit`), the storage fee (`inventory`).
- **#10 seams built now, cheap and forward-compatible:** `finance.purchases.contract_id`, `finance.sales.contract_id`, and `finance.sale_items.fixation_id` exist as nullable columns, always `NULL` in wave 2; the `CHECK` on `titles.origin` already accepts `fixation`. The API takes no contract field and `PERMISSIONS` has no `contract:*`, `fixation:*`, or `contract_link:*` until #10.
- **#7 and #8 seams:** the `weighing` tables of #7 (`ticket_corrections`) and the `third_party` column exist from the first migration, and `sent_fingerprint` already covers `third_party` (section 5), so #7 and #8 add no migration and change no stored fingerprint.

## 2. Owners of the shared files and the slice plan

One writer per crate and per shared file. Owners: Backend Dev A (kernel and `inventory`), Backend Dev B (`notification`), two new developers for `weighing` and `finance`, and the `app` developer.

| File | Owner | Notes |
|---|---|---|
| `backend/Cargo.toml`, `backend/Cargo.lock`, `backend/deny.toml` | **W2-K** | adds `weighing` and `finance` to `members`, `rust_decimal` (with `serde-str`) and the `sqlx` feature `rust_decimal`; later needs go back to W2-K's owner; the Maestro regenerates `Cargo.lock` on merge conflicts |
| `crates/shared_kernel/**` and its `CLAUDE.md` catalog | **W2-K** | section 3 |
| Skeletons of `crates/weighing` and `crates/finance` (`Cargo.toml` with every dependency they need, `sqlx.toml`, folders, `lib.rs` with sections 4 and 6's signatures and `todo!()` bodies) | **W2-K** | so W2-W compiles at once |
| the rest of `crates/weighing` | W2-G | |
| the rest of `crates/finance` | W2-F | |
| `crates/inventory/**` | W2-I (Backend Dev A) | section 7 |
| `crates/notification/**` | W2-N (Backend Dev B) | section 7 |
| `backend/app/**`, `backend/openapi.json`, `.env.example` | **W2-W** | section 8 |

**Slices**

| Slice | Owner (proposed) | Depends on | Content |
|---|---|---|---|
| W2-K | Backend Dev A | — | kernel events and value object (section 3), the two skeletons, Cargo and `deny` |
| W2-G | Backend Dev C | W2-K | `weighing` (sections 4 and 5) |
| W2-F | Backend Dev D | W2-K | `finance` (section 6) |
| W2-I | Backend Dev A | W2-K | `inventory` additions (section 7) |
| W2-N | Backend Dev B | W2-K | `notification` addition (section 7) |
| W2-W | the `app` developer (S3) | W2-K to start; all others merged to finish | section 8 |

W2-K goes first and is small. Then W2-G, W2-F, W2-I, W2-N, and W2-W run in parallel; every cross-module call goes through a port with a fake, so no slice waits for another to test. The flows that cross modules (a ticket reaching the stock and becoming a sale or a withdrawal; a purchase moving grain) are checked once all are merged, by `backend-qa` on the integration branch. Each slice goes through `backend-qa`; `security-qa` reviews the wave as a whole (the integration key surface of section 5 in particular).

## 3. shared_kernel additions

All from the kernel's catalog, unchanged. None is sensitive; none has `expires_at`. Ids `Uuid`, times `DateTime<Utc>`, quantities `i64` in grams (or the product's smallest unit for input purchases), money `i64` cents.

```rust
// value_objects
pub enum TicketStockKind { Entry, Exit }   // entry / exit; text_enum, serde snake_case, ToSchema with http

// events/weighing.rs
pub struct TicketStockRequested { pub ticket_id: Uuid, pub company_id: Uuid, pub kind: TicketStockKind, pub product_id: Uuid,
    pub owner_id: Option<Uuid>, pub counterparty_id: Option<Uuid>, pub harvest_id: Option<Uuid>, pub quantity_grams: i64, pub occurred_at: DateTime<Utc> }
pub struct TicketStockReversalRequested { pub ticket_id: Uuid, pub company_id: Uuid, pub movement_id: Uuid }
pub struct TicketsAwaitingStockDetected { pub company_id: Uuid, pub scale_id: Uuid, pub scale_name: String, pub responsible_user_id: Uuid, pub ticket_count: i64 }

// events/inventory.rs (added to the file of wave 1)
pub struct TicketStockPosted { pub ticket_id: Uuid, pub company_id: Uuid, pub movement_id: Uuid }
pub struct TicketStockRejected { pub ticket_id: Uuid, pub company_id: Uuid, pub code: String }
pub struct TicketStockReversed { pub ticket_id: Uuid, pub company_id: Uuid, pub movement_id: Uuid }        // the reversal's id
pub struct TicketStockReversalRejected { pub ticket_id: Uuid, pub company_id: Uuid, pub code: String }
pub struct PurchaseRejected { pub purchase_id: Uuid, pub company_id: Uuid, pub code: String }

// events/finance.rs
pub struct PurchaseRegistered { pub purchase_id: Uuid, pub company_id: Uuid, pub producer_id: Uuid, pub product_id: Uuid,
    pub harvest_id: Option<Uuid>, pub quantity: i64, pub occurred_at: DateTime<Utc> }
pub struct InputPurchaseRegistered { pub input_purchase_id: Uuid, pub company_id: Uuid, pub occurred_at: DateTime<Utc>, pub items: Vec<InputPurchaseItem> }
pub struct InputPurchaseItem { pub product_id: Uuid, pub quantity: i64, pub cost: i64 }
```

- `TYPE` is the struct's name. Each event gets the round-trip and exact-JSON tests of wave 1: payloads are frozen once published.
- `code` in the rejections is the `inventory` rule code as text (`insufficient_stock`, `product_not_found`, ...), so a new code needs no kernel change.
- `occurred_at` of the two `finance` events is the start of `purchased_on` in Brasília time, converted to UTC.
- **`MovementRegistered` grows** (decision e of section 6): `#[serde(default)] pub reversed_kind: Option<MovementKind>` and `#[serde(default)] pub reversed_transfer_purpose: Option<TransferPurpose>`, set by `inventory` only on a `Reversal` (the reversed movement's kind and purpose). Owner: Backend Dev A, as kernel owner; the exact-JSON test gains a reversal case and a case without the fields.

## 4. weighing

```rust
pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()>;
pub const PERMISSIONS: &[&str];   // scale:*, ticket:*, participant_alias:read/update, product_alias:read/update, discount_alias:read
pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];
pub use infra::http::ApiDoc;
pub fn router(pool: PgPool, partners: Arc<dyn PartnerDirectory>, products: Arc<dyn ProductCatalog>,
              memberships: Arc<dyn MembershipDirectory>, harvests: Arc<dyn HarvestCatalog>) -> Router;
pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>>;
    // weighing.PartnerPurged, weighing.ProductPurged, weighing.TicketStockPosted, weighing.TicketStockRejected,
    // weighing.TicketStockReversed, weighing.TicketStockReversalRejected
pub fn request_ticket_stock_usecase(pool: PgPool) -> RequestTicketStockUseCase;   // handle(&Caller, RequestTicketStockRequest) -> { requested: u64 }
pub fn alert_awaiting_tickets_usecase(pool: PgPool) -> AlertAwaitingTicketsUseCase; // handle(&Caller, AlertAwaitingTicketsRequest) -> { scales: u64, tickets: u64 }

// ports
#[async_trait] pub trait PartnerDirectory: Send + Sync {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError>;
    async fn names(&self, company_id: Uuid, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
pub struct CatalogProduct { pub id: Uuid, pub name: String, pub measured_in_kilograms: bool }
#[async_trait] pub trait ProductCatalog: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<CatalogProduct>, UseCaseError>;
}
#[async_trait] pub trait MembershipDirectory: Send + Sync {
    async fn allows(&self, company_id: Uuid, user_id: Uuid, permission: &str) -> Result<bool, UseCaseError>;
}
#[async_trait] pub trait HarvestCatalog: Send + Sync {
    async fn exists(&self, company_id: Uuid, harvest_id: Uuid) -> Result<bool, UseCaseError>;
}

// public query
pub struct TicketSummary { pub id: Uuid, pub direction: String, pub net_weight_kg: i32, pub carrier_id: Option<Uuid>,
    pub tractor_plate: Option<String>, pub trailer_plates: Vec<String>, pub second_weighing_at: DateTime<Utc> }
pub async fn find_tickets(pool: &PgPool, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketSummary>, RepositoryError>;
```

**Routes** (standard routes; weights in whole kg)

| Resource | Routes | Filters |
|---|---|---|
| scales | `POST/GET /scales`, `GET/PATCH/DELETE /scales/{id}`, `POST /scales/{id}/purge` | — (`name, id` order) |
| tickets | `POST/GET /tickets`, `GET/DELETE /tickets/{id}`, `POST /tickets/{id}/purge`, `POST /tickets/{id}/repost` (body `{ "harvest_id": uuid \| null }`), `POST /tickets/{id}/revert` | `scale_id`, `from`/`to` (on `second_weighing_at`), `scale_code`, `direction`, `stock_status`, `product_alias_id`, `participant_alias_id`, `product_id`, `partner_id` with optional `partner_type` |
| participant aliases | `GET /participant-aliases`, `GET/PATCH /participant-aliases/{id}` (body `{ "partner_id": uuid \| null, "own_stock": bool }`) | `scale_id`, `partner_type`, `linked`, `partner_id`, `search` |
| product aliases | `GET /product-aliases`, `GET/PATCH /product-aliases/{id}` (body `{ "product_id": uuid \| null }`) | `scale_id`, `linked`, `product_id`, `search` |
| discount aliases | `GET /discount-aliases`, `GET /discount-aliases/{id}` | `scale_id`, `search` |

- `TicketData`: every field of `Ticket` with `net_weight_kg` and `final_weight_kg`, `product`, `participants` (`partner_type`, `name`, `alias_id`), `discounts` (`name`, `alias_id`, `measured_value`, `discount_percentage`, `weight_kg`), the stock fields, `third_party`, `corrected` (always `false` until #7), `created_at`, `deleted_at`. Not `sent_fingerprint`.
- Decimals (`measured_value`, `discount_percentage`) are JSON strings (`"18.000"`) in requests and responses, read with `rust_decimal`'s `serde-str`: no floating point anywhere.
- The two jobs and the subscribers act with `Actor::system(None, ticket_company_id)`. A ticket's stock transitions are its own transaction with its event and `ActionPerformed`.
- **Audit actions:** `weighing.ticket.register`, `weighing.ticket.request_stock`, `weighing.ticket.repost`, `weighing.ticket.revert`, `weighing.ticket.apply_stock_result` (one per ticket), and `weighing.scale.alert_awaiting` (one per scale).
- **`revert` clears `stock_rejection`**, like `repost`: a rejection kept from before would describe a state the ticket left.
- **The stock job** (`RequestTicketStockUseCase`) takes at most 500 tickets per run, oldest `second_weighing_at` first; each ticket is its own transaction, and one that fails is logged (ticket id and company, never names or plates) and skipped, without stopping the run. The rest wait for the next minute.
- **`PATCH /participant-aliases/{id}`:** an absent field means no change (`backend/CLAUDE.md`, HTTP); `"partner_id": null` unlinks, `"own_stock": false` clears it. Linking a partner clears `own_stock`, and setting `own_stock` clears `partner_id`, since they never go together.
- **Stock transitions are guarded:** every change of `ticket_stock` is `UPDATE weighing.ticket_stock ... WHERE ticket_id = $1 AND stock_status = $expected` joined to a ticket not removed (`deleted_at IS NULL`). 0 rows affected means another writer got there first: the usecase does nothing more (no event, no `ActionPerformed`; for a subscriber, only the inbox entry). The jobs, `repost`, `revert`, and `apply_stock_result` all go this way; `remove` and `purge` take `FOR UPDATE` on the ticket before checking its status.
- **Alias upserts in a fixed order**, so two tickets of the same scale can't deadlock: the product alias, then the participant aliases by `(partner_type, external_id)`, then the discount aliases by `external_id`. Each is `INSERT ... ON CONFLICT (...) DO UPDATE SET name = EXCLUDED.name, normalized_name = EXCLUDED.normalized_name WHERE <alias>.name IS DISTINCT FROM EXCLUDED.name`, then a read of the alias: a row is rewritten only when its name changed.
- **Decimals are validated before the database** (`DomainError::Invalid`, 422, with the field): at most 3 decimal places, and within the column's range: `measured_value` `NUMERIC(9,3)` (0 to 999999.999), `discount_percentage` `NUMERIC(6,3)` (0 to 100, the doc's rule, inside 999.999).
- Rule codes: from the doc, `ticket_conflict` (409, `UseCaseError::Conflict`), `invalid_responsible`, `scale_has_tickets`, `ticket_not_repostable`, `ticket_not_posted`, `ticket_in_stock`, `product_not_in_kilograms`; named here, `name_in_use` (scale name). Texts: question 2.

## 5. Scale automation integration

The automation (outside this repository) is a program with an `auth` integration key; nothing new in `auth`.

- **Key:** an owner (or a member with `integration_key:create`) creates it at `POST /integration-keys` with `permissions: ["ticket:create"]` (plus `scale:read`, if the automation lists its scales). The full key `<id>.<secret>` is shown once; it is revoked with `DELETE /integration-keys/{id}`.
- **Call:** `POST /tickets` with `Authorization: Bearer <id>.<secret>` and no `X-Company-Id` (the key's company is the active one; the header is ignored). A key of a farm gets 404 (`weighing` serves only `GrainMerchant`). The `/auth/*` rate limit doesn't apply.
- **Body** (`RegisterTicketBody`):

```json
{ "scale_id": "uuid", "external_id": "string", "scale_code": "string", "direction": "inbound | outbound",
  "tare_weight_kg": 15000, "gross_weight_kg": 48000,
  "first_weighing_at": "2026-10-13T14:20:00-03:00", "second_weighing_at": "2026-10-13T15:05:00-03:00",
  "tractor_plate": "ABC1D23", "trailer_plates": ["XYZ9K87"],
  "product": { "external_id": "12", "name": "MILHO" },
  "participants": [ { "partner_type": "producer", "external_id": "15", "name": "MARCO" } ],
  "discounts": [ { "external_id": "1", "name": "UMIDADE", "measured_value": "18.0", "discount_percentage": "4.5", "weight_kg": 1485 } ],
  "third_party": false }
```

  Only the first eight fields are required; the others may be absent or `null`. Unknown fields are rejected (`deny_unknown_fields`, 400), so a typo never passes silently.
- **Size limits** (Security G1), checked after trimming, in characters; above them, 422 `invalid` with the field (`external_id`, `participants.0.name`, ...). Generous for real scale software:

| Field | Limit |
|---|---|
| `external_id`, `scale_code`, and the `external_id` of the product, participants, and discounts | 64 |
| `name` of the product, participants, and discounts | 200 |
| `tractor_plate` and each of `trailer_plates` (after `Plate` normalization) | 10 |
| `trailer_plates` | at most 5 |
| `participants` | at most 5 (one per `PartnerType`) |
| `discounts` | at most 30 |
- **Answers:** 201 with the ticket when created; 200 with the existing ticket, as it is now, for a resend with identical data; 409 `ticket_conflict`; 404 when the scale isn't the key's company's or is removed; 422 `invalid` (with `field`) for a broken invariant; 403 without `ticket:create`; 401 for a bad key.
- **`sent_fingerprint`:** SHA-256 (lowercase hex) of the canonical JSON of the request after normalization, fixed now so #7 and #8 never change it:
  - fields in this order: `scale_id`, `external_id`, `scale_code`, `direction`, `tare_weight_kg`, `gross_weight_kg`, `first_weighing_at`, `second_weighing_at`, `tractor_plate`, `trailer_plates`, `product`, `participants`, `discounts`, `third_party`;
  - strings trimmed; plates normalized (`Plate`); times in UTC as `YYYY-MM-DDTHH:MM:SSZ` (sub-seconds dropped); decimals normalized (no trailing zeros, `18.0` → `"18"`); absent and `null` written as `null`, an absent list as `[]`, an absent `third_party` as `false`;
  - `participants` sorted by `partner_type`, `discounts` by `external_id`; no whitespace in the JSON.
  - A resend matches when its fingerprint equals `sent_fingerprint`, or the fingerprint of the ticket's current data built the same way.
- **Concurrency:** two identical sends at once: unique `(scale_id, external_id)` plus `INSERT ... ON CONFLICT DO NOTHING`, then the loser reads the winner's ticket and compares fingerprints.

## 6. finance

```rust
pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()>;
pub const PERMISSIONS: &[&str];   // the doc's list without contract:*, fixation:*, contract_link:* (they come with #10)
pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];
pub use infra::http::ApiDoc;
pub fn router(pool: PgPool, ports: FinancePorts) -> Router;
pub fn subscribers(pool: PgPool, ports: FinancePorts) -> Vec<Arc<dyn EventSubscriber>>;
    // finance.MovementRegistered, finance.PurchaseRejected

#[derive(Clone)]
pub struct FinancePorts {
    pub partners: Arc<dyn PartnerDirectory>,
    pub products: Arc<dyn ProductCatalog>,
    pub tickets: Arc<dyn TicketDirectory>,
    pub harvests: Arc<dyn HarvestCatalog>,
    pub stock: Arc<dyn StockDirectory>,
}

// ports
#[async_trait] pub trait PartnerDirectory: Send + Sync {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError>;
}
pub struct CatalogProduct { pub id: Uuid, pub name: String, pub category: String, pub subcategory: Option<String>, pub removed: bool }
#[async_trait] pub trait ProductCatalog: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<CatalogProduct>, UseCaseError>;
}
pub struct TicketInfo { pub id: Uuid, pub direction: String, pub net_weight_kg: i32, pub carrier_id: Option<Uuid>, pub second_weighing_at: DateTime<Utc> }
#[async_trait] pub trait TicketDirectory: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketInfo>, UseCaseError>;
}
#[async_trait] pub trait HarvestCatalog: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;   // harvest id → crop as stored
}
#[async_trait] pub trait StockDirectory: Send + Sync {
    async fn quantity(&self, company_id: Uuid, product_id: Uuid, owner_id: Option<Uuid>, harvest_id: Option<Uuid>) -> Result<i64, UseCaseError>;
}
```

- `FinancePorts` keeps the router and subscribers signatures stable when #10 and #11 add ports.
- `ProductCatalog::find` returns removed products too, as the doc says ("the products that exist"), with `removed: bool` in `CatalogProduct` (decision d below); a purchase, board price, or input purchase of a removed product is `NotFound`. `ApplyMovementUseCase` takes the category from `MovementRegistered` and only the name from the catalog.
- `StockDirectory::quantity` is a convenience check before `PurchaseRegistered`; the real guard is `inventory`'s `PurchaseRejected`.
- Money rules: `quantity_grams × price_per_sack / 60_000` in `i128`, half up; freight `rate × measure` with `rust_decimal`, rounded to the cent with `RoundingStrategy::MidpointAwayFromZero` (half up for these positive values), then `i64::try_from` (an overflow is `DomainError::Invalid` on `measure`). `measure` is validated before the database: at most 3 decimal places and within `NUMERIC(12,3)` (below 1,000,000,000), else 422 `invalid`. Dates the business sees (`purchased_on`, `sold_on`, `withdrawn_on`, "today" for overdue) are in Brasília time.
- Concurrency: `Title` is saved with its `version`. `ApplyMovementUseCase` writes everything one movement causes in one transaction; `sales.movement_id` and `withdrawals.movement_id` are unique, so a redelivered movement can't create two.
- **Title version, everywhere:** every flow that changes a title's installments or depends on "has settlements" (settlement `register` and `remove`, title `update`, withdrawal `update` and `cancel`, freight `update` and `remove`, the cancellations of `ApplyMovementUseCase` and `PurchaseRejected`) loads the title and writes it with `UPDATE finance.titles SET ..., version = version + 1 WHERE id = $1 AND version = $v`; 0 rows is `RepositoryError::Conflict` and nothing is written. A settlement and its installment's new `settled` go in that same transaction.
- **Operation version and settlement FK:** `finance.sales` and `finance.purchases` carry a `version` too (as withdrawals and freights), written with `WHERE version = $v` by every update. `finance.installments` has `UNIQUE (company_id, title_id, number)`, and `finance.settlements` references it with `FOREIGN KEY (company_id, title_id, installment_number) ... DEFERRABLE INITIALLY DEFERRED`, so a title's installments can be rewritten (deleted and inserted again) inside one transaction without breaking the reference before the commit.
- **`installments.settled` is stored**, kept by the settlement writes, with `CHECK (settled BETWEEN 0 AND amount)`. Settlements have `CHECK (amount > 0)`, `CHECK (interest >= 0)`, `CHECK (discount >= 0)`, and `CHECK (amount + interest - discount > 0)`.
- **`titles.next_due_on`** (the earliest `due_on` of an installment not fully settled, `NULL` when all are settled) is updated in the same transaction as any change to installments or settlements. The title list's order is `next_due_on ASC NULLS LAST, id`, served by `(company_id, next_due_on, id)`.
- **Accounts:** `remove` and `purge` take `FOR UPDATE` on the account before checking its balance or transactions; every write of a transaction (manual, transfer, settlement) takes `FOR SHARE` on its account(s), by id, so an account can't be removed while an entry is being written. The balance comes from `(account_id) INCLUDE (direction, amount) WHERE deleted_at IS NULL`.

**W2-F decisions (2026-11-22, on `agent/w12` `525a165b`)**

- **(a) One writer per operation: accepted.** `OperationWriter::commit(Changes)` writes everything one usecase or one movement causes (entities, titles with their version check, settlements with their transactions, the inbox entry, the `ActionPerformed`s, the events) in one transaction, locking in this fixed order: the inbox entry, then the company's settings row `FOR UPDATE` (it serializes pricing), then the lousas (`board_prices`) `FOR SHARE` by id, then the entities (purchases, sales, withdrawals, input purchases with `FOR SHARE` on their category, freights), then the accounts `FOR SHARE` by id, with the category of each manual transaction, then the titles by id, each after `FOR SHARE` on its category. Because the bag loses the compile-time "no write without audit" of `backend/CLAUDE.md`, `commit` refuses a `Changes` with any entity write and no `ActionPerformed` (`RepositoryError::Unexpected`), and each usecase's tests assert its actions.
- **(b) `sales.source` (`exit` / `transfer`) and `sales.occurred_at`: accepted.** They come from the movement and are internal: `occurred_at` is the moment whose lousa prices a sale to a producer, and `source` finds the sales that wait for a lousa (`(company_id, product_id, occurred_at) WHERE status = 'pending' AND source = 'transfer'`). Not in the API.
- **(c) #10 tables move to #10.** `contracts`, `fixations`, and `contract_links` leave wave 2's first migration (it hasn't been released, so it can still change): #10 designs and reviews them with their behavior. Wave 2 keeps only the nullable seams of section 1 (`purchases.contract_id`, `sales.contract_id`, `sale_items.fixation_id`, always `NULL`, without FK); #10's migration adds the tables and the composite FKs to them (cheap on columns that are all `NULL`).
- **(d) Product names from `ProductCatalog`: accepted**, for title descriptions (`Compra de {product} em ...`). Since a product can be removed between its movement and `finance` applying it, `finance`'s catalog includes removed products (`removed: bool`); the adapter calls a new `inventory::find_products_including_removed(pool, company_id, ids) -> Vec<(ProductSummary, bool)>`.
- **(e) The reversal gap: closed in the event.** A `Reversal` can arrive before the movement it reverses was applied, and `finance` can't tell "not applied yet" (retry) from "nothing to undo" (the reversal of an `Entry`). `MovementRegistered` grows two fields, filled only for a `Reversal`: `reversed_kind: Option<MovementKind>` and `reversed_transfer_purpose: Option<TransferPurpose>` (`#[serde(default)]`; payloads only grow). `finance`: the reversal of an `Exit` or of a `Sale`/`Purchase` transfer whose operation isn't found returns an error (retried, as the doc says); the reversal of anything else changes nothing; with both fields absent (an event from before the change), it keeps today's behavior.
- **(f) Category and settings seed: audited.** Creating the company's categories, or its `Settings`, on the first read is a change, so it records one `ActionPerformed` (`finance.category.seed`, `finance.settings.seed`; actor the caller who read; `after` with the names and keys, no personal data), in the same transaction, only when rows were actually inserted (`ON CONFLICT DO NOTHING ... RETURNING`).

**Routes** (standard routes; money in cents, quantities in grams, prices per saca in cents)

| Resource | Routes | Filters |
|---|---|---|
| accounts | `POST/GET /accounts`, `GET/PATCH/DELETE /accounts/{id}`, `POST /accounts/{id}/purge`, `POST /accounts/{id}/transfer` (body `to_account_id`, `amount`, `occurred_on`, `description`) | — (`name, id` order) |
| transactions | `POST/GET /transactions`, `GET/DELETE /transactions/{id}` | `account_id`, `from`/`to`, `direction`, `category_id` |
| titles | `POST/GET /titles`, `GET/PATCH/DELETE /titles/{id}`, `POST /titles/{id}/purge` | `kind`, `partner_id`, `category_id`, `status` (`open`, `overdue`, `settled`; about the title, see below), `due_from`/`due_to`, `origin` |
| settlements | `POST/GET /settlements` (body `title_id`, `installment_number`, `account_id`, `amount`, `interest`, `discount`, `settled_on`), `GET/DELETE /settlements/{id}` | `title_id`, `account_id`, `from`/`to` |
| categories | `POST/GET /categories`, `GET/PATCH/DELETE /categories/{id}` | `kind` |
| report | `GET /finance/reports/categories?from=&to=` | — |
| settings | `GET /finance/settings`, `PATCH /finance/settings` | — |
| board prices | `POST/GET /board-prices`, `GET/DELETE /board-prices/{id}` | `product_id`, `from`/`to` (on `effective_at`), `in_effect_at` |
| purchases | `POST/GET /purchases`, `GET/PATCH /purchases/{id}` | `producer_id`, `product_id`, `harvest_id`, `status`, `from`/`to` |
| sales | `GET /sales`, `GET/PATCH /sales/{id}`, `POST /sales/{id}/cancel` | `buyer_id`, `product_id`, `harvest_id`, `status`, `from`/`to` |
| withdrawals | `GET /withdrawals`, `GET/PATCH /withdrawals/{id}` (body `fee_per_sack`), `POST /withdrawals/{id}/cancel` | `producer_id`, `product_id`, `harvest_id`, `status`, `from`/`to` |
| input purchases | `POST/GET /input-purchases`, `GET /input-purchases/{id}` | `supplier_id`, `product_id`, `status`, `from`/`to` |
| freights | `POST/GET /freights`, `GET/PATCH/DELETE /freights/{id}` | `ticket_id`, `carrier_id`, `company_pays`, `from`/`to` (on `created_at`) |

- Periods on a date column (`occurred_on`, `due_on`, `settled_on`, `purchased_on`, `sold_on`, `withdrawn_on`, the report) take `from`/`to` as `YYYY-MM-DD`, both inclusive; on a time column (`effective_at`, `in_effect_at`, a freight's `created_at`), date-times with offset, `[from, to)` as in wave 1.
- `POST /purchases` body: `producer_id`, `product_id`, `harvest_id` (or `null`), `quantity`, `purchased_on`, optional `spot_price` (`board_price_id` optional, `premium`), optional `installments` (`due_on`, `amount`). `PATCH /purchases/{id}` sets or clears `spot_price` while `Pending`.
- `POST /input-purchases` body: `supplier_id`, `invoice_number`, `purchased_on`, `category_id`, `items` (`product_id`, `quantity`, `cost`), and exactly one of `installments` or `paid_from` (`account_id`, `settled_on`).
- DTOs carry every field of their entity plus the computed ones of the doc: the account's `balance`; the title's `amount` and each installment's `settled`, `status` (`open`: nothing settled; `partial`; `settled`), and `overdue` (a flag: not settled and `due_on` before today, Brasília); the purchase's, sale's, and withdrawal's items and `value`.
- The title list's `status` filter is about the title, not an installment's status: `open` = an installment not fully settled (`next_due_on IS NOT NULL`), so it includes partially settled and overdue titles; `overdue` = an installment not fully settled is past due (`next_due_on` before today); `settled` = all settled.
- Rule codes from the doc: `category_kind_mismatch`, `account_has_balance`, `transaction_from_settlement`, `title_total_fixed`, `title_generated`, `title_has_settlements`, `purchase_not_pending`, `sale_not_pending`, `installments_total_mismatch`, `product_is_grain`, `board_price_not_in_effect`, `board_price_missing`, `board_price_in_use`, `system_category`, `category_in_use`, `insufficient_stock`; named here: `product_not_grain` (purchase or board price of a product outside `Grain`), `name_in_use` (account, category), `account_has_transactions` (account `purge`), `settlement_exceeds_installment`, `settlement_total_not_positive`, `transaction_before_opening`. Texts: question 2.

## 7. Additions to inventory and notification

**`inventory` (W2-I, Backend Dev A)**, rules in [Tickets](../../backend/crates/inventory/CLAUDE.md#tickets), [Purchases](../../backend/crates/inventory/CLAUDE.md#purchases), [Input purchases](../../backend/crates/inventory/CLAUDE.md#input-purchases):

```rust
pub fn subscribers(pool: PgPool, partners: Arc<dyn PartnerDirectory>) -> Vec<Arc<dyn EventSubscriber>>;
    // inventory.TicketStockRequested, inventory.TicketStockReversalRequested,
    // inventory.PurchaseRegistered, inventory.InputPurchaseRegistered
```

- Usecases `PostTicketStockUseCase`, `ReverseTicketStockUseCase`, `RegisterPurchaseTransferUseCase`, `RegisterInputPurchaseEntriesUseCase`, all `System` only, with `Actor::system(event.request_id, company_id)`.
- Publishes `TicketStockPosted`, `TicketStockRejected`, `TicketStockReversed`, `TicketStockReversalRejected`, and `PurchaseRejected`. An answer without a movement writes the inbox entry and the event with `outbox::enqueue_events`, no `ActionPerformed`; one with a movement also publishes `MovementRegistered` (with `source_ticket_id`, `purchase_id`, or `input_purchase_id` from the origin), all in one transaction.
- Same locks as wave 1: `FOR SHARE` on products and harvests by id, balances `FOR UPDATE` in canonical order, decreases guarded by `quantity >= $q`. An outbound ticket's harvest choice first takes `FOR SHARE` on every candidate harvest (the product's crop, `starts_on` on or before the ticket's date), by id, then `FOR UPDATE` on all the producer's candidate balances (those harvests and sem safra) in canonical order, and only then picks; the chosen balance's decrease is still guarded by `quantity >= $q`.
- Rejection codes (text in the event, never shown as an HTTP error): `invalid_quantity`, `product_not_found`, `product_unit_not_kilogram`, `owner_not_found`, `counterparty_not_found`, `harvest_not_found`, `insufficient_stock`, `movement_not_found`.
- **Audit actions** of the new usecases (one `ActionPerformed` when a movement is written; none for an answer without a movement): `inventory.movement.post_ticket_stock`, `inventory.movement.reverse_ticket_stock`, `inventory.movement.register_purchase_transfer`, `inventory.movement.register_input_purchase_entries` (one per entry).
- **Bad input in an event** (decided 2026-11-22):
  - A ticket or a purchase answers with a rejection, never an error, because `weighing` and `finance` already handle any rejection code (`weighing` stores it in `stock_rejection`; `finance` cancels the purchase): `quantity_grams` or `quantity` not above 0 or above the maximum is `TicketStockRejected` / `PurchaseRejected` with code **`invalid_quantity`**. A product missing in the company is `product_not_found`, as the doc says.
  - An outbound ticket with a `counterparty_id` checks it with `PartnerDirectory::exists(company_id, counterparty_id)`, right after the owner, and rejects with the new code **`counterparty_not_found`** (not `owner_not_found`, so the user knows to fix the `Customer` link, not the producer's).
  - An input purchase has no rejection event. An item with a bad quantity or cost, or a product that doesn't exist in the company (removed products still count as existing), returns an error to the dispatcher: the event is retried and ends failed, logged for the operator; `finance` doesn't learn it. What `finance` should do instead is question 3.
  - Who changes code: **Backend Dev A** (`PostTicketStockUseCase`, `RegisterPurchaseTransferUseCase`: `invalid_quantity` as a rejection; `PostTicketStockUseCase`: the `counterparty_not_found` check). `weighing` and `finance` need no change: they handle any code. The ticket screen's text for the two new codes joins question 2.
- **Choices the docs left silent, confirmed:** an `occurred_at` in the future becomes now for purchases and input purchases too, as for tickets (only clock skew can cause it, since `finance` refuses future dates); a ticket's `harvest_id` is ignored when the product isn't `Grain` (only grain balances have a harvest).
- `ReverseMovementUseCase` now meets `Purchase` transfers and `InputPurchase` entries for real (all entries of a purchase together); no code change is expected, but its tests cover both.
- No new route and no new migration (the `origin` `CHECK` already accepts every value).

**`notification` (W2-N, Backend Dev B)**, rules in [How a message is sent](../../backend/crates/notification/CLAUDE.md#how-a-message-is-sent):

- `SendAlertUseCase`, called by the new `notification.TicketsAwaitingStockDetected` subscriber: the responsible if `RecipientDirectory.members` still lists them, else the company's owners; WhatsApp only; template `TicketsAwaitingStock` (singular for 1 ticket, plural otherwise).
- `notification::subscribers` keeps its signature; only the returned list grows. No new migration (the `template` `CHECK` already has the eleven values).

## 8. app wiring

All W2-W's, in `backend/app/`.

- **Startup:** run `weighing::migrate` and `finance::migrate` after the wave 1 modules; add both `PERMISSIONS` to the catalog; merge `weighing::router` and `finance::router` with `restrict_to_kinds`; add both `ApiDoc`s; regenerate `openapi.json`.
- **Adapters** (one file each; an existing struct gains the new `impl`s):

| Adapter | Implements | Calls |
|---|---|---|
| `PartyPartnerDirectory` (exists) | `weighing::PartnerDirectory`, `finance::PartnerDirectory`, `inventory::PartnerDirectory` (already) | `party::find_partners` |
| `PartyMembershipDirectory` (exists) | `weighing::MembershipDirectory` | `party::find_membership` |
| `InventoryProductCatalog` | `weighing::ProductCatalog` (`measured_in_kilograms` = `unit == "kilogram"`) with `inventory::find_products`; `finance::ProductCatalog` (with `removed`) with `inventory::find_products_including_removed` | `inventory` |
| `InventoryHarvestCatalog` | `weighing::HarvestCatalog`, `finance::HarvestCatalog` | `inventory::find_harvests` |
| `InventoryStockDirectory` | `finance::StockDirectory` | `inventory::find_balances` with one `BalanceKey` |
| `WeighingTicketDirectory` | `finance::TicketDirectory` | `weighing::find_tickets` |

- **Subscribers:** add `weighing::subscribers(pool)`, `finance::subscribers(pool, ports)`, and `inventory::subscribers(pool, partners)`; `notification`'s list grows by itself.
- **Jobs:**

| Job | Lock key | Period | Calls |
|---|---|---|---|
| `TicketStockJob` | `0x5343_5643_0005` | every minute | `weighing::request_ticket_stock_usecase` |
| `TicketAlertsJob` | `0x5343_5643_0006` | every hour | `weighing::alert_awaiting_tickets_usecase` |

  Next free lock key: `0x5343_5643_0007`. Both call with `Caller::system(None)`.
- No new environment variable.

## 9. Migrations

Same rules as wave 1 (own schema and `_sqlx_migrations` table per module, `SET LOCAL lock_timeout = '5s'`, a down file, no extension).

| Schema | Block reserved | First migration |
|---|---|---|
| `weighing` | `20261122010000`–`20261122015900` | `20261122010000_create_weighing_tables` |
| `finance` | `20261122020000`–`20261122025900` | `20261122020000_create_finance_tables` |
| `inventory` | its wave 1 block, next free: `20261121030100` | none expected in this wave |
| `notification` | its wave 1 block, next free: `20261121010100` | none expected in this wave |

- Each first migration creates every table of its doc (including the #7 and #10 seams of section 1), its inbox, its `CHECK`s on every stored enum value, and composite FKs with `company_id` for every reference inside the module (`(company_id, scale_id)`, `(company_id, title_id)`, `(company_id, account_id)`, `(company_id, category_id)`, ...), with `UNIQUE (company_id, id)` on the referenced tables. Tables are empty then, so plain `CREATE INDEX` is fine.
- References to other modules (`partner_id`, `product_id`, `harvest_id`, `ticket_id`, `movement_id`) have no FK, as always.
- **Ticket children carry `company_id`:** `ticket_products`, `ticket_participants`, `ticket_discounts`, `ticket_stock`, and `ticket_corrections` have `company_id`, with composite FKs `(company_id, ticket_id)` → `tickets (company_id, id)` and `(company_id, alias_id)` → the alias tables `(company_id, id)`; each alias column has its own index (`ticket_products (alias_id)`, `ticket_participants (alias_id)`, `ticket_discounts (alias_id)`).
- **Participant alias type:** `ticket_participants (company_id, alias_id, partner_type)` → `participant_aliases (company_id, id, partner_type)`, with `UNIQUE (company_id, id, partner_type)` on `participant_aliases`, so a participant always points to an alias of its own type.
- **`CHECK`s:** `weighing.tickets` has `CHECK (discount_weight_kg BETWEEN 0 AND gross_weight_kg - tare_weight_kg)`; `finance.titles` unique `(origin, origin_id) WHERE origin_id IS NOT NULL AND deleted_at IS NULL`; the settlement and installment `CHECK`s of section 6.
- **One index per list order and per filter, starting with `company_id`:**

| Table | Indexes |
|---|---|
| `weighing.tickets` | `(company_id, second_weighing_at DESC, id DESC)`; `(company_id, scale_code)` |
| `weighing.ticket_stock` | partial on `awaiting_links` (the jobs) |
| `finance.transactions` | `(company_id, occurred_on DESC, created_at DESC, id DESC)`; `(account_id) INCLUDE (direction, amount) WHERE deleted_at IS NULL`; `(origin, origin_id)` |
| `finance.titles` | `(company_id, next_due_on, id)`; `(company_id, partner_id)` |
| `finance.settlements` | `(company_id, settled_on DESC, id DESC)`; `(title_id)`; `(account_id)` |
| `finance.purchases` | `(company_id, purchased_on DESC, id DESC)`; `(company_id, producer_id)` |
| `finance.sales` | `(company_id, sold_on DESC, id DESC)`; `(company_id, buyer_id)` |
| `finance.withdrawals` | `(company_id, withdrawn_on DESC, id DESC)`; `(company_id, producer_id)` |
| `finance.input_purchases` | `(company_id, purchased_on DESC, id DESC)`; `(company_id, supplier_id)` |
| `finance.freights` | `(company_id, created_at DESC, id DESC)`; `(company_id, ticket_id)`; `(company_id, carrier_id)` |

  Lists not named here (`purchase`, `sale`, `withdrawal` default order) use the date column `DESC, id DESC`. Filters not in the table (`product_id`, `harvest_id`, `status`) are served by these indexes plus a filter, until volume says otherwise.
- `weighing.tickets.net_weight_kg` and `final_weight_kg` are `GENERATED ALWAYS AS (...) STORED`; decimals are `NUMERIC(9,3)`, `NUMERIC(6,3)`, and `NUMERIC(12,3)` as the docs say.

## 10. Questions for the user

1. **A ticket sent with `third_party: true` before #8 ships.** #6 accepts the field (it is in the body and the fingerprint), but marking a ticket avulsa is #8. Either (a) #6 also does #8's import part (AC-1 and AC-2: a `third_party` ticket is `Skipped`, never in the stock; marking by hand stays in #8), or (b) #6 answers 422 `invalid` on `third_party` for `true` until #8, so an avulsa ticket never reaches the stock by mistake but the automation can't send it yet. **Provisional: (b)**, cheap to change. Recommendation: (a), a few lines in `register`, so the automation never has to hold tickets back.
2. **Texts of the rule errors** (pt-BR, users read them). The developers use these placeholders until the user approves or rewrites them:

| Code | Placeholder |
|---|---|
| `ticket_not_repostable` | Só é possível relançar um ticket rejeitado ou desfeito. |
| `ticket_not_posted` | Só é possível desfazer um ticket lançado no estoque. |
| `ticket_in_stock` (remove, purge) | Desfaça o lançamento do ticket no estoque antes de excluí-lo. |
| `invalid_responsible` | O responsável precisa ser membro da empresa com acesso aos tickets. |
| `scale_has_tickets` | A balança tem tickets e não pode ser apagada. |
| `product_not_in_kilograms` | O produto precisa ser medido em quilos. |
| `ticket_conflict` | Este ticket já foi enviado com outros dados. |
| `name_in_use` | Já existe uma balança / conta / categoria com este nome. |
| `category_kind_mismatch` | A categoria não é do tipo certo (despesa ou receita). |
| `account_has_balance` | A conta ainda tem saldo. |
| `account_has_transactions` | A conta tem lançamentos e não pode ser apagada. |
| `transaction_before_opening` | A data é anterior à abertura da conta. |
| `transaction_from_settlement` | Este lançamento veio de uma baixa: estorne a baixa. |
| `title_total_fixed` | O total deste título vem da operação e não pode mudar. |
| `title_generated` | Este título foi gerado por uma operação e não pode ser excluído. |
| `title_has_settlements` | O título já tem baixas. Estorne-as antes. |
| `settlement_exceeds_installment` | O valor passa do que a parcela ainda deve. |
| `settlement_total_not_positive` | O valor da baixa, com juros e desconto, precisa ser maior que zero. |
| `purchase_not_pending` / `sale_not_pending` | Só é possível alterar uma compra / venda pendente. |
| `installments_total_mismatch` | A soma das parcelas é diferente do valor total. |
| `product_is_grain` | Compras de insumo não aceitam produtos da categoria Grãos. |
| `product_not_grain` | Este produto não é da categoria Grãos. |
| `board_price_not_in_effect` | Esta lousa não estava em vigor nessa data. |
| `board_price_missing` | Não há lousa de {produto} em vigor nesse momento. (from the finance doc) |
| `board_price_in_use` | Esta lousa já foi usada em compras ou vendas. |
| `system_category` | Categorias do sistema não podem ser excluídas. |
| `category_in_use` | A categoria está em uso. |
| `invalid_quantity` (ticket stock) | A quantidade do ticket é inválida. |
| `counterparty_not_found` (ticket stock) | O cliente do ticket não está cadastrado nesta empresa. |
| `harvest_crop_mismatch` (purchase register) | A safra não é da cultura do produto. |
| `withdrawal_not_open` (withdrawal update, cancel) | Esta retirada foi cancelada ou desfeita e não pode mudar. |

3. **An input purchase `inventory` can't register** (an item whose product doesn't exist in the company, or a bad quantity or cost; `finance` validates both, so only a bug or a purge in between causes it). Today the event fails and only the operator sees it; `finance` keeps the purchase `Registered` and its payable. Should `inventory` answer with a rejection event, and `finance` then cancel the input purchase and its payable (or mark it `Reverted` when the payable has settlements, as for a purchase)? This adds an event and a `finance` subscriber. **Provisional:** the failed event, for the operator.
