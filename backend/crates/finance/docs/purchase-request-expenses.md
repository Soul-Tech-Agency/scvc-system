# The expense of a purchase request

A purchase request lives in `procurement` (`crates/procurement/CLAUDE.md`): someone asks for an item, stores are quoted, and one is bought. Its expense is recorded here, naming the request, as an input purchase (the items enter the stock) or as a manual payable (nothing enters it), so `procurement` shows what was paid and takes the request out of "Falta lançar".

## Linking

- `InputPurchase.purchase_request_id` and `Title.purchase_request_id`: `Option<Uuid>`, set only by `register`; `update` doesn't take it (an unknown field answers 400 `bad_request`). On a title, only a manual payable takes it (`invalid` on `purchase_request_id`: "Só uma conta a pagar lançada à mão pode ser a despesa de um pedido de compra.").
- **Either kind, for any request:** both are valid for a stock product, so nothing checks the kind against the request. Gasoline put into the farm's tank is an input purchase (it enters the stock); gasoline put straight into a car is a plain payable. The screen suggests the input purchase when the request names a stock product (`product_id`), and the payable otherwise; the clerk may switch.
- The request is checked with `PurchaseRequestDirectory`: it exists in the company (404 `not_found`) and is bought (`purchase_request_not_bought`).
- **The version the clerk saw:** `purchase_request_version`, optional, is compared with the request's `version` right after the check that it is bought; another one is refused (`purchase_request_changed`), so a purchase undone and redone at another value is never recorded with the old one. Any change of the request moves its version, also one that does not touch the purchase: the screen rereads it and lets the clerk go on. Without the field nothing is compared, as before, and it is ignored without `purchase_request_id`. It is not stored.
- **With `Idempotency-Key`** (when the registers take it): the comparison stays inside the write, after the lookup of the key, as every other check. The same key and body answer what was saved, never `purchase_request_changed`, although the saved expense itself moved the request's version. The version is part of the body: a reread one with the same key is another body, refused with `idempotency_key_reused`; with a new key, `purchase_request_has_expense` refuses it.
- **Release order:** the server before the screens. An older server answers 400 `bad_request` to the new field, and an older screen doesn't send it.
- **One expense per request:** no input purchase `Registered` or `Reverted`, and no title not removed, may already name it (`purchase_request_has_expense`). The check runs in the register's transaction, under a lock per company and request (see Concurrency in `docs/integration.md`).
- **The same register sent again** with its `Idempotency-Key` answers the expense the first one saved, never `purchase_request_has_expense`, and tells `procurement` nothing more (`crates/shared_kernel/docs/register-retries.md`). Another key for the same request is refused.
- **Never the payroll:** a payroll category (`is_payroll`) is refused by both registers when they name a request (`invalid` on `purchase_request_id`), and by a title's `update` when the title, or the input purchase that generated it, names one (`invalid` on `category_id`): "Uma conta da folha de pagamento não pode ser a despesa de um pedido de compra." Marking a category as payroll later doesn't look at the expenses already in it.
- Nothing else changes: the input purchase's payable and description, and the title's rules, are the same as without a request. The screen fills the form from the request (the description `Pedido {número}: {quantidade} {unidade} {item}` on a payable, the value bought, which is the quote's total with its freight or, for a purchase without a quote, the value typed, the purchase date, and the supplier's search with the store's name); the clerk picks the supplier, the category, and the installments or the account, and types an input purchase's quantity in the product's unit.

## The event

A register stamps the event's `occurred_at` after the lock and the check, so a register that crosses the removal of the request's earlier expense is told after it.

`PurchaseRequestExpenseChanged` is published in the transaction of the change, with `origin` `input_purchase` or `title` and the record's id:

| When | `recorded` | `amount` |
|---|---|---|
| an input purchase naming a request is registered | `true` | the items' total |
| that input purchase is canceled (its entries reversed before its payable had a settlement) | `false` | the items' total |
| a manual payable naming a request is registered | `true` | its total |
| that payable's `update` changes its total | `true` | the new total |
| that payable is removed, or purged while not removed | `false` | its total |

An input purchase reverted (its payable already had a settlement) publishes nothing: it stays the request's expense, as its payable stays, so it still holds the request and no other expense may name it.

The request is checked before the transaction, so an `undo_buy`, or another change of the request, in `procurement` may commit between the check and the register: the expense stays recorded on a request no longer bought, as `crates/procurement/docs/choosing-and-buying.md` keeps it whatever the status.

## Routes

- `POST /input-purchases` and `POST /titles` take the optional `purchase_request_id` and `purchase_request_version`.
- An input purchase and a title carry `purchase_request_id` and `purchase_request_number` (the text `012/2026`, from `PurchaseRequestDirectory`), `null` when they name none or `procurement` no longer finds it or can't be read. A list asks for all its numbers at once.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `purchase_request_not_bought` | 422 | O pedido {número} ainda não foi comprado. | input purchase or title `register` naming a request not in the status `bought` |
| `purchase_request_changed` | 422 | Atualize o pedido e tente de novo. | input purchase or title `register` whose `purchase_request_version` is not the request's |
| `purchase_request_has_expense` | 422 | O pedido {número} já tem despesa lançada. | input purchase or title `register` naming a request another live expense already names |

## Tables

| Table | Description |
|---|---|
| `finance.input_purchases`, `finance.titles` | a nullable `purchase_request_id` (`UUID`, no foreign key: the request is another module's), each with a unique index on `(company_id, purchase_request_id)` over the live expenses: `input_purchases_purchase_request_key`, where it is set and the status is `registered` or `reverted`, and `titles_purchase_request_key`, where it is set and `deleted_at` is `NULL`; added by a migration, and the existing rows keep `NULL` |
