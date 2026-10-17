# procurement: requests and quotes

## Entities

### PurchaseRequest

One item or service someone needs. Aggregate: loaded and saved with its quotes, choice, approval, purchase, cancellation, and expense, with a `version` (see Concurrency in `docs/integration.md`).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| number | `RequestNumber` | given on `register`: the company's next `sequence` in the year of the registration in Brasília time (`year`), starting at 1 each year, assigned in the transaction that saves the request, after taking the lock per company and year (never before it, see Concurrency in `docs/integration.md`); never changes, never reused (see RequestNumber) |
| requested_on | `NaiveDate` | defaults to today (Brasília); not in the future (`invalid`: "A data do pedido não pode ser futura.") |
| item | `String` | required ("Informe o item ou o serviço."): what is needed, a product or a service ("Cimento CP-II 50 kg", "Solda do eixo da carreta") |
| product_id | `Option<Uuid>` | the stock product the item is, when it is one: a product of the company outside the `Grain` category, checked with `ProductCatalog` (`DomainError::Rule` with code `product_is_grain`); its expense is suggested as an input purchase, but may be a plain payable (see `crates/finance/docs/purchase-request-expenses.md`). The screen fills `item` with the product's name, which the user may change |
| quantity | `Decimal` | greater than 0 ("Informe uma quantidade maior que zero."), up to 3 decimal places ("Use no máximo 3 casas decimais."), and below 1 trillion ("A quantidade deve ser menor que 1 trilhão."), a technical guard that fits `NUMERIC(15,3)`; the implementation may lower it (the final limit is to be confirmed); an update that would make a quote's total invalid is refused (see Quote) |
| unit | `PurchaseUnit` | required |
| requested_by | `String` | required ("Informe quem pediu."): who asked, typed; the screen fills it with the logged member's name |
| notes | `Option<String>` | |
| status | `PurchaseRequestStatus` | see Statuses in `CLAUDE.md` and The lifecycle in `docs/choosing-and-buying.md`; `Waiting` on `register` |
| quotes | `Vec<Quote>` | any number, none required: a request without quotes is bought with the store and the value typed (see Choosing the store in `docs/choosing-and-buying.md`) |
| choice | `Option<Choice>` | see `docs/choosing-and-buying.md` |
| approval | `Option<Approval>` | see `docs/choosing-and-buying.md` |
| bought | `Option<Bought>` | see `docs/choosing-and-buying.md` |
| cancellation | `Option<Cancellation>` | see `docs/choosing-and-buying.md` |
| expense | `Option<ExpenseLink>` | see The expense in `docs/choosing-and-buying.md` |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |

`lowest_total()` is the lowest total among its quotes, `None` without quotes (then nothing is "Menor preço"). The request has no `deleted_at`: it is never removed.

### Quote

One store's prices for the request. Exists only inside a `PurchaseRequest`.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| store_name | `String` | required ("Informe a loja."); typed, suggested from the company's earlier quotes; two quotes may name the same store |
| product_unit_price | `i64` | cents per unit of the request; greater than or equal to 0 ("O preço não pode ser negativo.") and below R$ 100.000.000,00 ("O preço deve ser menor que R$ 100.000.000,00.") |
| service_unit_price | `i64` | the labor, cents per unit of the request; greater than or equal to 0 and below R$ 100.000.000,00 |
| created_at | `DateTime<Utc>` | set in `new` |

**Invariant:** the two prices aren't both 0 (`invalid` on `product_unit_price`: "Informe o preço do produto ou do serviço.").

**Invariant:** every quote's total fits in cents and is above R$ 0,00. A quote registered or fixed with a total that doesn't fit answers `invalid` on `product_unit_price` ("O total desta cotação passa do limite. Confira a quantidade e os preços."), and one whose total rounds to R$ 0,00 ("O total desta cotação fica em R$ 0,00. Confira a quantidade e os preços."); a change of the request's quantity that would do either to one of its quotes answers `invalid` on `quantity` ("Com essa quantidade, o total de uma cotação passa do limite. Confira a quantidade e os preços." / "Com essa quantidade, o total de uma cotação fica em R$ 0,00. Confira a quantidade e os preços."). A total never saturates.

`total()` is `quantity × (product_unit_price + service_unit_price)` of its request, rounded half up to the cent, computed in `Decimal`; a change of the request's quantity moves it. A quote whose total equals `lowest_total()` is `lowest` ("Menor preço"); a tie marks each one.

Example: 10 Saco; Loja A R$ 38,00 + R$ 5,00 = R$ 430,00; Loja B R$ 41,00 + R$ 0,00 = R$ 410,00 (Menor preço); Loja C R$ 36,50 + R$ 8,00 = R$ 445,00. With quantity `2.5` and R$ 33,33 + R$ 0,00, the total is R$ 83,33 (83,325 rounded half up).

### Value objects

- `RequestNumber`: `year` (`i32`) and `sequence` (`i32`, from 1). Shown as `NNN/AAAA`, the sequence with at least 3 digits (`012/2026`, `1000/2026`), as contract numbers in `finance`. Assigned only under the lock per company and year, in the transaction that saves the request (see Concurrency in `docs/integration.md`).
- `PurchaseUnit`: a fixed list, the user's own; a unit is only ever added.

| Variant | Stored as | pt-BR |
|---|---|---|
| `Unit` | `unit` | Unidade |
| `Piece` | `piece` | Peça |
| `Pair` | `pair` | Par |
| `Set` | `set` | Jogo |
| `Box` | `box` | Caixa |
| `Pack` | `pack` | Pacote |
| `Bale` | `bale` | Fardo |
| `Bag` | `bag` | Saco |
| `Roll` | `roll` | Rolo |
| `Bar` | `bar` | Barra |
| `Can` | `can` | Lata |
| `Gallon` | `gallon` | Galão |
| `Bucket` | `bucket` | Balde |
| `Meter` | `meter` | Metro |
| `SquareMeter` | `square_meter` | m² |
| `CubicMeter` | `cubic_meter` | m³ |
| `Liter` | `liter` | Litro |
| `Kilogram` | `kilogram` | Quilo |
| `Ton` | `ton` | Tonelada |
| `Hour` | `hour` | Hora |
| `Day` | `day` | Diária |
| `Service` | `service` | Serviço |

The request's unit is how it was asked, not the stock's: a stock product asked in Galão is typed in liters at its input purchase (`inventory` keeps only kilograms, liters, and units).

## Usecases

### PurchaseRequest

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `purchase_request:create` | see PurchaseRequest; gets the next number; starts `Waiting` |
| get / list | owner or `purchase_request:read` | see Routes; the prices only with `quote:read` (see the permissions in `CLAUDE.md`) |
| update | owner or `purchase_request:update` | `requested_on`, `requested_by`, and `notes` in any status but `Canceled`; `item`, `product_id`, `quantity`, and `unit` only in `Waiting`, `Quoting`, or `Rejected` (`purchase_request_choice_made` in `AwaitingApproval` or `Approved`, `purchase_request_bought` in `Bought`); `bought_on` and `bought_by` only in `Bought` (`purchase_request_not_bought`), with the rules of Buying in `docs/choosing-and-buying.md`; any update in `Canceled`, even one that changes nothing, answers `purchase_request_canceled`, as a quote change does |
| cancel | owner or `purchase_request:delete` | see Canceling in `docs/choosing-and-buying.md` |
| remove / purge | — | not exposed: a request is canceled |
| person names | owner or `purchase_request:read` | `GET /purchase-requests/person-names?search=`: the distinct `requested_by` and `bought_by` of the company's requests containing the term, compared without case or accents, at most 20, in alphabetical order, so the same person is typed the same way |

### Quote

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `quote:create` | in `Waiting`, `Quoting`, or `Rejected`; the first quote moves `Waiting` to `Quoting` |
| update | owner or `quote:update` | the store's name and the prices, in `Quoting` or `Rejected` |
| remove | owner or `quote:delete` | in `Quoting` or `Rejected`; in `Quoting`, removing the last quote moves the request back to `Waiting` (a `Rejected` one stays `Rejected`); the quote is deleted, and its audit record keeps it |
| store names | owner or `quote:read` | `GET /purchase-requests/store-names?search=`: the distinct store names of the company's quotes and of its choices without a quote containing the term, compared without case or accents, at most 20, in alphabetical order |

A quote change in another status answers `purchase_request_choice_made` (`AwaitingApproval`, `Approved`), `purchase_request_bought`, or `purchase_request_canceled`.

## Routes

- `POST /purchase-requests` takes `requested_on` (optional), `item`, `product_id` (optional), `quantity` (a decimal string), `unit`, `requested_by`, and `notes` (optional), and answers 201 with the request. `PATCH /purchase-requests/{id}` takes the fields of `update`.
- `POST /purchase-requests/{id}/quotes` takes `store_name`, `product_unit_price`, and `service_unit_price`, and answers 201; `PATCH` and `DELETE /purchase-requests/{id}/quotes/{quote_id}` change or remove one. All three answer the request.
- A request carries `id`, `number` (the text `012/2026`), `requested_on`, `item`, `product_id`, `product_name`, `quantity` (a decimal string), `unit`, `requested_by`, `notes`, `status`, `pending_expense`, `quotes` (each with `id`, `store_name`, `product_unit_price`, `service_unit_price`, `total`, and `lowest`, in the order they were registered), `lowest_total`, `choice`, `approval`, `bought`, `cancellation`, and `expense` (their fields in Routes in `docs/choosing-and-buying.md`), `version`, and `created_at`. The list's items carry the same without `quotes`, with `quotes_count`.
- `GET /purchase-requests` is ordered by `year DESC, sequence DESC`. Filters: `status` (one or more, as a comma-separated list: `status=quoting,awaiting_approval`), `pending_expense` (`true` keeps the requests in "Falta lançar"; `false` keeps every other request, bought or not), `from` and `to` (dates on `requested_on`), `requested_by` (the exact name), `product_id`, and `search`, which finds the requests whose item contains the term (compared without case or accents) or whose number is the term (`12/2026` or `012/2026`).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `product_is_grain` | 422 | Um pedido de compra não leva grão: a compra de grão do produtor é registrada em Compras. | request `register` or `update` naming a `Grain` product |
| `purchase_request_choice_made` | 422 | A loja já foi escolhida. Desfaça a escolha antes. | changing the item, quantity, unit, product, or a quote of a request in `AwaitingApproval` or `Approved`, or choosing again |
| `purchase_request_bought` | 422 | O pedido já foi comprado. Desfaça a compra antes. | changing the item, quantity, unit, product, or a quote, choosing, or canceling a bought request |
| `purchase_request_canceled` | 422 | O pedido está cancelado. | any change or action on a canceled request (update, quotes, choose, undo-choice, approve, reject, buy, undo-buy, cancel), checked before any other status error |
| `purchase_request_not_bought` | 422 | O pedido ainda não foi comprado. | `bought_on` or `bought_by` in an update, or `undo-buy`, of a request not bought, in a status but `Canceled` |

## Tables

| Table | Description |
|---|---|
| `procurement.purchase_requests` | requests; with `version`; unique `(company_id, year, sequence)`; `quantity NUMERIC(15,3)` with a `CHECK` above 0; `unit` and `status` restricted by `CHECK`s; `product_id` and `notes` the only nullable columns |
| `procurement.quotes` | each request's quotes (`request_id`, `company_id`); `CHECK` both prices `>= 0` and their sum `> 0` |
