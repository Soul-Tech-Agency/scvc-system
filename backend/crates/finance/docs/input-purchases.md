# Input purchases

## Input purchases

A purchase of supplies (fuel, fertilizer, seeds, parts...) is registered once, in `finance`, usually from the supplier's nota fiscal: the supplier, the items with their quantities and total costs, and how it is paid.

- In one transaction, `register` saves the `InputPurchase`, its payable to the supplier, and the `InputPurchaseRegistered` event. `inventory` then registers one `Entry` per item, with its cost, in the company's own stock, which updates the item's average cost.
- Without a nota, it is the same, with `invoice_number` empty. When it was already paid, the request says from which account and on which date, and the payable is settled in the same transaction.
- With a nota, its XML or PDF can be attached in `fiscal`, linked to the input purchase.
- A purchase typed wrong is undone in `inventory`, by reversing its entries (all at once, and only while the stock still has them). `finance` then cancels it and removes its payable; if the payable already has settlements, it keeps both, marked `Reverted`. To undo one already paid, remove the settlement first.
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
| items | `Vec<InputPurchaseItem>` | at least one: `product_id` (a product of the company outside the `Grain` category, checked with `ProductCatalog`; `DomainError::Rule` with code `product_is_grain`), `quantity` (greater than 0, in the product's smallest unit), and `cost` (the item's total, in cents, greater than or equal to 0); the items' total must be greater than 0 |
| status | `InputPurchaseStatus` | `Registered`, `Canceled`, or `Reverted`; it always has a payable to the supplier of the items' total (a title with this input purchase as origin) |
| purchase_request_id | `Option<Uuid>` | the `procurement` purchase request this purchase is the expense of; set only by `register` (see `docs/purchase-request-expenses.md`) |
| created_at | `DateTime<Utc>` | set in `new` |

### Value objects

- `InputPurchaseStatus`: `Registered`, `Canceled`, or `Reverted`. Stored as `registered` / `canceled` / `reverted`.

## Usecases

### InputPurchase

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `input_purchase:create` | see InputPurchase and Input purchases; the request has either the payable's installments, whose total must equal the items' total (`DomainError::Rule` with code `installments_total_mismatch`), or `paid_from` (`account_id`, `settled_on`, and with a card `card_id` and `installments`, `docs/card-bills.md`) for a purchase already paid: then the payable has one installment, due and settled on that date; with an `Idempotency-Key`, the same request again answers the purchase it saved (see Retries of a register) |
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
| `finance.input_purchases` | input purchases; with `version` |
| `finance.input_purchase_items` | the items of each input purchase |
