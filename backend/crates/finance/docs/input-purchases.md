# Input purchases

## Input purchases

A purchase of supplies (fuel, fertilizer, seeds, parts...) is registered once, in `finance`, usually from the supplier's nota fiscal: the supplier, the items with their quantities and total costs, and how it is paid.

- In one transaction, `register` saves the `InputPurchase`, its payable to the supplier, and, unless the goods are still to come, the `InputPurchaseRegistered` event. `inventory` then registers one `Entry` per item, with its cost, in the company's own stock, which updates the item's average cost.
- Without a nota, it is the same, with `invoice_number` empty. When it was already paid, the request says from which account and on which date, and the payable is settled in the same transaction.
- **Freight** (FAZ-27, FAZ-P4, 2026-12-29). A purchase takes an optional freight, which is part of the cost of what was bought. It is either in the supplier's own nota, and then in the same payable, or of a carrier, and then a `Freight` with a payable of its own (see `docs/freights.md`), due on its own date and saved in the same transaction.
  - It is shared among the items by value: `floor(freight × item cost ÷ items' total)`, and the cents left go to the largest item (the first of equal ones), so the shares add up exactly. R$ 1.000 on items of R$ 6.000 and R$ 4.000 is R$ 600 and R$ 400.
  - `InputPurchaseRegistered` carries each item's cost with its share, so the average cost of the stock, and through it the cost of a field, include the freight. The items keep the cost of the nota.
  - It can't change after the register, because the items already entered the stock with it. A value that was missing is a payable linked to the talhão.
  - It is never also an expense of a talhão: neither payable can name a plantio.
  - Undoing the purchase takes the freight out of the stock with the entries, and removes the carrier's freight and reverses its payable ("Estornada"). While that payable has settlements, the stock refuses the undo as it does for the supplier's (`check_undo`, `title_has_settlements`). A payment registered between the stock's reversal and its event keeps the freight and its payable, with `freight_kept` in the audit; the purchase's status and its purchase request follow only the supplier's payable, so the purchase is `Canceled` and the request is free again. What is still open of that freight is in the forecast's `undone` (`docs/cash-forecast.md`).
  - A purchase from before has no freight: its cost doesn't change, and a freight registered on its own is not linked to it.
- **The package of a seed** (#107, AC-43 to AC-45; user, 2026-12-30). Each item keeps the `package_grams` its product had when the purchase was registered, so that the page reads "800 kg (40 embalagens de 20 kg)". The quantity is always what was typed, in grams, and nothing is worked out from the package: not the stock, not the costs. Changing or clearing the product's package later changes no saved purchase. `null` in a product without a package and in every purchase from before.
- **What is still to come** (#107, part 1a). A purchase with `awaits_delivery` enters the stock at each receipt, and one without it entered whole at its register.
  - **The register asks** (`awaits_delivery`: `true` for "Ainda não chegou"; absent, `null` or `false` for "Já chegou"). With `true`, the payables, the payment, the freight, the purchase request, and the closed month are the same, and only `InputPurchaseRegistered` isn't sent. The register's answer has `awaits_delivery: true` only when the purchase waits.
  - `INPUT_RECEIPT_ACTIVE` is off, so `true` is refused (`input_receipt_unavailable`) before anything is saved. `GET /finance/settings` tells the screens in `input_receipts_active`, because a server from before the field ignores it and puts the goods in the stock.
  - **Receiving** (`receive`, part 5b): what came of some or all items, on `received_on`, which may be before the purchase and never after today. No bill changes. It saves the receipt, a new version of the purchase, and `InputPurchaseRegistered` with the receipt's id, so `inventory` enters each item on that day with its cost.
    - The cost of what came of an item, up to what is missing of it: all the `missing_cost` when it completes the item; else the smaller of `floor(stock_cost × part ÷ bought)` and `missing_cost`. No cent is lost or repeated.
    - More than what is missing is the excess: it enters in the same entry at no cost, and needs `excess_reason`, which is dropped when nothing passes. One item never makes up for another.
    - An item whose rest was closed isn't received until it is reopened (`input_item_closed`).
    - Only the month of `received_on` is looked at, not the purchase's. A product removed since the purchase is received; one deleted for good is 404 and nothing is saved.
    - Undoing a receipt never changes the cost of another. Known limit: 10 bought and received, 2 more received at no cost, and the 10 undone: 10 are still missing, with 2 in the stock at no cost. The way out is undoing the excess too and receiving again.
  - **Closing what won't come** (`close_rest`, part 6): of each item chosen, all that is missing, with its `missing_cost`, and one reason. No stock, no bill, and no month is touched, so a closed month refuses neither it nor the reopening, and the product isn't looked at. An item may be closed again when a receipt undone later leaves something missing of it.
  - **Reopening** (`reopen_rest`) gives back what the closing took, quantity and cost; the closing stays, with who, when, and why it was reopened.
  - Of each item (`line`, from 1), from the receipts not undone and the closings not reopened: `received_quantity` (the excess included), `excess_quantity`, `closed_quantity`, `missing_quantity` = bought − (received − excess) − closed, and `missing_cost` = its `stock_cost` − what the receipts and the closings took. Two items of the same product are counted apart. A purchase that entered at its register received the whole quantity and lacks nothing.
  - `delivery` of the whole: `awaiting` (something missing, nothing received), `partial` (something missing, something received), `received`, `received_with_difference` (nothing missing, with an excess or a closing), or `not_received` (all closed); `null`, with nothing missing, when the purchase is canceled, reversed, or undone.
  - `Delivered::of` counts it; the filter `pending_delivery` says the same in SQL (`is_delivery_pending!`).
  - `get` and `list` ask for receipts and closings only when a purchase of the answer has `awaits_delivery`. The undone receipts and the reopened closings are listed and not counted.
  - Who received, closed, undid, or reopened, and the texts typed, are for a person who opens the purchase: an integration key and the assistant get `null`, and so does the register's retry of who can't open it.
  - An item says `product_removed` when its product was removed since; the name still comes. Deleted for good, it is `true` with no name.
  - **Who only receives** (`input_receipt:create` without `input_purchase:read`; until the user answers Q3 of the spec) opens the list and the purchase only while `INPUT_RECEIPT_ACTIVE` is on (off, both ask for `input_purchase:read`), with no price: `total`, `freight_value`, `freight_id`, `barter_contract_id`, `category_id`, `category_name`, `purchase_request_id`, `purchase_request_number`, every `title_*`, and each `cost`, `stock_cost`, and `missing_cost` are empty (`title_offset_only` `false`, `title_encontro_amount` 0), and the payable isn't read. A new field with money goes in `InputPurchaseData::without_values`; a test refuses any other number.
- With a nota, its XML or PDF can be attached in `fiscal`, linked to the input purchase.
- A purchase typed wrong is undone in `inventory`, by reversing its entries (all at once, and only while the stock still has them). `finance` then cancels it and reverses its payable ("Estornada", never removed). While the payable has settlements the stock refuses the reversal (`title_has_settlements`): to undo a purchase already paid, remove the settlement first. Only a payment registered between the stock's reversal and its event keeps both, with the purchase `Reverted`; the payable is then reversed with its last settlement.
- **Undoing** (#107, parts 3a and 3b). The stock asks `check_undo` before it moves anything, and `hold_undo` records the answer in the stock's own transaction, so the goods and the record go back together or not at all.
  - **The whole purchase** is refused, in this order: a closed month, the purchase's or a live receipt's (`period_closed`); a live receipt whose goods haven't entered the stock (409 `input_purchase_awaiting_stock`); a payment on its bill or on its carrier's (`title_has_settlements`). Then the purchase and its receipts keep who and when, and the purchase the reason; the event cancels it and reverses its bills, dated `purchased_on`, or the first open month after it.
  - **One receipt** asks nothing about money nor about the purchase's own month: the bill and its payment stay, the receipt keeps who, when and why, and its goods are missing again.
  - The reason takes 10,000 characters with line breaks (`invalid` on `reason`). The undo of the whole still goes without one, because the screens of before the receipts send none; the stock asks for it when the request says which of the two it is.
  - **A purchase nothing came of** has no entry to reverse, so it is undone here, by `POST /input-purchases/{id}/undo`, with the refusals of the whole and the same result, except that its bills are reversed on the day of the undo. The reason is required ("Informe o motivo do estorno."). One that entered the stock at its register, or with a live receipt, answers `input_purchase_awaiting_stock` and is undone by one of its entries.
  - **A receipt the stock refuses** (`InputReceiptRejected`, for example a product deleted for good on the way) is undone by the system, with "O estoque não pôde dar entrada neste recebimento." and the stock's code in the audit (`finance.input_receipt.reject`): its goods are missing again. One already undone changes nothing.
  - The purchase's `version` goes up with each of them, so a receipt or another undo that read it before conflicts.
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
| awaits_delivery | `bool` | `false` in `new`: the goods entered at the register; `true` after `wait_for_delivery` (see What is still to come) |
| undone | `Option<InputUndo>` | when, who (`None` for an integration key), and why the purchase was undone here; `is_undone` looks only at `status` |
| purchase_request_id | `Option<Uuid>` | the `procurement` purchase request this purchase is the expense of; set only by `register` (see `docs/purchase-request-expenses.md`) |
| created_at | `DateTime<Utc>` | set in `new` |

### Deliveries

`InputReceipt` (`received_on`, `received_by`, `created_at`, `excess_reason`, its items with `line`, `quantity`, `excess`, and `cost`, and `undone`) and `InputPurchaseClosing` (`line`, `quantity`, `cost`, `reason`, `closed_by`, `closed_at`, and `reopened`), read together as `Deliveries`.

### Value objects

- `InputPurchaseStatus`: `Registered`, `Canceled`, or `Reverted`. Stored as `registered` / `canceled` / `reverted`.

## Usecases

### InputPurchase

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `input_purchase:create`, and `freight:create` too when the freight is of a carrier | see InputPurchase and Input purchases; `freight` is optional: `value`, and for a carrier `carrier_id` with `due_on` (one without the other is `invalid` on `freight.due_on`); the request has either the payable's installments, whose total must equal the purchase's total (`DomainError::Rule` with code `installments_total_mismatch`), or `paid_from` (`account_id`, `settled_on`, and with a card `card_id` and `installments`, `docs/card-bills.md`) for a purchase already paid: then the payable has one installment, due and settled on that date; with an `Idempotency-Key`, the same request again answers the purchase it saved (see Retries of a register) |
| get / list | owner or `input_purchase:read`; or, while `INPUT_RECEIPT_ACTIVE`, `input_receipt:create`, without the values (see What is still to come) | filters: `supplier_id`, `product_id`, status, a period by `purchased_on`, `pending_delivery` (`true`: only with something still to come; `false`: only without), and `in_barter`, refused without `input_purchase:read` |
| receive | owner or `input_receipt:create`, a person on the screen: no integration key, no assistant | `{ version, received_on, excess_reason, items: [{ line, quantity }] }`; see What is still to come; with an `Idempotency-Key`, the same request again answers the purchase as it is now, or `idempotency_record_removed` when that receipt was undone; answers the purchase as `get` |
| close_rest | as `receive` | `{ version, lines, reason }`; see Closing what won't come; answers the purchase as `get` |
| reopen_rest | as `receive` | `{ version, reason }` on one closing of the purchase; one already reopened is `conflict` |
| undo | owner or `movement:create` with `input_purchase:read`, integration keys included; no assistant | `{ version, reason }`; only a purchase nothing came of (see Undoing); answers the purchase as `get` |
| reject_receipt (subscriber) | `System` | see Undoing |
| update / remove / purge | — | not exposed: a purchase typed wrong is reversed in `inventory`, or undone here when nothing came of it (see Input purchases); its payable's installments and category change through title `update` |

## A purchase opened from a received note

`fiscal_invoice_id` on `POST /input-purchases` names the supplier's note the person started from (#184, AC-6, AC-9 to AC-11 and AC-13 to AC-15 of `docs/product/features/note-to-stock-and-contracts.md`), on a farm and at a grain merchant, also for goods still to come. It works as one of grain does (`docs/purchases-sales-withdrawals.md`, A purchase opened from a received note); what is its own:

- It needs `invoice:read` besides `input_purchase:create`. The person gives every value; nothing compares them, nor the supplier, with the note's. The assistant never opens one: 403.
- **One purchase per note, of grain or of supplies.** It holds its note until it is `canceled`; one left `reverted` holds it while it has its bill, which goes when its last payment is reversed. One linked to the note by hand counts the same. Two purchases, or a purchase and a bill, of the same note wait for each other under the note's lock.
- **Something already registered** with this supplier, for the note's total or this purchase's, up to 30 days before or after the note: 409 `possible_duplicate_title`, each in `error.registered`, and nothing is saved until `confirm_duplicate: true`. It is the comparison of `docs/titles-from-fiscal-notes.md` (What the draft warns about), and comes after every refusal of the note. A purchase typed without a note isn't asked.
- **The note of the whole value of a sale for future delivery** asks the same question, with its own text, when the note of a trip that names it is in a purchase in force, of grain or of supplies (AC-14): that purchase comes first in `error.registered`, its `id`, `label` and `amount` only for who reads its kind, and once, even when it also has the note's amount. Each item's `reason` tells it (`sale_trip`) from a record with the same amount (`same_amount`): a note is never linked to the purchase of its trip. `fiscal` says which notes name it (`refuse_supplies`), and the draft shows them; a trip that names no note can't be known. When the file storage is down, or those notes can't all be read in 10 s, the register is refused with 502 `gateway_error`, whose text asks to try again: it never saves without the question.
- **A sale and its trip at once.** Each register takes the lock of the sale's note, by its access key, which works before that note is in the system. Under it, the trip asks `refuse_bought` and the sale looks for the trips' purchases again. The order is always the months, the note, the scale ticket's question, then the sale's notes by key: who holds the last waits for none of the others, except a month the note took after it was first read. A trip linked by hand to a purchase at that instant isn't under that lock.
- **Refused by `fiscal`**, with its own codes and texts (`FiscalNoteReader::refuse_supplies`): a note tied to a scale ticket (`invoice_has_ticket`), and one trip of a sale whose note is already in a purchase (`invoice_sale_has_purchase`). The ticket is asked again under the note's lock (`refuse_tied`), which whoever ties one waits for: of a tie and a register at once, the second is refused.
- `InputPurchaseOpenedFromNote` names the note, for `fiscal` to link it. It moves no stock: `inventory` only hears `InputPurchaseRegistered`.
- `fiscal_note` (`invoice_id`, `number`) is in the answers of `POST /input-purchases` and `GET /input-purchases/{id}`: `null` without `invoice:read`, for who only receives supplies, and once the note was removed. The audit keeps the id and the number, and `compras_de_insumos.csv` ends with "Número da nota de origem".

## Retries of a register

`POST /input-purchases` takes an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): 200 for the same key and body again, with no other payable, settlement or `InputPurchaseRegistered`, so the stock enters once. The answer has `barter_contract_id` always `null`; a caller with `input_purchase:read` gets the payable's fields as they are now, and one without it gets them `null`. A purchase canceled or reversed since answers `idempotency_record_removed`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `input_purchase_awaiting_stock` | 409 | O estoque ainda não deu entrada no recebimento de {dd/mm/aaaa}. / O estoque ainda não deu entrada nesta compra. Tente de novo em instantes; se continuar assim, fale com o suporte. | the undo of the whole with a live receipt the stock hasn't entered; `undo` of a purchase that entered at its register |
| `input_item_closed` | 422 | O que faltava deste item foi encerrado em {dd/mm/aaaa}. Se ele chegou, reabra antes, para entrar com o custo. | `receive` an item whose rest was closed |
| `input_purchase_not_waiting` | 422 | Esta compra foi estornada. / Esta compra entrou no estoque quando foi registrada. | `undo`, `receive`, `close_rest`, or `reopen_rest` of a purchase already undone; the last three of one that entered at its register |
| `invoice_has_purchase` | 422 | Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra. | `register` from a note that a purchase holds: `error.input_purchase_id` (of supplies) only for who has `input_purchase:read`, `error.purchase_id` (of grain) only for who has `purchase:read`. The other refusals of a note are in `docs/purchases-sales-withdrawals.md`, Errors |
| `possible_duplicate_title` | 409 | Este parceiro já tem um registro com este valor, perto da data da nota. Confira antes de salvar. / Esta é a nota da venda inteira, e uma entrega dela já está em uma compra. Se você registrar a venda inteira, o valor dessa entrega entra duas vezes. Confira antes de salvar. | `register` from a note without `confirm_duplicate` |
| `input_receipt_unavailable` | 422 | Ainda não é possível registrar uma compra que não chegou. | `register` with `awaits_delivery: true` while `INPUT_RECEIPT_ACTIVE` is off |
| `product_is_grain` | 422 | Uma compra de insumos não leva grão: a compra de grão do produtor é registrada em Compras. | input purchase `register` with a `Grain` product |

## Tables

| Table | Description |
|---|---|
| `finance.input_purchases` | input purchases; with `version`; `freight_value` and `freight_id` (unique) are `NULL` in every purchase without a freight; `awaits_delivery` (`false` in every purchase from before), `undone_at`, `undone_by`, `undo_reason` |
| `finance.input_purchase_items` | the items of each input purchase; `package_grams` is `NULL` in an item without a package, and has no check |
| `finance.input_receipts` | what came of a purchase, one row per receipt (migration `20270318100000`, as the next two); an undone one stays |
| `finance.input_receipt_items` | the items of each receipt, by the purchase's `line`; `excess` is between 0 and `quantity` |
| `finance.input_purchase_closings` | what of a line will not come; when, who, and why it was reopened go together. Two may be in force on one line |
| `finance.input_purchase_fiscal_notes` | the received note a purchase was opened from (migration `20270319100000`): `invoice_id`, `number`, and `released_at`, filled when the purchase is `canceled`. One row per purchase, and one not released per note (`input_purchase_fiscal_notes_invoice_key`); it goes with its purchase and with the company's purge |

The three of receipts are erased with their purchase (`ON DELETE CASCADE`), and the company's purge deletes them before it. A forgotten supplier's purchases lose every reason typed in them (`docs/integration.md`, Events). The migration rewrites no row: its `ALTER` of `finance.input_purchases` and the foreign keys to it and to `finance.input_purchase_items` take a short lock on both, and with `lock_timeout` 5 s it fails instead of waiting.
