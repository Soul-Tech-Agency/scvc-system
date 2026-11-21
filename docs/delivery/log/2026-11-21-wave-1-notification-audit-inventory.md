# Wave 1: notification, audit, inventory

**Status:** QA verified and reviewed; trial integration green. **Not integrated yet:** waiting for the user's authorization to merge into `main` (after slice #0).

## Scope

Backlog #3 notification, #4 audit, #5 inventory, per [wave-1-contract.md](../../architecture/wave-1-contract.md) and the module docs ([notification](../../../backend/crates/notification/CLAUDE.md), [audit](../../../backend/crates/audit/CLAUDE.md), [inventory](../../../backend/crates/inventory/CLAUDE.md)). Excluded: items under "Pending" (SMS, records without a company, storage fee) and the parts that come with #6, #9, #13, #14.

## Revision

`agent/w10` 72b46697 = slice #0 (7ef72a1a) + `agent/w3` 8712a817 (W1-K kernel and skeletons from `agent/w9`, W1-N notification, W1-A audit from `agent/w11` 2262aefc, W1-I inventory from `agent/w9` 95e63ded, W1-W app wiring) + QA tests `agent/w4` b5070845 + contract `agent/w1` 0f6db78c.

## Gates

| Gate | Verdict |
|---|---|
| QA [Backend] | approved per slice and for the whole wave (cross-module journeys); app 133, audit 110, auth 176, inventory 116, notification 72, party 215, kernel 255 tests with DB |
| Code Reviewer | approved: W1-K, W1-N, W1-A, W1-I, W1-W and the assembly |
| QA [Security] | approved; 0 critical, 0 new high, mediums fixed (audit id replacement, delivery audit without company), lows fixed or accepted, 3 informational |
| Database Architect | approved: contract data review (2 high, 6 medium applied before coding) and the three migrations |
| Software Architect | contract and its updates |
| Integration (DevOps) | fmt, clippy `-D warnings`, all tests with and without DB, `cargo deny`, `cargo audit`, binary start on a scratch DB: pass |

## Provisional until the user answers

Inventory rule error texts (contract section 9 placeholders); average cost in cents per kg, L or unit, half up, display only; 405 text.

## Accepted risks

See [decisions.md](../decisions.md), 2026-11-21: outbox events without a subscriber; code delivered after the user's purge; `UserRegistered` data in failed outbox events; chrono/chrono-tz unmaintained (review 2027-02-20).

## Follow-ups

- Production Evolution URL must be https; `DATABASE_MAX_CONNECTIONS` (default 20); `APP_ENV` must not be development in production (startup warns).
- `MovementRegistered` and `ProductPurged` wait in the outbox until finance and weighing subscribe.
- Open user questions: [board.md](../board.md).
