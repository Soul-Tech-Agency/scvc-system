# Wave 2 contract: weighing (#6) and finance (#9)

What `weighing`, `finance`, the additions to `inventory` and `notification`, and `app` promise each other, so they can be built in parallel on top of wave 1 (integrated at `72b46697`). The rules stay in the module docs: [weighing](../../backend/crates/weighing/CLAUDE.md), [finance](../../backend/crates/finance/CLAUDE.md) and its [stock and pricing](../../backend/crates/finance/docs/stock-and-pricing.md), [inventory](../../backend/crates/inventory/CLAUDE.md), [notification](../../backend/crates/notification/CLAUDE.md), [backend](../../backend/CLAUDE.md), [app](../../backend/app/CLAUDE.md). Every convention of [slice-0-contract.md](slice-0-contract.md) and [wave-1-contract.md](wave-1-contract.md) holds: SQL from constants (`concat!`), runtime `FromRow` queries with `#[sqlx::test]` tests, `persistent(false)` on list queries, composite FKs with `company_id` inside a module, outcome enums from repositories that check rules under a lock, locks in a canonical order, `from`/`to` period filters, `deleted_at` in DTOs, schema names unique across the workspace.

## 1. Scope and what is excluded

## 2. Owners of the shared files and the slice plan

## 3. shared_kernel additions

## 4. weighing

## 5. Scale automation integration

## 6. finance

## 7. Additions to inventory and notification

## 8. app wiring

## 9. Migrations

## 10. Questions for the user
