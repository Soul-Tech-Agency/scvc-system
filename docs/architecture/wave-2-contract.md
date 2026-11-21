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

## 3. shared_kernel additions

## 4. weighing

## 5. Scale automation integration

## 6. finance

## 7. Additions to inventory and notification

## 8. app wiring

## 9. Migrations

## 10. Questions for the user
