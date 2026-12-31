# ADR 0061: Receiving and checking farm inputs

**Status:** proposed (2026-12-31). Built up to receiving, behind a switch that is off; closing and reopening (part 6 of the spec) are still to be built.
**Backlog:** #107. **Decided by the user (2026-12-29 and 2026-12-30):** the rules under "By the user" in the spec. **Related:** [the spec](../product/features/farm-input-receipt.md), [input purchases](../../backend/crates/finance/docs/input-purchases.md), [reversals](../../backend/crates/inventory/docs/transfers-and-reversals.md), [period close](../../backend/crates/finance/docs/period-close.md), [events](../../backend/crates/shared_kernel/docs/events.md), [production data](../../backend/docs/production-data.md).

## Context

An input purchase entered the stock whole, on its own date. The spec lets the goods come later, in loads, with more or less than was bought. `inventory` reversed every live entry of a purchase together, and `finance` canceled the purchase, its bill, and the carrier's freight on the first of those reversals. With two loads, undoing one would cancel everything.

## D1. A receipt lives in `finance`

`finance` knows what was bought, what it cost, and what is missing. `inventory` only gets the goods that arrived, with their cost.

| Table | Holds | Changes later |
|---|---|---|
| `finance.input_purchases`, 4 new columns | `awaits_delivery` (default `false`), `undone_at`, `undone_by`, `undo_reason` | the undo, once |
| `finance.input_receipts` | purchase, `received_on`, `excess_reason`, who, when | the undo, once |
| `finance.input_receipt_items` | receipt and line (key), `quantity` with the excess, `excess`, `cost` | nothing |
| `finance.input_purchase_closings` | purchase and line, `quantity`, `cost`, `reason`, who, when | the reopening, once |
| `inventory.movements`, 1 new column | `input_receipt_id`, on a receipt's entry and on its reversal | nothing |

- An item points to the purchase's line, not to the product. What is missing, and the delivery shown, are computed on each read.
- Receipts and closings have `company_id`, and every read and write filters by it: another company's purchase is 404. A composite key with the company would need a unique index over an existing table.
- The entry keeps the origin `input_purchase` and the purchase's id, so today's lists and older versions still read it.

| Rejected | Why |
|---|---|
| a new status, or a new movement origin | an older version can't read it |
| the receipt's id as the entry's origin id | the stock would lose the entries of a purchase |
| receipts in `inventory` | cost and shortage depend on the purchase and its freight |

The three tables of `finance` go with their purchase (`ON DELETE CASCADE`).

## D2. The messages

- **`InputPurchaseRegistered`** (finance to inventory) goes out once per receipt, with one new field, `input_receipt_id: Option<Uuid>`. `occurred_at` is the start of `received_on` in Brasília; each item has the `quantity` in g, ml, or un, with the excess, and the `cost` in cents. A purchase that waits sends nothing at its register.
- **`MovementRegistered`** (inventory to finance) gains nothing: the reversal of a whole purchase carries `input_purchase_id`, as today, and that of one receipt leaves it empty, so `finance` ignores it in any version.
- **`InputReceiptRejected`** (inventory to finance, new) has the company, the purchase, the receipt, and a `code`. It follows `PurchaseRejected`, for an error that never passes, such as a product deleted for good on the way. `finance` undoes the receipt, and its goods are missing again.

| Case | What happens |
|---|---|
| the same message twice | the inbox drops the second |
| out of order | nothing: each entry stands alone |
| ten failures (about 43 minutes) | the message stays, marked as failed, until an operator runs `requeue-failed --id`; meanwhile the purchase can't be undone |
| an older version reads it | it ignores the new field, and the goods enter without the link; undoing that purchase would later be refused, never done wrong. D6 keeps this from happening |

Rejected: a new event for a receipt. An older version would leave it in the queue, with the goods never in the stock.

## D3. The purchase's row decides every race

Receiving and undoing, and later closing and reopening, add 1 to `version` on the purchase's row, in the transaction that writes their own rows. The request brings the `version` the person saw; no row updated means 409 `conflict`.

- **Two people receiving:** the first commit wins; the other gets 409.
- **The same receipt sent twice:** the `Idempotency-Key` is read before the version and answers the saved receipt.
- **A receipt against an undo:** the undo starts in the stock, so `finance` joins the stock's transaction, as it already does for the bills:
  1. `check_undo`, before the transaction, refuses in this order: a closed month; a live receipt that is not among the entries being reversed (`input_purchase_awaiting_stock`); a payment on a bill (`title_has_settlements`). Undoing one receipt doesn't look at money.
  2. `hold_undo`, the last step of the transaction, takes the shared key of the purchase's month, the bills by id, and then the purchase's row, both `FOR UPDATE NOWAIT`. If a version changed, it is 409 and nothing is written. Otherwise it marks the receipts undone and, for the whole, the purchase, with who and why.

A receipt saved before `hold_undo` changes the version, so the undo loses; one sent after it loses. `finance` knows of the undo in the same commit, and the event that follows only cancels the bill and the freight. The order is always months, bills, purchase, and `hold_undo` never waits, so there is no deadlock.

With nothing received there is no entry to reverse: `POST /input-purchases/{id}/undo` does the same inside `finance`. A receipt goes through the unit of work like any other change: the purchase's `UPDATE` first, then the receipt and its items, then the event and the audit, in one transaction.

| Rejected | Why |
|---|---|
| `finance` learns of the undo by the event | a receipt saved in between takes the wrong cost, or enters a canceled purchase |
| asking and answering by events | the person is refused after the screen said yes |
| a lock table | the purchase's row already has a version |

## D4. Closed month and closed harvest

| Step | Date that counts | Who refuses |
|---|---|---|
| receive | `received_on` | `finance`; the stock doesn't ask again (AC-41) |
| undo a receipt | `received_on` | `inventory` |
| undo a purchase | each receipt's and the purchase's | `finance`, and `inventory` in its transaction |
| undo with nothing received | the purchase's; the bill's estorno is dated today | `finance` |
| close, reopen | none: no stock and no money moves | nobody |

A closed harvest refuses none of them: an input has no harvest until it is applied. When the undo comes from the stock, the bill's estorno takes the purchase's date; today's rule, the date of the first reversal to arrive, would vary with several loads.

## D5. Cost

Per line, in `i128`, with `total` as the item's cost in the stock, its share of the freight included:

- `missing` = bought − live receipts without their excess − the closings in force; `left` = `total` − their costs.
- `part` = the smaller of what arrived and `missing`. The rest is excess, in the same entry, at zero.
- `cost` = 0 when `part` is 0; `left` when `part` = `missing`; else the smaller of `floor(total × part ÷ bought)` and `left`.

An item with a closing in force takes no receipt until it is reopened, so what comes late enters with its cost. A closing keeps all that is missing, with its cost; an undo or a reopening gives back exactly what was taken. The average stays the stock's, computed at each entry as today: excess lowers it, applications already made don't change, and an undo takes out the receipt's own cost. A small script checked the rule against the spec's figures and 200,000 random sequences: no cent is lost.

Known limit: undoing a receipt never reprices another. Excess of a later receipt stays at zero until that one is undone too.

## D6. Rollout and the way back

`INPUT_RECEIPT_ACTIVE: bool = false`, in `finance`, refuses one thing: a register with `awaits_delivery: true` (422 `input_receipt_unavailable`). The rest is live in the reading release; the switch turns on in the next one, which changes only the server. Older purchases read as "Recebida" and are undone as today; no row of theirs is written.

| After | The system can go back to |
|---|---|
| the migrations and the reading release | the version before, built with the newer migration files |
| the switch on, before any purchase waits | the same |
| the first purchase that waits | the reading release, never further |

## D7. People, permission, records

- **Permission:** `input_receipt:create` is enough to receive, close, and reopen; nobody gets it by itself. An integration key can't hold it, and the assistant is refused. A product removed since the purchase is still received, because the goods exist; one deleted for good is 404. Without `input_purchase:read`, the list and the purchase open with every value `null`. Undoing stays with `movement:create`.
- **Reasons** live only in `finance`, up to 10,000 characters with line breaks. The stock's reversal keeps none: the purge of a supplier doesn't reach it. An integration key and the assistant read neither reasons nor people's names.
- **Audit:** each act has its action, with the supplier as subject and the reasons as personal fields, read only with `input_purchase:read`. `hold_undo` writes the undo's.
- **Purge and export:** the new rows go with the purchases. The export gains three files and, in the purchases' file, who undid it, when, why, and how it entered the stock.
- **Assistant:** the new routes are closed to it, and `scope` is hidden from it.

## Consequences

- Undoing in the stock takes a `scope`: `receipt` or `purchase`. Without it the whole purchase is undone, as today. An older server answers 400 to it, and nothing is undone.
- An older server ignores `awaits_delivery` and puts the goods in the stock at once. So the server goes out before the screens; the form asks only when `GET /finance/settings` says `input_receipts_active: true`; and only `awaits_delivery: true` in the register's answer confirms that the purchase waits.
- Three defaults stand until the user answers, and another answer changes no saved row: what was paid and never came is a general expense, computed on read; a receipt may be dated before the purchase, with a warning; who only receives sees no prices.
