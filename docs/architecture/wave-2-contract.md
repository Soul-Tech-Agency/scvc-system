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

## 4. weighing

## 5. Scale automation integration

## 6. finance

## 7. Additions to inventory and notification

## 8. app wiring

## 9. Migrations

## 10. Questions for the user
