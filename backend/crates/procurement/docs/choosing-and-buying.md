# procurement: choosing, approval, notices, buying, and canceling

## The lifecycle

A quote is never required: a request without quotes is chosen, approved, and bought with the store and the value typed (see Choosing the store).

| Status | Reached by | What it allows |
|---|---|---|
| `Waiting` (Aguardando) | `register`; removing the last quote in `Quoting`; `undo-choice` or `undo-buy` of a request without quotes and without approval | update; registering a quote; `choose` (approval required) or `buy` (not required) of a store typed; cancel |
| `Quoting` (Em cotação) | the first quote; `undo-choice` or `undo-buy` of a request with quotes and without approval | update; quotes; `choose` (approval required) or `buy` (not required) of one of its quotes; cancel |
| `AwaitingApproval` (Aguardando aprovação) | `choose` | `approve`, `reject`, `undo-choice`, cancel; update of `requested_on`, `requested_by`, `notes` |
| `Approved` (Aprovado) | `approve`; `undo-buy` of an approved request | `buy` of the approved choice, `undo-choice`, cancel; update of `requested_on`, `requested_by`, `notes` |
| `Rejected` (Não aprovado) | `reject` | the same as `Quoting`, or as `Waiting` when it has no quotes; it stays `Rejected` until a new choice |
| `Bought` (Comprado) | `buy` | `undo-buy` while it has no expense recorded; update of `requested_on`, `requested_by`, `notes`, `bought_on`, `bought_by` |
| `Canceled` (Cancelado) | `cancel` | nothing: final |

Every action on a `Canceled` request (update, quotes, `choose`, `undo-choice`, `approve`, `reject`, `buy`, `undo-buy`, `cancel`) answers `purchase_request_canceled`, checked before any other status error.

`pending_expense` ("Falta lançar") is true for a `Bought` request without an expense, or whose expense was undone (see The expense).

## Settings

One per company. Until the owner first changes it, `get` answers the defaults without writing a row. The first `update` that changes the value writes the row; an update equal to the value in effect (the default, while there is no row) writes nothing, as any update that changes nothing.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | the primary key |
| approval_required | `bool` | default `false`; while `true`, a request needs an approval before it is bought, with or without quotes, from `approval_from` on |
| approval_from | `Option<i64>` | cents, above 0 ("Informe um valor maior que zero, ou deixe vazio."); only purchases of this amount or more, inclusive, need the approval. `None`, the default: every purchase does. Kept, and without effect, while `approval_required` is `false` |

**The amount compared** is the total of the quote chosen (`quote_id`), with labor and freight, or the `amount` typed on a request without quotes; an `amount` sent on a request with quotes never counts. When the amount can't be told (no `quote_id` on a request with quotes, a quote that isn't its own, no `amount` typed), the purchase needs the approval. "Approval required" and "not required" below mean this answer for the purchase at hand (`Settings.needs_approval`). Decided by the user on 2026-12-29.

**After a refusal** (`approval_refused`, set by `reject` and never cleared), while the approval is on, every `choose` and `buy` of the request needs the approval, whatever the amount; an approved choice is bought as usual. With the approval off, nothing changes.

**A warning, never a block:** when a request was bought without approval and its recorded expense reaches `approval_from`, the request's page and the expense form say so.

The settings are read when a store is chosen or bought. A request already in `AwaitingApproval` or `Approved` keeps its status when they change: once the approval is turned off, or the amount rises above the purchase's, the approver may still decide, or the buyer undoes the choice and buys directly.

## The mark

A quote can be marked "Escolhida" before the purchase, with an optional `reason` (no limit shown (10.000 at most)), also above the lowest total. The mark changes no status, locks nothing, and commits nothing: the reason is asked at the choice or the purchase, by the rule in Choosing the store.

- `Mark`: `quote_id` (one of the request's quotes), `reason` (`Option<String>`), `marked_by` (`Option<Uuid>`: `None` for a caller without a user), and `marked_at`. A request has at most one; the last one wins.
- **`mark`** and **`unmark`**, for who has `quote:update` or is the task's responsible (see `docs/requests-and-quotes.md`), in `Quoting` or `Rejected` (a `Waiting` request has no quote to mark). A quote that isn't the request's answers 404 `not_found`; another status answers the codes of a quote change. The same quote with the same reason, and `unmark` without a mark, write nothing.
- **It falls** when its quote is removed; when that quote's store or total changes, by any edit (the prices, the freight, the quote's quantity, or the request's); and when another quote is chosen or bought. An edit of the link, the model, or the notes keeps it, and so does an edit of another quote.
- `choose` and `buy` never read it: the screen sends the marked quote and its reason. While there is a choice, the screens show the choice; after `undo-choice`, `undo-buy`, or `reject`, a mark that remained counts again.

## Choosing the store

- **On a request with a task**, `choose` and `buy` require `version` (`invalid` on `version`: "Atualize o pedido e tente de novo."), so nobody buys a value changed after he read it.
- **With quotes**, the store chosen is one of them: the body carries `quote_id` (another answers 404 `not_found`); a store typed instead answers `invalid` on `quote_id` ("Escolha uma das cotações do pedido."). To buy from a store that wasn't quoted, its quote is registered first.
- **Without quotes**, the body carries `store_name` ("Informe a loja.") and `amount`, the value in cents, greater than 0 ("Informe o valor da compra."); a `quote_id` answers 404 `not_found`.
- **`quote_id` wins:** when the body carries `quote_id`, its `store_name` and `amount` are ignored, and the store and value are the quote's.
- `Choice`: `quote_id` (`Option<Uuid>`, `None` without quotes), `store_name` and `amount` (copied from the quote, its total, when there is one; typed otherwise), `reason` (`Option<String>`), `chosen_by` (`Option<Uuid>`: the user who chose or bought, `None` for a caller without a user), and `chosen_at`. A chosen quote can't change while it is chosen, so its copy never differs from it.
- **Reason:** required only when the chosen quote's total is above `lowest_total()` (`invalid` on `reason`: "Informe por que não escolheu o menor preço."). With a single quote, or without quotes, there is nothing to compare: nothing is marked "Menor preço" without quotes, and the reason is never asked (it may still be typed).
- **`choose`**, only while the company requires approval (`approval_not_required` otherwise), from `Waiting`, `Quoting`, or `Rejected`: records the choice, clears a previous rejection, and moves to `AwaitingApproval`.
- **`undo-choice`**, from `AwaitingApproval` or `Approved`: clears the choice and the approval, and moves to `Quoting`, or to `Waiting` when the request has no quotes. From `Waiting`, `Quoting`, or `Rejected` it answers `purchase_request_no_choice`.

## Approval

- **`approve`** and **`reject`**, only from `AwaitingApproval` (`purchase_request_not_awaiting_approval`), by a logged user, with an optional `note`. Nothing requires the approver to differ from whoever chose.
- `approve` moves to `Approved`. `reject` moves to `Rejected` and clears the choice; the decision stays on the request until a new choice, so the screen shows "Não aprovado: Loja C, R$ 445,00" and the note.
- `Approval`: `decision` (`ApprovalDecision`: `Approved` or `Rejected`, stored as `approved` / `rejected`), a copy of the choice's `store_name`, `amount`, and `quote_id` at the decision, `note` (`Option<String>`), `decided_by` (the user's id), and `decided_at`. The approver's name comes from `MemberDirectory`.

## Notices

The approval's notices go by WhatsApp, and also by e-mail to whoever has one (`notification`, templates `PurchaseApprovalRequested` and `PurchaseApprovalDecided`). The events are published in the transaction of the change; their payloads are in the catalog in `crates/shared_kernel/docs/events.md`.

- **Waiting for approval:** `choose` publishes `PurchaseApprovalRequested` to the company's owners and the members holding `purchase_approval:create` (`MemberDirectory.approvers`), except whoever chose; with nobody left, it publishes nothing. The message names who chose, the request's number and item, the store and the value, and how it compares: the cheapest of the quotes, the only quote, not the cheapest (with the reason), or a purchase without a quote.
- **Approved or not approved:** `approve` and `reject` publish `PurchaseApprovalDecided` to whoever chose (`Choice.chosen_by`), with the decision and the note; nothing when the choice has no user or when he is the one who decided.
- The recipients are taken when the event is published; `notification` sends only to those still members of the company. The company's name comes from `CompanyDirectory`; when it doesn't find the name, neither event is published (the change is saved, without a notice).

## Buying

- **`buy`** takes the store as in Choosing the store (`quote_id`, or `store_name` and `amount`) and `reason`, plus `bought_on` (defaults to today in Brasília; not in the future: "A data da compra não pode ser futura.") and `bought_by` (required: "Informe quem comprou."; typed, the screen fills it with the logged member's name).
  - From `Waiting`, `Quoting`, or `Rejected`, while the company doesn't require approval: records the choice and the purchase in one step; from `Rejected`, it also clears the rejection, as a new choice does.
  - From those, while it does: `approval_required`.
  - From `Approved`: buys the approved choice; the body need carry no store. A `quote_id` different from the approved one, or, without `quote_id`, a `store_name` or `amount` different from the approved choice, answers `choice_not_approved`.
  - From `AwaitingApproval`: `purchase_request_awaiting_approval`. From `Bought` or `Canceled`: `purchase_request_bought` or `purchase_request_canceled`.
- `Bought`: `bought_on` and `bought_by`. What was bought is the choice: the quote used (its store and total) or the store and value typed without a quote; what was paid comes from the expense (see The expense).
- **`undo-buy`**, from `Bought` while it has no expense recorded (`purchase_request_has_expense`): moves to `Approved` when the request has an approval; otherwise it clears the choice and moves to `Quoting`, or to `Waiting` without quotes.

## Canceling

- **`cancel`** takes `reason` (required: "Informe o motivo do cancelamento."), from any status but `Bought` (`purchase_request_bought`) and `Canceled` (`purchase_request_canceled`). The request keeps its quotes, choice, and approval.
- `Cancellation`: `reason` and `canceled_at`.

## The expense

The expense is recorded in `finance`, as an input purchase or a manual payable that names the request (see `crates/finance/docs/purchase-request-expenses.md`). `procurement` learns of it from `PurchaseRequestExpenseChanged` and keeps the last state:

- `ExpenseLink`: `origin` (`ExpenseOrigin`: `InputPurchase` or `Title`, stored as `input_purchase` / `title`), `origin_id`, `amount` (cents), `recorded` (`false` once undone in `finance`), and `changed_at` (the event's `occurred_at`).
- **Order:** events don't arrive in order. For the same expense (`origin_id`), the newest event wins. An event about another expense replaces the stored one only when it records it (`recorded: true`) and is newer. With nothing stored, the event is stored, an undo too, so an older event recording the same expense is then ignored.
- The expense is kept whatever the request's status: one recorded while the purchase was being undone stays visible on the request.
- **Its payment** (`payment`: `open`, `partial`, or `paid`) is read from `finance` on each answer, through `ExpensePaymentDirectory`, and never stored or audited: `open` with nothing settled, `paid` only when the account is settled in full, `partial` in between. What was not charged or forgiven doesn't count, what was settled in a troca does. An input purchase answers for its payable, a reverted one included. It is `null` when `recorded` is `false`, and while `finance` has no live account for the expense. `finance` is asked once per answer (the general list and the list by task too), only about the requests whose prices the caller sees; it needs no `title:read`.
- The screen shows "Despesa lançada: R$ {expense.amount}" while `payment` is `open` or `null`, "Pago em parte" when `partial`, and "Pago: R$ {expense.amount}" when `paid`, with a link to the payable or input purchase and, beside it, what was bought, from the choice: the quote used ("Loja B, cotação de R$ 410,00") or, without a quote, the store and value typed ("Agropecuária São José, R$ 380,00, sem cotação"); "Despesa desfeita" when `recorded` is `false`.

**What waits to be recorded** is `GET /purchase-requests?pending_expense=true` (`meta.total` is the count; `per_page=1` reads only it): a bought request leaves it once `finance` tells its expense, and comes back if that expense is undone. The screens show it to who may record the expense (`title:create` or `input_purchase:create`) and reads the requests (`purchase_request:read`), inside the system only: no WhatsApp and no e-mail (user, 2026-12-29).

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| mark / unmark | owner or `quote:update` | see The mark |
| choose | owner or `quote:update` | see Choosing the store; publishes `PurchaseApprovalRequested` (see Notices) |
| undo choice | owner or `quote:update` | see Choosing the store |
| approve / reject | owner or `purchase_approval:create`, a logged user | see Approval; publishes `PurchaseApprovalDecided` (see Notices) |
| buy / undo buy | owner or `quote:update` | see Buying |
| cancel | owner or `purchase_request:delete` | see Canceling |
| record expense | `System` | `RecordExpenseUseCase`, by the subscriber of `PurchaseRequestExpenseChanged`; see The expense; a request not found in the event's company is ignored |
| settings get | any member of the company | see Settings; the usecase checks no permission, so its only 403 comes from `app`'s middleware (a caller who isn't a member of the active company) |
| settings update | owner only | see Settings |

## Routes

- `POST /purchase-requests/{id}/mark` takes `quote_id` and `reason` (an unknown field answers 400 `bad_request`); `/unmark` takes nothing. Both take the optional `version` and answer the request.
- `POST /purchase-requests/{id}/choose` takes `quote_id`, or `store_name` and `amount`, and `reason`; `/undo-choice` and `/undo-buy` take nothing; `/approve` and `/reject` take `note`; `/buy` takes `quote_id`, or `store_name` and `amount`, and `reason`, `bought_on`, and `bought_by`; `/cancel` takes `reason`. Each also takes the optional `version` and answers the request.
- In a request: `mark` is `{ quote_id, reason, marked_by, marked_by_name, marked_at }`; `choice` is `{ quote_id, store_name, amount, lowest, reason, chosen_by, chosen_by_name, chosen_at }`, where `quote_id` is `null` without a quote and `lowest` is `true` or `false` for a quote and `null` without one; `approval` is `{ decision, quote_id, store_name, amount, note, decided_by, decided_by_name, decided_at }`; `bought` is `{ bought_on, bought_by }`; `cancellation` is `{ reason, canceled_at }`; `expense` is `{ origin, origin_id, amount, recorded, payment }`; each `null` when absent.
- `GET /procurement/settings` answers `{ approval_required, approval_from }`; `PATCH /procurement/settings` takes them: a field left out keeps its value, and `approval_from: null` clears it.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `approval_required` | 422 | A companhia exige aprovação antes da compra. Escolha a loja e envie para aprovação. | `buy` from `Waiting`, `Quoting`, or `Rejected` while approval is required for this amount |
| `approval_not_required` | 422 | A companhia não exige aprovação para esta compra. Marque a compra direto. | `choose` while approval isn't required for this amount |
| `purchase_request_awaiting_approval` | 422 | O pedido aguarda aprovação. | `buy` from `AwaitingApproval` |
| `purchase_request_not_awaiting_approval` | 422 | O pedido não está aguardando aprovação. | `approve` or `reject` in another status but `Canceled` |
| `purchase_request_no_choice` | 422 | O pedido não tem loja escolhida. | `undo-choice` without a choice, in a status but `Canceled` |
| `choice_not_approved` | 422 | Compre na loja aprovada, ou desfaça a escolha antes. | `buy` of an approved request with another quote, store, or value |
| `purchase_request_has_expense` | 422 | O pedido já tem despesa lançada. Desfaça a despesa antes. | `undo-buy` of a request with an expense recorded |

`purchase_request_choice_made`, `purchase_request_bought`, `purchase_request_canceled`, and `purchase_request_not_bought` are in `docs/requests-and-quotes.md`.

## Tables

| Table | Description |
|---|---|
| `procurement.request_marks` | the mark, 1:1 (primary key `request_id`): `quote_id` (`NOT NULL`, references `procurement.quotes`, indexed), `reason` (nullable), `marked_by` (nullable), `marked_at`; both references with `ON DELETE CASCADE` |
| `procurement.request_choices` | the choice, 1:1 (primary key `request_id`): `quote_id` (nullable: `NULL` without a quote; references `procurement.quotes`), `store_name`, `amount` (`CHECK > 0`), `reason` (nullable), `chosen_by` (nullable), `chosen_at` |
| `procurement.request_approvals` | the decision, 1:1: `decision` (`CHECK`), `quote_id` (nullable), `store_name`, `amount`, `note` (nullable), `decided_by`, `decided_at` |
| `procurement.request_buys` | the purchase, 1:1: `bought_on`, `bought_by` |
| `procurement.request_cancellations` | the cancellation, 1:1: `reason`, `canceled_at` |
| `procurement.request_expenses` | the expense, 1:1: `origin` (`CHECK`: `input_purchase`, `title`), `origin_id`, `amount`, `recorded`, `changed_at` |
| `procurement.settings` | one row per company: `approval_required`, `approval_from` (nullable, `CHECK > 0`) |
