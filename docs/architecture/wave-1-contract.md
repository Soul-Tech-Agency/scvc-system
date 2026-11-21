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

## 3. shared_kernel additions

## 4. notification

## 5. audit

## 6. inventory

## 7. app wiring

## 8. Migrations

## 9. Questions for the user
