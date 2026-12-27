# ADR 0057: A purchase's moment

**Status:** proposed (2026-12-27), with slices 1 to 3 of the backend. Slices 1 and 2 reviewed; the clock's tolerance and slice 3 not yet.
**Backlog:** #96. **Spec:** [backdated-purchase-moment](../product/features/backdated-purchase-moment.md). **Related:** [finance, Registering a purchase](../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), [BoardPrice](../../backend/crates/finance/docs/board-price-and-settings.md), [ADR 0045](0045-period-close.md) (period locks). 0056 is taken by fiscal work not published yet.

## Context

- A purchase has only `purchased_on`, a date. Without a named lousa entry, its price comes from the entry in effect at the end of that date.
- The user decided (2026-11-27, B12) that it takes the date and time it was agreed, and the lousa in effect then.
- `purchased_on` is read by due dates, competence, filters, orders, reports and `PurchaseRegistered`. Production has purchases whose time nobody knows.

## D1. A moment with offset, beside the date

`POST /purchases` takes an optional `purchased_at`, RFC 3339 with an offset (`2026-03-10T11:00:00-03:00`), beside `purchased_on`, which stays required. Without an offset it is 400.

- `purchased_on` stays the source of the day. The entity refuses a moment that is not of that day in Brasília, or is in the future.
- **A clock ahead.** A device's clock may be ahead of the server's. A moment up to 5 minutes ahead (inclusive) is saved as the server's now, `min(moment, now)`; further ahead it is refused, "A data e a hora da compra não podem estar no futuro.". The cut comes before the day's check: at 23:59:50, a device that says 00:00:20 of tomorrow is saved at 23:59:50 of today, and only with today's `purchased_on`; with tomorrow's, "A hora informada não é do dia da compra.". The answer carries the moment saved, which may not be the one sent.
- It is kept to the microsecond, as the database keeps it, so what is compared is what is stored.
- `PATCH /purchases/{id}` does not take it (400, as any unknown field). Pricing later uses the purchase's own.

| Rejected | Why |
|---|---|
| `purchased_at` instead of `purchased_on` | breaks every client, and an old API would refuse the new screen |
| a time alone (`"11:00"`) | loses the seconds, so a lousa posted in the same minute could be missed (AC-14) |
| `purchased_on` worked out from the moment when absent | two shapes for one request, for no client that exists |

## D2. It stays optional, for keys too

No later version makes it required, and no date is set for that. A key that sends only the date keeps today's rule and is saved with an unknown time. Requiring it would break integrations we don't control, to gain only a price the caller can already get by sending the moment. If the user wants it one day, it is a new decision, with notice to who holds a key.

## D3. The price

| Purchase | Lousa without a named entry | A named entry |
|---|---|---|
| with a moment | the one in effect at it, its exact start included | must be that same one, else `board_price_not_in_effect` |
| without | the one in effect at the end of the day, as before | in effect at some moment of the day, as before |

"In effect" is the module's one lookup, `BoardPriceRepository::in_effect_at`: the latest `effective_at` at or before the moment, then the latest id. Two entries of a product never start together: `register` answers 409 `board_price_exists`, and a unique key stands behind it. Register and pricing later share the rule. A priced purchase is never priced again.

## D4. Data

`finance.purchases.purchased_at TIMESTAMPTZ`, nullable, no default, no backfill, no `CHECK`: `NULL` means "time unknown" and is answered as `null`. No row is written by the migration. No `UPDATE` of a purchase names the column, so nothing erases it. The rule "same day in Brasília" lives in the entity's `new`, not in `restore`: a stored row is always readable.

`PurchaseRegistered.occurred_at` stays the start of the day, so the stock's order does not change.

## Compatibility

| Pair | Result |
|---|---|
| Old screen or key, new API | as before; the time is unknown |
| New screen, old API | the field is ignored on register; the screen also sends `purchased_on` and the `board_price_id`, so only the time is lost |
| Retry with an `Idempotency-Key` across the release | the hash is of the body sent, so an old body still matches |

The answers gain one nullable field. The API goes out before the screen.

## Going back to the older version

- **An older `api` that is running** when the migration runs is not disturbed: it names its columns. It reads a purchase with a time, prices it, and leaves the time as it is.
- **An older `api` that starts after it** does not come up: `finance._sqlx_migrations` holds a version its binary does not have. This is true from the migration on, with or without a time saved.

So, as in [easypanel.md](../deploy/easypanel.md), "Voltar para uma versão anterior":

1. **Fix forward (preferred).** Nothing is lost.
2. **The older code with this one migration's two files added.** It starts and the times stay. While it runs, a new purchase has no time, and one waiting for its price takes the lousa of the end of its day. List those first, and price them by naming the entry:

   ```sql
   SELECT id, company_id, purchased_at FROM finance.purchases
   WHERE status = 'pending' AND purchased_at IS NOT NULL;
   ```

3. **Restore the dump from before the migration, with the older commit.** Everything saved since is lost.

The down file drops the column and every time in it: development only.

**Release notes.** The delivery log (`docs/delivery/log/`) must mark this release **"só para a frente"**: once the migration ran, the previous `api` does not start. The way back is 1 to 3 above, not a Deploy of the old commit.

## Consequences

- A device whose clock is **behind** is not detected: its "now" takes the lousa of that earlier moment, with no error. Slice 4 handles it on the screen.
- The assistant's preview says the moment, or that there is none. With no time it says neither when the body names a lousa entry or a fixed-price contract, because that gives the price, not the end of the day; nor when the contract can't be read.
- Until slice 4, today's "Definir preço" may name an entry of the day that is not the one of the moment, and gets `board_price_not_in_effect`. It happens only to a purchase a key or the assistant registered with a moment and without a price.
- An older entry posted late changes no priced purchase, but it does change the price of a purchase still waiting for one.
- The month lock follows the day, never the time: 23:30 of 31/10 in Brasília is October, though it is November in UTC.
