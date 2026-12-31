# procurement: integration

## Concurrency

- A `PurchaseRequest` has a `version`: a change writes only if the version is the one read, otherwise `RepositoryError::Conflict` and nothing is written (see Concurrency in `backend/docs/database.md`). Quotes, the mark, the choice, the approval, the purchase, the cancellation, and the expense are saved with their request, under its version.
- `register` takes a transaction-level advisory lock per company and year (`pg_advisory_xact_lock(hashtextextended('procurement.purchase_requests:<company_id>:<year>', 0))`) before reading the year's last sequence, and assigns the number inside that lock, in the transaction that saves the request (never in `new`, before the lock), so two requests registered at once get consecutive numbers; the unique `(company_id, year, sequence)` is the safety net.
- For the task's responsible without the permissions, `register` then takes a second lock, per company and task (`procurement.purchase_requests:<company_id>:task:<task_id>`), always after the number's, and counts the task's requests under it, so two at once never pass the limit of 20. No port is called while the locks are held.
- The subscriber of `PurchaseRequestExpenseChanged` writes with the version it read; a conflict returns an error, so the event is delivered again.
- A quote's file is added or removed under the lock of its request's row (`FOR UPDATE`), with the status and the quote read again, so two files at once never pass the limit of 5. An `add` whose answer is lost is looked for before its object is deleted.
- `Settings` `update` writes `approval_required` and `approval_from`, with `INSERT ... ON CONFLICT`.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `ProductCatalog` | `find(company_id, ids)`: the `id`, `name`, and `category` of the products that exist and aren't removed | `inventory::find_products` |
| `MemberDirectory` | `names(ids)`: the names of the users that exist and aren't removed, for who chose and who decided; `approvers(company_id)`: the user ids of the company's owners and of its members holding `purchase_approval:create`, for the notice of a request waiting for approval | `party::find_user_contacts` (the names only); `party::find_member_contacts` with `party::find_membership` for each member who isn't an owner (his permissions) |
| `CompanyDirectory` | `name(company_id)`: the company's name, `None` when it is removed, for the notices | `party::find_companies` |
| `TaskDirectory` | `find(company_id, task_ids)`: the `id`, `number`, and `title` of the company's tasks that exist; `responsible_for(company_id, user_id, task_ids)`: which of them the user is a responsible of now, as a member or as the employee whose current record is linked to his account. `procurement` also checks the string `task:read`, which an `app` test finds in `tasks::PERMISSIONS` | `tasks::find_task_summaries`; `tasks::find_task_responsibles` with `staff::find_employee_people` |
| `ExpensePaymentDirectory` | `payments(company_id, expenses)`: for each expense (`origin` and `origin_id`) with a live account to pay in the company, `Open`, `Partial`, or `Paid` (see The expense in `docs/choosing-and-buying.md`); the others are left out | `finance::find_payable_payments` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_purchase_requests(company_id, ids)` | `Vec<PurchaseRequestSummary>`: `id`, `number` (the text `012/2026`), `status` (as stored), `item`, and `version` of the company's requests that exist | `finance`, through its `PurchaseRequestDirectory` port |
| `export_company_page(company_id, page)` | the company's files for its data export, in `compras_internas/`: one page with the tables and each quote's file not removed, as a stored entry in `arquivos/pedido-<number>-<year>/<n>.<ext>`, all from one reading (`REPEATABLE READ`), so a removal during the build leaves no other file out; the file removed then fails the build as `missing_file`, and the next try reads again. The tables: `arquivos.csv` (each quote's file, the removed ones too: its ids, the request's number, the kind, the name, the format, the size, who sent and who removed it and when, and its path), `pedidos_de_compra.csv` (each request: number, date, item, product's id, quantity, unit and status in pt-BR, who asked, notes, the choice (the quote's id, empty for a purchase without a quote, the store, the value, and the reason), the approval's decision, store, value, note, approver's id, and date, the purchase's date and who bought, the cancellation's reason and date, and the expense's origin as `Compra de insumos` or `Conta a pagar`, its id, amount, and `Lançada` or `Desfeita`, and the mark: the quote's id, the reason, the id of who marked, and the date, and the task's id), `cotacoes.csv` (each quote with its request's id, the store, both unit prices, the total, the model, its own quantity (empty for the request's), the freight, the link, the notes, and the id of the member who registered it, empty when none is kept), and `configuracoes.csv` (one row: `Exige aprovação` as `Sim` or `Não`, the default when the company never saved it, and `Aprovação a partir de`, empty without an amount), in the format of `crates/data_export/docs/contents-and-format.md`; quantities with a decimal comma; it reads a removed company | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `PurchaseApprovalRequested` | after `choose`, when someone besides whoever chose can approve (see Notices in `docs/choosing-and-buying.md`) | `company_id`, `company_name`, `purchase_request_id`, `number` (the text `012/2026`), `item`, `store_name`, `amount`, `quote_count`, `lowest` (`None` without a quote), `reason`, `chosen_by`, `recipient_ids` | `notification` (tells the approvers) |
| `PurchaseApprovalDecided` | after `approve` or `reject`, when whoever chose is a user other than whoever decided | `company_id`, `company_name`, `purchase_request_id`, `number`, `item`, `store_name`, `amount`, `decision` (`approved` or `rejected`), `note`, `decided_by`, `recipient_id` | `notification` (tells whoever chose) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `PurchaseRequestExpenseChanged` | `finance` | records the request's expense (see The expense in `docs/choosing-and-buying.md`) |
| `CompanyPurged` | `party` | deletes the folder of the quotes' files, then all of the company's procurement data, the idempotency keys included (already in its data export) |

`PartnerPurged`, `UserPurged`, and `ProductPurged` aren't consumed: the module keeps no partner id; the user ids of who registered a quote, who chose, and who decided stay as history, with his name `null` once `party` no longer finds him; a product `inventory` no longer finds has its name `null`.

| Table | Description |
|---|---|
| `procurement.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |

## Audit

What the change records mark (see Audit in `backend/docs/gateways-and-audit.md`):

- **Actions:** `procurement.purchase_request.register`, `.update`, `.mark`, `.unmark`, `.choose`, `.undo_choice`, `.approve`, `.reject`, `.buy`, `.undo_buy`, `.cancel`, and `.record_expense`; `procurement.quote.register`, `.update`, and `.remove`; `procurement.quote_file.send` and `.remove` (entity `quote_file`, with `read_permission` `quote:read`); `procurement.settings.update`; `procurement.company_purged` (the counts of requests, quotes, quotes' files, marks, and settings). `.quote.remove` has the quote's files in `before.files`, when it had any, and then `read_permission` `quote:read` too. `.mark` and `.unmark` carry `read_permission` `quote:read`, which hides their personal fields from who lacks it. The other records of a request don't carry it, as before: who has `change_record:read` and not `quote:read` reads there the stores, and the mark's `reason` and each quote's `link`, `model`, and `notes` with them. A request registered with its first quote has one record, `.purchase_request.register`, with the quote in `after`. Every state of a request carries its `task_id`.
- **Personal fields:** every text the user types, wherever a record carries it: the request's `item`, `notes`, `requested_by`, and `bought_by`; each quote's `store_name`, `link`, `model`, and `notes`; the mark's `reason`; the `store_name` of the choice and the approval (copied from a quote, or typed without one); the choice's `reason`, the approval's `note`, and the cancellation's `reason`. A file's `original_name`. The number, quantities, prices, and amounts aren't personal data.
- **Subjects:** none: the typed names point to no partner or user (Pending 1 in `CLAUDE.md`).
