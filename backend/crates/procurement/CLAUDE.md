# Module: procurement

The company's internal purchases before the money: purchase requests (an item or service someone needs, how much, who asked), the quotes of the stores asked (the product's and the labor's unit prices, the freight), the quote marked "Escolhida", the store chosen, its approval when the company requires one, the purchase, and whether its expense was recorded in `finance`.

**Not this module's responsibility:**
- The expense, its payable, and paying it: `finance` (an input purchase or a manual payable that names the request; see `crates/finance/docs/purchase-request-expenses.md`)
- Products and the stock: `inventory` (a request may name a product, read through `ProductCatalog`)
- Partners: `party` (the stores quoted are typed names; the store bought from becomes a partner only at the expense, in `finance`)
- Sending the approval's notices: `notification` (this module decides who is told, see Notices in `docs/choosing-and-buying.md`)

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/requests-and-quotes.md` | `PurchaseRequest`, its task and what the task's responsible may do, `Quote` and its files, `PurchaseUnit`, the request's number, registering and changing requests and quotes, the list and its filters, the name suggestions, their routes, errors, and tables | registering, changing, listing, or showing requests or quotes |
| `docs/choosing-and-buying.md` | the lifecycle (statuses), `Settings` (approval required), the mark ("Escolhida"), choosing the store (with or without quotes), approval and its notices, buying, undoing, canceling, the request's expense, their routes, errors, and tables | any status change, the mark, the approval or its notices, the settings, or the expense shown on a request |
| `docs/integration.md` | concurrency, ports, public queries (`find_purchase_requests`, `export_company_page`), events published and consumed, the inbox, audit | writing any usecase that changes data, or touching a port, query, or event |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Tarefa do pedido | `PurchaseRequest.task_id` |
| Pedido de compra (uma linha da lista de compras) | `PurchaseRequest` |
| Número do pedido (`012/2026`) | `PurchaseRequest.number` (`year`, `sequence`) |
| Item ou serviço | `item` |
| Produto do estoque | `product_id` |
| Unidade (Saco, Galão, Diária...) | `PurchaseUnit` |
| Solicitado por | `requested_by` |
| Cotação (os preços de uma loja) | `Quote` |
| Loja | `Quote.store_name` |
| Preço unitário do produto / do serviço (mão de obra) | `product_unit_price` / `service_unit_price` |
| Total da loja | `Quote::total()` |
| Menor preço | `lowest` |
| Frete / produto ou modelo / quantidade nesta loja / anotação / link | `Quote.freight` / `model` / `quantity` / `notes` / `link` |
| Arquivo da cotação | `QuoteFile` |
| Escolhida (antes da compra) | `Mark`: a quote marked, which commits nothing |
| Loja escolhida / motivo da escolha | `Choice` / `Choice.reason` |
| Compra sem cotação (loja e valor digitados) | a `Choice` without `quote_id` |
| Exigir aprovação | `Settings.approval_required`; "Exigir a partir de" is `approval_from` |
| Aprovado / Não aprovado | `ApprovalDecision::Approved` / `Rejected` |
| Comprado em / comprado por | `Bought.bought_on` / `bought_by` |
| Cancelar o pedido / motivo | `cancel` / `Cancellation.reason` |
| Despesa do pedido (no financeiro) | `ExpenseLink` |
| Falta lançar | `pending_expense`: bought, without an expense recorded |

## Numbers, quantities, and money

- Money is an integer number of cents (`i64`, `BIGINT`). The API receives and returns cents. A choice's or a purchase's `amount` is capped at R$ 100 bilhões (see Money in `backend/docs/http.md`); a quote's unit prices keep their own smaller bound.
- A request's quantity is a decimal greater than 0 with up to 3 places and below 1 trillion (`rust_decimal`, `NUMERIC(15,3)`), sent and answered as a decimal string (`"2.5"`), as a freight's `measure` in `finance`; a quote's prices have a technical upper bound (see `docs/requests-and-quotes.md`).
- A quote's total is `quantity × (product_unit_price + service_unit_price)`, rounded half up to the cent, plus its `freight`, the quantity being the quote's own when it has one; it is computed, never stored. A total that doesn't fit in `i64` cents, or whose goods and labor round to 0 before the freight, is refused (422).
- Item, names, notes, and reasons are trimmed, and are `invalid` when a required one is empty, when they hold a control character, or above 200 characters (the same technical guard as `finance`). The exceptions: a quote's `notes` take line breaks and up to 2,000 characters, and its `link` up to 2,000 (see `docs/requests-and-quotes.md`).
- A date the business sees (today, the request's year) is in Brasília time.

## Statuses

Kept by the aggregate, never set by a request body; the transitions are in `docs/choosing-and-buying.md`.

| Status | Stored as | pt-BR |
|---|---|---|
| `Waiting` | `waiting` | Aguardando |
| `Quoting` | `quoting` | Em cotação |
| `AwaitingApproval` | `awaiting_approval` | Aguardando aprovação |
| `Approved` | `approved` | Aprovado |
| `Rejected` | `rejected` | Não aprovado |
| `Bought` | `bought` | Comprado |
| `Canceled` | `canceled` | Cancelado |

A quote is never required: a request without quotes is chosen, approved, and bought with the store and the value typed; then nothing is "Menor preço" and no reason is asked.

Nothing is deleted: a request is canceled, never removed or purged; only the company's purge deletes it. A quote typed wrong is fixed or removed while no store is chosen.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
purchase_request:create  purchase_request:read  purchase_request:update  purchase_request:delete
quote:create  quote:read  quote:update  quote:delete
purchase_approval:create
```

- `purchase_request:delete` is the cancel.
- `quote:update` covers fixing a quote, marking and unmarking one, choosing the store, undoing the choice, buying (with or without a quote), undoing the purchase, and sending and removing a quote's files (the member who registered a quote sends to it with `quote:create`: see A quote's files in `docs/requests-and-quotes.md`).
- `purchase_approval:create` covers approving and rejecting; only a logged user decides (an integration key answers 403 `forbidden`).
- `Settings`: `get` for any member of the company (no permission checked; a 403 comes only from `app`'s middleware), `update` for the owner only.
- **The responsible of a request's task** reads and quotes it without these permissions, prices included, and does nothing else: see The task's responsible in `docs/requests-and-quotes.md`.
- Prices are decided per request: a caller without `quote:read` (the owner has it) and without that right gets `quotes`, `quotes_count`, `lowest_total`, `mark`, `choice`, `approval`, and `expense` as `null`.

## Company kinds

`COMPANY_KINDS`: `Farm`, `GrainMerchant`.

## Routes

The standard routes of `/purchase-requests` without `DELETE`, the quotes nested under a request (`/purchase-requests/{id}/quotes`) and their files under them (`.../quotes/{quote_id}/files`), the actions `POST /purchase-requests/{id}/mark`, `/unmark`, `/choose`, `/undo-choice`, `/approve`, `/reject`, `/buy`, `/undo-buy`, and `/cancel`, the suggestions `GET /purchase-requests/store-names` and `/person-names`, and `GET` and `PATCH /procurement/settings`.

- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`; `null` clears `product_id` and `notes`, and a quote's `link`, `model`, `quantity`, and `notes`. An update that changes nothing writes nothing.
- Every write on a request takes an optional `version`, the request's version the client read (required to choose or buy on a request with a task); a different one answers 409 `conflict`. Every write on a request or quote answers the whole request, except on a quote's files, which answers the file and takes no `version`.
- Responses embed `product_name` (`ProductCatalog`), `task` (`TaskDirectory`), `marked_by_name`, `chosen_by_name`, the approver's `decided_by_name` (`MemberDirectory`), and the expense's `payment` (`ExpensePaymentDirectory`), `null` when the other module no longer finds them.

## Errors

Each topic file lists its own codes. A request, quote, or product that doesn't exist in the company answers 404 `not_found`. Two requests at the same time can still get the kernel's generic 409 `conflict`.

## Tables

All tables live in the `procurement` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`. Each topic file lists its own tables; `procurement.inbox` is in `docs/integration.md`.

## Typed names

Who asked, who bought, and the stores stay typed text, not linked by id (user, 2026-11-27); on a partner's or user's purge their name matches go to the owners' review in `docs/product/features/partner-purge-name-review.md` (at the repository root; not built, #91).

## Pending (do not implement until defined)

One rule of a quote's files waits for the user; the stricter side is built (see A quote's files in `docs/requests-and-quotes.md`):

- Whether the files of a canceled request may still be added or removed. Today: no.
