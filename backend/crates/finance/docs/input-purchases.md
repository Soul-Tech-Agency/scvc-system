# Input purchases

## Input purchases

A purchase of supplies (fuel, fertilizer, seeds, parts...) is registered once, in `finance`, usually from the supplier's nota fiscal: the supplier, the items with their quantities and total costs, and how it is paid.

- In one transaction, `register` saves the `InputPurchase`, its payable to the supplier, and the `InputPurchaseRegistered` event. `inventory` then registers one `Entry` per item, with its cost, in the company's own stock, which updates the item's average cost.
- Without a nota, it is the same, with `invoice_number` empty. When it was already paid, the request says from which account and on which date, and the payable is settled in the same transaction.
- **Freight** (FAZ-27, FAZ-P4, 2026-12-29). A purchase takes an optional freight, which is part of the cost of what was bought. It is either in the supplier's own nota, and then in the same payable, or of a carrier, and then a `Freight` with a payable of its own (see `docs/freights.md`), due on its own date and saved in the same transaction.
  - It is shared among the items by value: `floor(freight × item cost ÷ items' total)`, and the cents left go to the largest item (the first of equal ones), so the shares add up exactly. R$ 1.000 on items of R$ 6.000 and R$ 4.000 is R$ 600 and R$ 400.
  - `InputPurchaseRegistered` carries each item's cost with its share, so the average cost of the stock, and through it the cost of a field, include the freight. The items keep the cost of the nota.
  - It can't change after the register, because the items already entered the stock with it. A value that was missing is a payable linked to the talhão.
  - It is never also an expense of a talhão: neither payable can name a plantio.
  - Undoing the purchase takes the freight out of the stock with the entries, and removes the carrier's freight and reverses its payable ("Estornada"). While that payable has settlements, the stock refuses the undo as it does for the supplier's (`check_undo`, `title_has_settlements`). A payment registered between the stock's reversal and its event keeps the freight and its payable, with `freight_kept` in the audit; the purchase's status and its purchase request follow only the supplier's payable, so the purchase is `Canceled` and the request is free again. What is still open of that freight is in the forecast's `undone` (`docs/cash-forecast.md`).
  - A purchase from before has no freight: its cost doesn't change, and a freight registered on its own is not linked to it.
- **The package of a seed** (#107, AC-43 to AC-45; user, 2026-12-30). Each item keeps the `package_grams` its product had when the purchase was registered, so that the page reads "800 kg (40 embalagens de 20 kg)". The quantity is always what was typed, in grams, and nothing is worked out from the package: not the stock, not the costs. Changing or clearing the product's package later changes no saved purchase. `null` in a product without a package and in every purchase from before.
- With a nota, its XML or PDF can be attached in `fiscal`, linked to the input purchase.
- A purchase typed wrong is undone in `inventory`, by reversing its entries (all at once, and only while the stock still has them). `finance` then cancels it and reverses its payable ("Estornada", never removed). While the payable has settlements the stock refuses the reversal (`title_has_settlements`): to undo a purchase already paid, remove the settlement first. Only a payment registered between the stock's reversal and its event keeps both, with the purchase `Reverted`; the payable is then reversed with its last settlement.
- The payable is described as `Compra de insumos em {dd/mm/aaaa}`, or `Compra de insumos (NF {invoice_number}) em {dd/mm/aaaa}` with a nota.
- A purchase that names a purchase request tells `procurement` when it is registered or canceled (see `docs/purchase-request-expenses.md`).

## Entities

### InputPurchase

A purchase of supplies (see Input purchases).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| supplier_id | `Uuid` | a partner of the company (`PartnerDirectory`) |
| invoice_number | `Option<String>` | the number of the supplier's nota, when there is one |
| purchased_on | `NaiveDate` | not in the future |
| category_id | `Uuid` | an `Expense` category for the payable (e.g., `Combustível`) |
| items | `Vec<InputPurchaseItem>` | at least one: `product_id` (a product of the company outside the `Grain` category, checked with `ProductCatalog`; `DomainError::Rule` with code `product_is_grain`), `quantity` (greater than 0, in the product's smallest unit), and `cost` (the item's total, in cents, greater than or equal to 0); the items' total must be greater than 0; and `package_grams`, what each bag or big bag of a seed weighs, copied from the product by `register` and never sent (see The package of a seed) |
| freight_value | `Option<i64>` | the freight, in cents, greater than 0 (`invalid` on `freight.value`) |
| freight_id | `Option<Uuid>` | the `Freight` of the carrier; `None` when the freight is in the supplier's nota |
| status | `InputPurchaseStatus` | `Registered`, `Canceled`, or `Reverted`; it always has a payable to the supplier of the purchase's total, the items plus the freight of the same nota (a title with this input purchase as origin) |
| purchase_request_id | `Option<Uuid>` | the `procurement` purchase request this purchase is the expense of; set only by `register` (see `docs/purchase-request-expenses.md`) |
| created_at | `DateTime<Utc>` | set in `new` |

### Value objects

- `InputPurchaseStatus`: `Registered`, `Canceled`, or `Reverted`. Stored as `registered` / `canceled` / `reverted`.

## Usecases

### InputPurchase

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `input_purchase:create`, and `freight:create` too when the freight is of a carrier | see InputPurchase and Input purchases; `freight` is optional: `value`, and for a carrier `carrier_id` with `due_on` (one without the other is `invalid` on `freight.due_on`); the request has either the payable's installments, whose total must equal the purchase's total (`DomainError::Rule` with code `installments_total_mismatch`), or `paid_from` (`account_id`, `settled_on`, and with a card `card_id` and `installments`, `docs/card-bills.md`) for a purchase already paid: then the payable has one installment, due and settled on that date; with an `Idempotency-Key`, the same request again answers the purchase it saved (see Retries of a register) |
| get / list | owner or `input_purchase:read` | filters: `supplier_id`, `product_id`, status, a period by `purchased_on` |
| update / remove / purge | — | not exposed: a purchase typed wrong is reversed in `inventory` (see Input purchases); its payable's installments and category change through title `update` |

## Retries of a register

`POST /input-purchases` takes an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): 200 for the same key and body again, with no other payable, settlement or `InputPurchaseRegistered`, so the stock enters once. The answer has `barter_contract_id` always `null`; a caller with `input_purchase:read` gets the payable's fields as they are now, and one without it gets them `null`. A purchase canceled or reversed since answers `idempotency_record_removed`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `product_is_grain` | 422 | Uma compra de insumos não leva grão: a compra de grão do produtor é registrada em Compras. | input purchase `register` with a `Grain` product |

## Tables

| Table | Description |
|---|---|
| `finance.input_purchases` | input purchases; with `version`; `freight_value` and `freight_id` (unique) are `NULL` in every purchase without a freight |
| `finance.input_purchase_items` | the items of each input purchase; `package_grams` is `NULL` in an item without a package, and has no check |
