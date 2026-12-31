# procurement: requests and quotes

## Entities

### PurchaseRequest

One item or service someone needs. Aggregate: loaded and saved with its quotes, mark, choice, approval, purchase, cancellation, and expense, with a `version` (see Concurrency in `docs/integration.md`).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| task_id | `Option<Uuid>` | the task the request is born in; set only on `register`, never changed, and nothing links a request afterwards; a task has any number of requests (see The task's responsible) |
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
| mark | `Option<Mark>` | the quote marked "Escolhida"; see The mark in `docs/choosing-and-buying.md` |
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
| link | `Option<String>` | an `http` or `https` address with a host and no user or password (`invalid` on `link`: "Cole um endereço que comece com http:// ou https://."), at most 2,000 characters as stored ("O link deve ter no máximo 2.000 caracteres."); see QuoteLink |
| model | `Option<String>` | the product or model, up to 200 characters |
| quantity | `Option<Decimal>` | this store's quantity, with the rules of the request's; `None` means the request's, so changing the request moves it. The request's unit always applies |
| freight | `i64` | cents for the whole quote; 0 when not given; greater than or equal to 0 ("O frete não pode ser negativo.") and below R$ 100.000.000,00 ("O frete deve ser menor que R$ 100.000.000,00.") |
| notes | `Option<String>` | no limit shown (10.000 at most) ("A anotação deve ter no máximo 10.000 caracteres."), line breaks allowed (`\r\n` is stored as `\n`), no other control character |
| registered_by | `Option<Uuid>` | the member who registered it, alone or with a new request; set only then, never changed by a correction; `None` for an integration key and for every quote from before it was kept. No route answers it |
| created_at | `DateTime<Utc>` | set in `new` |

**Invariant:** the two prices aren't both 0 (`invalid` on `product_unit_price`: "Informe o preço por unidade.").

**Invariant:** every quote's total, freight included, fits in cents, and its goods and labor, rounded, are above R$ 0,00 before the freight: freight alone is not a quote. A quote registered or fixed with a total that doesn't fit answers `invalid` on `product_unit_price` ("O total desta cotação passa do limite. Confira a quantidade e os preços."), and one whose total rounds to R$ 0,00 ("O total desta cotação fica em R$ 0,00. Confira a quantidade e os preços."); a change of the request's quantity that would do either to one of its quotes answers `invalid` on `quantity` ("Com essa quantidade, o total de uma cotação passa do limite. Confira a quantidade e os preços." / "Com essa quantidade, o total de uma cotação fica em R$ 0,00. Confira a quantidade e os preços."). A total never saturates.

`total()` is `quantity × (product_unit_price + service_unit_price)`, rounded half up to the cent, computed in `Decimal`, plus `freight`. The quantity is the quote's own when it has one, otherwise its request's; a change of the request's quantity moves only the quotes without their own. `lowest_total()` compares every quote of the request, whatever its model. A quote whose total equals `lowest_total()` is `lowest` ("Menor preço"); a tie marks each one.

Example: 10 Saco; Loja A R$ 38,00 + R$ 5,00 = R$ 430,00; Loja B R$ 41,00 + R$ 0,00 = R$ 410,00 (Menor preço); Loja C R$ 36,50 + R$ 8,00 = R$ 445,00. With quantity `2.5` and R$ 33,33 + R$ 0,00, the total is R$ 83,33 (83,325 rounded half up). 8 Unidade at R$ 250,00 with R$ 80,00 of freight = R$ 2.080,00; a kit with its own quantity 2 at R$ 900,00 = R$ 1.800,00, the request staying at 8.

A quote from before these fields has freight 0 and no other field, so its total is the one it always had.

### A quote's files

Up to 5 per quote (user, #147; ADR 0054 D5): a photo (JPG, PNG or WEBP, 10 MB), a PDF, a Word (DOCX) or an Excel (XLSX) file (20 MB), told by their content.

- **Seeing:** who sees the quote's price sees its files: `purchase_request:read` and `quote:read`, or the responsible of the request's task. An integration key never does. The assistant gets only each file's name and size, never the content.
- **Sending:** the same plus `quote:update` (or the task's responsible), or plus `quote:create` for the member who registered that quote (`registered_by`; user, 2026-12-26), in any status but `Canceled`, because the store's invoice comes after the purchase. The file goes in parts (purpose `procurement_quote_file`, target `{ request_id, quote_id }`) and is then attached. The right is checked when the upload opens and again when the file is attached, so one lost in between refuses the file. The same bytes on the same quote answer 200 with the file already there.
- **Removing:** `quote:update` removes any. The task's responsible, and the member who registered the quote by the right above, remove only what they sent, and only while no store is chosen: from then on the file supports the decision. Nothing is removed from a canceled request.
- **Nothing opens** to an integration key or to the assistant: neither sends or removes, even on a quote it registered. A quote with no `registered_by` takes files only from `quote:update` or the task's responsible.
- A removed file loses its object and its name; its row stays. Removing the quote deletes the rows and then the objects, and the quote's audit record keeps what they were.
- **Known limit, objects left behind:** as with a task's files (`crates/tasks/docs/tasks.md`, "Known limit"), a crash between the object and its row, or a storage that fails a delete (logged at `warn`, "could not delete the object of a quote's file"), leaves an object no route serves, under `procurement/<company_id>/`: `<id>`, `<id>.preview`, or both. Only the company's purge deletes it; there is no sweep. To find them, list the keys of that folder, take the id before `.preview`, leave out the objects younger than a day, and keep the ids that aren't in `procurement.quote_files` with `removed_at` null. After a quote is removed its files have no row at all, so only that listing finds what was left.
- The request's `version` doesn't change. A photo opens in place, the others are only downloaded, always with `no-store`.

### Value objects

- `RequestNumber`: `year` (`i32`) and `sequence` (`i32`, from 1). Shown as `NNN/AAAA`, the sequence with at least 3 digits (`012/2026`, `1000/2026`), as contract numbers in `finance`. Assigned only under the lock per company and year, in the transaction that saves the request (see Concurrency in `docs/integration.md`).
- `QuoteLink`: the address, trimmed and stored normalized: scheme and host in lowercase, the default port dropped, at least `/` as the path, and characters outside ASCII and `"<>`, backtick, `{}^|` percent-encoded. Spaces, backslashes, control, invisible, and direction-changing characters are refused, and so is a host that isn't ASCII (a domain with accents is typed in its `xn--` form) or an IPv6 address. The server never requests a link.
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

## The task's responsible

A request may be born in a task (`task_id`, ADR 0054). Whoever is, now, a responsible of that task, whatever its status, needs no permission of this module to:

| Usecase | Stands in for |
|---|---|
| `register` with that `task_id`, with or without the first quote | `purchase_request:create`, and `quote:create` with a quote |
| `get`, and `list` with that `task_id` | `purchase_request:read` |
| the prices in both, and in the answer of every write | `quote:read` |
| `Quote` `register` | `quote:create` |
| `Quote` `update`, `mark`, `unmark` | `quote:update` |
| a quote's files: list, open, send, and remove what he sent (see A quote's files) | `quote:read`, and `quote:update` to send and remove |

Everything else keeps its permission: removing a quote, `choose`, `approve`, `buy`, `cancel`, the undos, `update`, and the name suggestions. The user decided it on 2026-12-24, knowing that naming someone a responsible opens the prices of that task to him.

- **Who:** `TaskDirectory.responsible_for`, asked on each call, never stored: a member, or the employee whose current record is linked to the account (ADR 0021). An integration key never has it. Through the assistant it also needs `Actor::scope_allows` for each permission it stands in for (see `crates/shared_kernel/docs/caller-and-actor.md`).
- **A member removed and added again** gets back the right on the tasks he is still responsible for, as `tasks` works.
- **One function decides:** `authorize` in `application/usecases/mod.rs`. The order is the permission, the right (403 `forbidden`, the same for a request that doesn't exist), the version (409), and the status (422).
- **Prices are decided per request.** The general list uses only `quote:read`, also for the requests of his own tasks.
- **Linking** needs a task the caller can open: `task:read` (then a task the company doesn't have is 404 `not_found`), or being its responsible (else 403, also for one that doesn't exist). It is checked before the transaction.
- **The task in the answers** is `task: { id, number, title }`, `null` without one; `title` is `null` for who can't open the task.
- **Limits, only for who acts by the right:** a task takes 20 requests, canceled ones included (counted in `register`'s transaction, see Concurrency in `docs/integration.md`), and a request takes 30 quotes (checked by the aggregate, under its `version`). Missing one of the permissions `register` needs is acting by the right. Who has them has no limit.

## Usecases

### PurchaseRequest

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `purchase_request:create`, or the task's responsible | see PurchaseRequest; gets the next number; starts `Waiting`. With the optional first quote it also needs `quote:create` and starts `Quoting`: both are saved in one transaction, so a refused quote leaves no request and spends no number, and the audit is the one `register`, with the quote |
| get / list | owner or `purchase_request:read`, or the task's responsible | see Routes; the prices only with `quote:read`, or for the task's responsible |
| update | owner or `purchase_request:update` | `requested_on`, `requested_by`, and `notes` in any status but `Canceled`; `item`, `product_id`, `quantity`, and `unit` only in `Waiting`, `Quoting`, or `Rejected` (`purchase_request_choice_made` in `AwaitingApproval` or `Approved`, `purchase_request_bought` in `Bought`); `bought_on` and `bought_by` only in `Bought` (`purchase_request_not_bought`), with the rules of Buying in `docs/choosing-and-buying.md`; any update in `Canceled`, even one that changes nothing, answers `purchase_request_canceled`, as a quote change does |
| cancel | owner or `purchase_request:delete` | see Canceling in `docs/choosing-and-buying.md` |
| remove / purge | — | not exposed: a request is canceled |
| person names | owner or `purchase_request:read` | `GET /purchase-requests/person-names?search=`: the distinct `requested_by` and `bought_by` of the company's requests containing the term, compared without case or accents, at most 20, in alphabetical order, so the same person is typed the same way |

### Quote

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `quote:create`, or the task's responsible | in `Waiting`, `Quoting`, or `Rejected`; the first quote moves `Waiting` to `Quoting` |
| update | owner or `quote:update`, or the task's responsible | every field but the id and the date, in `Quoting` or `Rejected`; when the quote is the marked one and its store or total changes, the mark falls |
| remove | owner or `quote:delete` | in `Quoting` or `Rejected`; in `Quoting`, removing the last quote moves the request back to `Waiting` (a `Rejected` one stays `Rejected`); removing the marked quote takes the mark off; the quote is deleted, and its audit record keeps it |
| store names | owner or `quote:read` | `GET /purchase-requests/store-names?search=`: the distinct store names of the company's quotes and of its choices without a quote containing the term, compared without case or accents, at most 20, in alphabetical order |

A quote change in another status answers `purchase_request_choice_made` (`AwaitingApproval`, `Approved`), `purchase_request_bought`, or `purchase_request_canceled`.

## Routes

- `POST /purchase-requests` takes `requested_on` (optional), `item`, `product_id` (optional), `quantity` (a decimal string), `unit`, `requested_by`, `notes` (optional), `task_id` (optional), and `quote` (optional: the first quote, the body of the next route without `version`; its `invalid` errors come with the field prefixed, as in `quote.link`; an unknown field in it answers 400 `bad_request`), and answers 201 with the request (200 for a retry, see Retries of a register). `PATCH /purchase-requests/{id}` takes the fields of `update`.
- `POST /purchase-requests/{id}/quotes` takes `store_name`, `product_unit_price`, `service_unit_price`, and the optional `link`, `model`, `quantity` (a decimal string), `freight`, and `notes`, and answers 201; `PATCH` and `DELETE /purchase-requests/{id}/quotes/{quote_id}` change or remove one. In the `PATCH`, `null` clears `link`, `model`, `quantity`, and `notes`; the freight is taken off with 0. All three answer the request.
- `GET /purchase-requests/{id}/quotes/{quote_id}/files` lists a quote's files, each with `id`, `name`, `size_bytes` and `details` (`kind`, `content_type`, `uploaded_by`, `uploaded_by_name`, `uploaded_at` and `removable`; `null` for the assistant), and `meta.can_send`: whether the caller may send one, by the rule above, the limit aside. `POST` attaches an upload (`upload_id`, and the optional `file_name`): 201, or 200 with the file already there. `GET .../files/{file_id}`, `GET .../files/{file_id}/preview` (a photo) and `DELETE .../files/{file_id}` (204). Ids that don't belong together answer 404.
- A request carries `id`, `task`, `number` (the text `012/2026`), `requested_on`, `item`, `product_id`, `product_name`, `quantity` (a decimal string), `unit`, `requested_by`, `notes`, `status`, `pending_expense`, `quotes` (each with `id`, `store_name`, `product_unit_price`, `service_unit_price`, `link`, `model`, `quantity` (`null` for the request's), `freight`, `notes`, `total`, and `lowest`, in the order they were registered), `lowest_total`, `mark`, `choice`, `approval`, `bought`, `cancellation`, and `expense` (their fields in Routes in `docs/choosing-and-buying.md`), `version`, and `created_at`. The list's items carry the same with `quotes_count`, and `quotes` only in the list by task.
- `GET /purchase-requests` is ordered by `year DESC, sequence DESC`; with `task_id` it brings only that task's requests, ordered by `year, sequence` ascending, each with its `quotes`, from its own statement, so the partial index serves it (a test reads the plan). Filters: `status` (one or more, as a comma-separated list: `status=quoting,awaiting_approval`), `pending_expense` (`true` keeps the requests in "Falta lançar"; `false` keeps every other request, bought or not), `from` and `to` (dates on `requested_on`), `requested_by` (the exact name), `product_id`, and `search`, which finds the requests whose item contains the term (compared without case or accents) or whose number is the term (`12/2026` or `012/2026`).

## Retries of a register

`POST /purchase-requests` and `POST /purchase-requests/{id}/quotes` take an optional `Idempotency-Key` (`crates/shared_kernel/docs/register-retries.md`), kept in `procurement.write_idempotency` for 7 days. The same key and body again answer 200 with the whole request as it is now, and save nothing: no second number, quote, or audit record. The key is looked up before the quote's `version` and the request's status, so a retry of a saved quote never answers `conflict` or `purchase_request_choice_made`.

- **register:** who can't read the request (`purchase_request:read`, or being its task's responsible) gets it only while nothing in it changed since; then the key answers 422 `idempotency_key_reused`.
- **a quote's register:** the key keeps the quote's id. Who can't read the request gets `idempotency_key_reused`; a quote removed since answers 422 `idempotency_record_removed`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `product_is_grain` | 422 | Um pedido de compra não leva grão: a compra de grão do produtor é registrada em Compras. | request `register` or `update` naming a `Grain` product |
| `task_request_limit` | 422 | Esta tarefa já tem 20 itens para comprar. | request `register` by the task's responsible without the permissions |
| `request_quote_limit` | 422 | Este item já tem 30 cotações. | quote `register` by the task's responsible without `quote:create` |
| `quote_file_limit` | 422 | Esta cotação já tem 5 arquivos. | sending a 6th file to a quote |
| `purchase_request_choice_made` | 422 | A loja já foi escolhida. Desfaça a escolha antes. | changing the item, quantity, unit, product, or a quote of a request in `AwaitingApproval` or `Approved`, or choosing again |
| `purchase_request_bought` | 422 | O pedido já foi comprado. Desfaça a compra antes. | changing the item, quantity, unit, product, or a quote, choosing, or canceling a bought request |
| `purchase_request_canceled` | 422 | O pedido está cancelado. | any change or action on a canceled request (update, quotes, choose, undo-choice, approve, reject, buy, undo-buy, cancel), checked before any other status error |
| `purchase_request_not_bought` | 422 | O pedido ainda não foi comprado. | `bought_on` or `bought_by` in an update, or `undo-buy`, of a request not bought, in a status but `Canceled` |

## Tables

| Table | Description |
|---|---|
| `procurement.purchase_requests` | requests; with `version`; unique `(company_id, year, sequence)`; `quantity NUMERIC(15,3)` with a `CHECK` above 0; `unit` and `status` restricted by `CHECK`s; `product_id`, `notes`, and `task_id` the only nullable columns. `task_id` (partial index `purchase_requests_task_idx` on `(company_id, task_id)`) is the task the request was born in, with no foreign key: `tasks` is another module |
| `procurement.quotes` | each request's quotes (`request_id`, `company_id`); `CHECK` both prices `>= 0` and one of them `> 0`; `link`, `model`, `quantity NUMERIC(15,3)` (`CHECK > 0`), and `notes` nullable; `freight` `NOT NULL DEFAULT 0` (`CHECK >= 0`); `registered_by` nullable, with no default: the quotes from before it stay empty (migration `20261231130000`, **só para a frente**: an older `api` doesn't start on the migrated database, so a problem is fixed by a new release) |
| `procurement.write_idempotency` | the `Idempotency-Key`s of the registers (see Retries of a register) |
| `procurement.quote_files` | each quote's files (`quote_id`, `company_id`), the removed ones too; the foreign key has no cascade, so nothing drops a row and forgets its object |
