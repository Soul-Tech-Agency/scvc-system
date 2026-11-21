# Wave 1 contract: notification (#3), audit (#4), inventory (#5)

What the three modules and `app` promise each other, so three Backend Developers can build them in parallel on top of slice #0 (integrated at `7ef72a1a`). The rules stay in the module docs: [notification](../../backend/crates/notification/CLAUDE.md), [audit](../../backend/crates/audit/CLAUDE.md), [inventory](../../backend/crates/inventory/CLAUDE.md), [backend](../../backend/CLAUDE.md), [app](../../backend/app/CLAUDE.md). Conventions not repeated here come from [slice-0-contract.md](slice-0-contract.md): runtime `FromRow` queries with `#[sqlx::test]` tests, `lib.rs` shape, OpenAPI schema names, rule errors as `DomainError::Rule`.

## 1. Scope and what is excluded

A subscriber is built when its event's publisher exists or ships in this wave; the rest come with the feature that publishes it. Events published here with no subscriber yet (`MovementRegistered`, `ProductPurged`) wait in the outbox, as designed.

| Module | In wave 1 | Out (with the feature that brings it) |
|---|---|---|
| `notification` | the `Delivery` entity and table; `SendCodeUseCase` with the four code templates (`LoginCode`, `SignUpCode`, `ContactChangeCode`, `CompanyPurgeCode`, all from `LoginCodeRequested`); `SendMemberAddedUseCase` (`MemberAdded`, see section 3); `PurgeUserDeliveriesUseCase` (`UserPurged`); `MessageGateway` with `ChannelRouter`, `SmtpGateway`, `EvolutionGateway`, `LogGateway`; the `RecipientDirectory` port | `send_alert` (#6 weighing), `send_certificate_alert` (#13), `send_company_purge_scheduled`, `send_company_purge_canceled`, `send_company_export_ready` (#14) |
| `audit` | `RequestRecord` and `ChangeRecord` register (from `RequestHandled`, `ActionPerformed`), get, list; `AnonymizeRecordsUseCase` for `UserPurged` and `PartnerPurged`; `purged_subjects` and late records; `EnsurePartitionsUseCase` | the `CompanyPurged` subscriber and `export_company` (#14) |
| `inventory` | products, harvests (with `costs`), manual movements (`register`, `get`, `list`, `reverse`), transfers between companies, stock balances, average cost; `find_products`, `find_harvests`, `find_balances`; publishes `MovementRegistered` and `ProductPurged` | tickets: `post_ticket_stock`, `reverse_ticket_stock` and their events (#6); `register_input_purchase_entries`, `register_purchase_transfer`, `PurchaseRejected` (#9); the `CompanyPurged` subscriber and `export_company` (#14) |

**Excluded because they are under "Pending"** (never implemented until the user defines them):
- `notification` Pending 1: SMS.
- `audit` Pending 1: records without a company are not exposed by any route (platform admin).
- `inventory` Pending 1: storage fee; nothing about it is built.

In wave 1, `inventory`'s `reverse` can only meet a `Sale` transfer (a `Purchase` transfer and an `InputPurchase` entry come from `finance` in #9); its code still follows the full rule. The database `CHECK`s on `origin` already accept every `MovementOrigin` value, so #6 and #9 add no migration for them.

## 2. Owners of the shared files and the slice plan

Every shared file has one owner. Nobody else edits it; a need goes to its owner.

| File | Owner | When |
|---|---|---|
| `backend/Cargo.toml` (members and `[workspace.dependencies]`), `backend/Cargo.lock`, `backend/deny.toml` | **W1-K** | in W1-K; later changes go back to W1-K's owner. At integration, the Maestro resolves `Cargo.lock` by regenerating it |
| `crates/shared_kernel/**` (code and `CLAUDE.md` catalog) | **W1-K** | section 3 |
| Each new crate's skeleton: `Cargo.toml`, `sqlx.toml`, empty `migrations/`, the layered folders, and `lib.rs` with the exact signatures of sections 4–6 and `todo!()` bodies | **W1-K** | so W1-W compiles against it at once |
| Everything else inside `crates/notification`, `crates/audit`, `crates/inventory` | W1-N, W1-A, W1-I | after W1-K |
| `backend/app/**` (`main.rs`, `config.rs`, adapters, dispatcher registration, jobs, `.env.example`), `backend/openapi.json` | **W1-W** | section 7 |

Module developers add no dependency themselves: W1-K puts in each crate's `Cargo.toml` every dependency section 4–6 names (from `[workspace.dependencies]`), so `Cargo.lock` stays stable while they work.

**Slices**

| Slice | Owner (proposed) | Depends on | Content |
|---|---|---|---|
| W1-K | Backend Dev A (built the kernel in S0a/S0b) | — | section 3, the three crate skeletons, workspace dependencies (`lettre`, `reqwest`), `cargo deny check` green |
| W1-N | Backend Dev 1 | W1-K | `notification`, section 4 |
| W1-A | Backend Dev 2 | W1-K | `audit`, section 5 |
| W1-I | Backend Dev 3 | W1-K | `inventory`, section 6 |
| W1-W | the slice #0 `app` developer (S3) | W1-K to start; W1-N, W1-A, W1-I merged to finish | section 7 |

W1-K is small and goes first. Then W1-N, W1-A, W1-I, and W1-W run in parallel; W1-W wires against the stubs and finishes, with `openapi.json`, once the three are merged. Each slice goes through `backend-qa`, and `security-qa` reviews the wave as a whole.

## 3. shared_kernel additions

All from the kernel's catalog, unchanged; none is sensitive and none has `expires_at`.

```rust
// value_objects: text_enum, serde snake_case, ToSchema with feature http
pub enum MovementKind { Entry, Exit, Transfer, Adjustment, Loss, Reversal }   // entry / exit / transfer / adjustment / loss / reversal
pub enum TransferPurpose { Purchase, Sale, Correction }                        // purchase / sale / correction

// events/party.rs
pub struct MemberAdded { pub company_id: Uuid, pub company_name: String, pub user_id: Uuid }   // TYPE "MemberAdded"

// events/inventory.rs
pub struct ProductPurged { pub product_id: Uuid, pub company_id: Uuid }                          // TYPE "ProductPurged"
pub struct MovementRegistered {                                                                  // TYPE "MovementRegistered"
    pub movement_id: Uuid,
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub category: String,
    pub kind: MovementKind,
    pub transfer_purpose: Option<TransferPurpose>,
    pub counterparty_id: Option<Uuid>,
    pub source_ticket_id: Option<Uuid>,
    pub input_purchase_id: Option<Uuid>,
    pub purchase_id: Option<Uuid>,
    pub reverses_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub changes: Vec<BalanceChange>,
}
pub struct BalanceChange { pub company_id: Uuid, pub product_id: Uuid, pub owner_id: Option<Uuid>, pub harvest_id: Option<Uuid>, pub delta: i64 }
```

- Each event gets a round-trip test and its exact JSON test, like `CallerKind`: these payloads are frozen once published.
- `MemberAdded` is published by `party` in #1; `notification` consumes it in this wave, so both sides use the kernel's struct.
- Nothing else is added: `Template`, `ActorKind`, and `ProductCategory` belong to their modules.

## 4. notification

## 5. audit

## 6. inventory

## 7. app wiring

## 8. Migrations

## 9. Questions for the user
