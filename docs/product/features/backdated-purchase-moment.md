# A backdated purchase takes the lousa of its moment (backlog #96)

**Status:** built in code, not verified · **Track:** Full (money, migration) · **Modules:** `finance`, `mcp`, frontend (`/comercial/compras`) · **Company kinds:** `GrainMerchant` · **Rules:** [finance, Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), [BoardPrice](../../../backend/crates/finance/docs/board-price-and-settings.md) · **Before:** [lousa-suggested-price](lousa-suggested-price.md) (#97)

**Changed by the user (2026-12-29):** the price takes the last lousa posted or a typed price, whatever the purchase's moment. The moment is still asked and saved. Where this spec says the lousa of the moment or of the end of the day chooses the price (AC-1 to AC-3, AC-7, AC-13, AC-17, the help "Vale a lousa deste horário.", "Sem hora: vale a lousa do fim do dia."), the current rule is in [Free purchase price](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md).

## Problem

The lousa changes during the day. Whoever registers on Thursday the purchase agreed on Tuesday at 11:00 gets the lousa of the **end** of Tuesday, unless they notice and choose another one. Decided by the user (2026-11-27, B12): the purchase takes its business moment, date and time, and the lousa in effect then.

## What happens today

Paths under `backend/crates/finance/src/` and `frontend/src/features/finance/`.

| Where | Today |
|---|---|
| `enterprise/entities/purchase.rs` | only `purchased_on` (a date); a future date is refused, "A data da compra não pode estar no futuro." |
| Table `finance.purchases` (`migrations/20261015200000_create_finance_tables.up.sql`) | `purchased_on DATE NOT NULL`; no time anywhere |
| `application/usecases/commercial.rs`, `choose_board_price` | without a named entry, the lousa in effect at the **end** of the date; a named one must have been in effect at some moment of the date (`board_price_not_in_effect`); none: `board_price_missing` |
| `application/usecases/purchase/register.rs`, `update.rs` | both price through it; `update` prices only a `Pending` purchase |
| `infra/http/purchase.rs` | `RegisterPurchaseBody` ignores unknown fields; `UpdatePurchaseBody` refuses them (400) |
| `components/purchase-form.tsx`, `board-price-select.tsx` | "Data da compra" only; with several entries in the day, the person picks one ("Se o preço foi combinado em outro horário do dia, escolha a lousa daquele horário.") |
| `components/purchase-price-dialog.tsx` | "Definir preço" on a purchase without a price, the same choice |

## User stories

- As a grain buyer, I want to say when the purchase was agreed, so that its price comes from the lousa of that hour and not of the end of the day.
- As the owner, I want to see the date and the time of each purchase, so that I can check its price against the lousa.

## Acceptance criteria

Example: Soja, 10/03/2026, lousa R$ 120,00 from 08:00 and R$ 121,50 from 14:00; adicional R$ 1,00. All times are Brasília's.

Backend:

- **AC-1** Given the example, when a spot purchase is registered on 12/03 with the moment 10/03 11:00, then the price is R$ 121,00 per saca; with 10/03 14:00 (the exact start) or later, R$ 122,50.
- **AC-2** Given a contract a fixar with adicional R$ 1,00, then the same moments give the same prices.
- **AC-3** Given a moment before the day's first entry, then the entry still in effect from an earlier day is used; with none, 422 `board_price_missing` and nothing is saved.
- **AC-4** Given a moment and a named lousa entry that isn't the one in effect at it, then 422 `board_price_not_in_effect` and nothing is saved.
- **AC-5** Given a moment more than 5 minutes ahead of the server (up to that, a device's clock, it is saved as the server's now; ADR 0057), then 422 `invalid`, "A data e a hora da compra não podem estar no futuro."; given a time that isn't of `purchased_on` in Brasília (23:30 of 10/03 is still 10/03), "A hora informada não é do dia da compra.".
- **AC-6** Given a request **without** the moment (an old screen, a key), then it behaves exactly as today, and the time is saved as unknown.
- **AC-7** Given a purchase registered without a price but with its moment, when its price is defined days later, then it takes the lousa of the purchase's moment. One without a moment (registered before) follows today's rule.
- **AC-8** Given a purchase already priced, when an entry is posted later with an earlier start, then its price doesn't change.
- **AC-9** Given purchases registered before the release, then `get`, `list`, the titles, the reports, and the contract's figures answer what they answered; the time is `null`, never 00:00.
- **AC-10** `purchased_on` stays the day of the moment: due dates, competence, filters, orders, and the period lock keep using it.
- **AC-11** The audit and the export carry the moment; in the CSV "Hora da compra" is empty when unknown.

Assistant and integration keys:

- **AC-12** The moment is optional for both. The assistant's preview shows "Compra feita em 10/03/2026 às 11:00", or, without a time, "Sem hora: vale a lousa do fim do dia." (not when a named lousa entry or a fixed-price contract gives the price). No new permission.

Frontend:

- **AC-13** Given the purchase form, then "Data da compra" and "Hora da compra" start with now; changing either updates "Lousa usada", the price, and the "Resumo". The choice among the day's entries goes away: the time decides.
- **AC-14** Given date and time untouched, then the moment sent is the exact current one, so a lousa posted seconds ago is used.
- **AC-15** Given no lousa at the moment, then the warning and "Lançar lousa" appear as today; given `board_price_not_in_effect`, the list is read again and the price updated before a new try.
- **AC-16** The purchase page shows "10/03/2026 às 11:00"; an old purchase shows only the date.
- **AC-17** "Definir preço" shows the purchase's moment and its lousa; for a purchase without a time, it keeps today's choice among the entries.

## Texts (pt-BR)

| Where | Text |
|---|---|
| Field | "Hora da compra" · help: "Vale a lousa deste horário." |
| Empty time | "Informe a hora da compra." |
| A named lousa entry not in effect at the moment (AC-4) | "Essa lousa não estava em vigor nesse horário para este produto." |
| Lousa line | "Lousa usada: R$ 120,00 · em vigor às 11:00 de 10/03/2026" |

## Data model (for the Architect)

- `finance.purchases.purchased_at TIMESTAMPTZ NULL`. Additive, no default, **no backfill**: `NULL` means "time unknown".
- `purchased_on` stays `NOT NULL` and is the source of the day. The rule "same day in Brasília" lives in the entity.
- `PurchaseRegistered.occurred_at` (the stock's moment) stays the start of the day; changing it would reorder the stock and isn't asked.
- To settle: the request's shape (a moment with offset beside `purchased_on` is the proposal), and whether a later version makes it required for keys.

## Compatibility

| Pair | Result |
|---|---|
| Old screen, new API | AC-6: as today |
| New screen, old API, register | `purchased_at` is ignored; the screen must also send `purchased_on` and the moment's `board_price_id`, so **the price is right and only the time is lost** |
| New screen, old API, "Definir preço" | the screen must not send the moment in `update` (400); it is already on the purchase |

Release the API first, then the screen.

## Slices

| # | What | Files | Needs | Can run beside |
|---|---|---|---|---|
| 1 | Migration, the entity's field and its checks, repository, `purchase_json` (AC-5, AC-9 to AC-11's audit). Not in the API yet | `finance`: new migration, `purchase.rs`, `purchase_repository.rs`, `unit_of_work.rs`, `usecases/purchase/mod.rs` | the Architect | the designer |
| 2 | Pricing by the moment, the API's field and answers, the CSV column (AC-1 to AC-8, AC-11) | `finance`: `commercial.rs`, `purchase/register.rs`, `purchase/update.rs`, `infra/http/purchase.rs`, `infra/database/export/mod.rs` | 1 | the designer |
| 3 | Preview line; integration: `openapi.json`, `schema.ts` (AC-12) | `backend/mcp/src/enrichers.rs` and tests | 2 | #113 |
| 4 | Form and "Definir preço" (AC-13 to AC-15, AC-17); reuse `components/shared/time-input.tsx` and `lib/moment.ts` | `purchase-form.tsx`, `purchase-price-fields.tsx`, `purchase-price-dialog.tsx`, `board-price-select.tsx`, `schemas/purchase-schema.ts` | 3, the designer | 5; #97's first backend slices |
| 5 | Purchase page, audit label (AC-16) | `purchase-page.tsx`, `features/audit/lib/audit-labels.ts` | 3 | 4 |

`finance` has one owner at a time: slices 1 and 2 don't run beside #97's or #113's backend slices.

## Existing production data

One nullable column; no row is written. No past price, title, or withholding is recomputed.

## Out of scope

- Correcting the date or time of a registered purchase.
- The moment of sales, withdrawals, and input purchases; the sale contracts' fixações (their price is typed).

## Open questions

None for the user.
