# ADR 0060: A grain purchase opened from a received note

**Status:** proposed (2026-12-31). Written, not compiled or tested.
**Backlog:** #154, slice 4. **Decided by the user (2026-12-29):** FIS-44 (from an imported note, the person may choose to start the purchase) and FIS-49 (one bill per note). **Related:** [note-to-purchase](../product/features/note-to-purchase.md), [ADR 0018](0018-invoice-import.md) (Decision 10 asks for this one), [finance, Purchases](../../backend/crates/finance/docs/purchases-sales-withdrawals.md), [fiscal, The purchase registered from a note](../../backend/crates/fiscal/docs/invoices.md), [production data](../../backend/docs/production-data.md).

## Context

A note never moves stock nor creates a purchase by itself, and ADR 0018 leaves "create a purchase from a note" to a decision of its own. With #154 a person opens "Registrar compra" from a received note, checks the fields, and saves. The same note must not become two purchases, nor a purchase and a bill, not even when two people save at the same moment. `fiscal` owns the note and its link, `finance` owns the purchase and the bill, and neither reads the other's tables.

## D1. The purchase stays `finance`'s, and only its register moves stock

`POST /purchases` gains the optional `fiscal_invoice_id`. The person still gives every value, and every other rule holds. `PurchaseRegistered` is published once, as for any purchase, and carries the note so that `fiscal` links it. The link publishes no stock event, whoever makes it and however many times, so the invariant of ADR 0018, Decision 10, stands.

| Rejected | Why |
|---|---|
| the screen registers the purchase and then links the note | two people, or a lost connection in between, leave two purchases, or one without its note |
| `fiscal` creates the purchase | the rules of price, stock and tax would live in two modules |

## D2. `finance` keeps which note each purchase came from

In a table of its own, `finance.purchase_fiscal_notes`: the note's id and number, written with the purchase, in one transaction, and never changed. A column in `finance.purchases` would put a new unique rule on a table that has rows. Asking only `fiscal` for its link would leave a gap: the link arrives later, by the event, and until then the note would look free.

## D3. Which purchase holds a note

The one opened from it, until it is `canceled`; one left `reverted`, with a payment still on its bill, holds it until that payment is reversed, which takes the bill too. The row's `released_at` is filled when the purchase is canceled, and the unique index allows one row without it per note. A server older than this table cancels without filling it, and the reversal of a payment doesn't touch the purchase. So the question always reads the purchase's status and its bill too, and the register first releases the rows of the purchases of that note that no longer hold it, in the same transaction.

A purchase linked by hand is found by `fiscal`'s link. It also stops a second one, and frees the note when it is canceled.

## D4. One lock per note

The register takes the locks of its months and then `nfe-title:<note>`, the lock that the note's link and the bill made from it already take. With it in hand, it reads the note again and refuses one that is already used. Two purchases, a purchase and a bill, or a purchase and a link, asked for at the same moment, wait for each other, and the second is told why. The note is read through connections of their own: a request that held one connection while waiting for another from the same pool could stop the server.

The bill made from a note keeps its order, the note and then the months. The two orders only meet with a third person closing that month at the same instant; the database then ends one of the requests with 409 `contention`, as it already can between that bill and the note's link.

## Consequences

- **An older server** reads, undoes and deletes purchases as if the table didn't exist: a purchase it cancels frees its note by the status, and the row goes with the purchase (`ON DELETE CASCADE`). It ignores `fiscal_invoice_id`, so a purchase saved there from a tab left open names no note and is linked by hand. No code is needed to go back.
- Removing the note is never refused and changes nothing in the purchase: `fiscal_note` becomes `null`, and the export keeps the number.
- The company's purge deletes the rows, and `compras.csv` has the note's number.
- A purchase that existed before this names no note: nothing is filled backwards.
