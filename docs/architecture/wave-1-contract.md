# Wave 1 contract: notification (#3), audit (#4), inventory (#5)

What the three modules and `app` promise each other, so three Backend Developers can build them in parallel on top of slice #0 (integrated at `7ef72a1a`). The rules stay in the module docs: [notification](../../backend/crates/notification/CLAUDE.md), [audit](../../backend/crates/audit/CLAUDE.md), [inventory](../../backend/crates/inventory/CLAUDE.md), [backend](../../backend/CLAUDE.md), [app](../../backend/app/CLAUDE.md). Conventions not repeated here come from [slice-0-contract.md](slice-0-contract.md): runtime `FromRow` queries with `#[sqlx::test]` tests, `lib.rs` shape, OpenAPI schema names, rule errors as `DomainError::Rule`.

## 1. Scope and what is excluded

## 2. Owners of the shared files and the slice plan

## 3. shared_kernel additions

## 4. notification

## 5. audit

## 6. inventory

## 7. app wiring

## 8. Migrations

## 9. Questions for the user
