# Movements

## Movement

An entry in the stock ledger. Aggregate: a header and its lines, one per balance it changes. Movements are never edited or deleted: a mistake is corrected with a new movement (a `Correction` transfer to the right owner or harvest, an adjustment, or a reversal; see Reversing a movement in `docs/transfers-and-reversals.md` and Tickets in `docs/tickets-and-purchases.md`). The one exception is the company purge (`CompanyPurged`), which deletes the purged company's movements (see Transfer between companies in `docs/transfers-and-reversals.md`).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | the active company where it was registered; for a transfer between companies, the origin |
| kind | `MovementKind` | required |
| origin | `MovementOrigin` | where it comes from (see Value objects) |
| transfer_purpose | `Option<TransferPurpose>` | required for a `Transfer` inside one company; absent for the other kinds and for a transfer between companies; must match the lines (see Transfer purposes in `docs/transfers-and-reversals.md`) |
| reason | `Option<String>` | required for `Adjustment` and `Loss`, for the transfer without charge, and for a `Correction` between a partner and the company's own stock; optional for the others |
| counterparty_id | `Option<Uuid>` | only for `Exit`: the buyer, when the exit is a sale; must exist in the company (checked with `PartnerDirectory`); from a ticket, the event's `counterparty_id` |
| used_in_harvest_id | `Option<Uuid>` | only for an `Exit` or a `Loss` of a product outside `Grain`: the harvest the item was used in, of any crop (see Harvests in `docs/products-and-harvests.md`) |
| input_receipt_id | `Option<Uuid>` | the `finance` receipt that brought an entry of an input purchase, and whose entry a reversal undoes; absent when the purchase entered at its register, and on every other movement |
| occurred_at | `DateTime<Utc>` | when the movement happened; defaults to now; cannot be in the future |
| created_at | `DateTime<Utc>` | set in `new` |
| lines | `Vec<MovementLine>` | the balances it changes: two for a `Transfer` (and its reversal), one for the other kinds |

## MovementLine

One balance a movement changes. Exists only inside a `Movement`.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | the balance's company: the movement's, except on the destination line of a transfer between companies |
| product_id | `Uuid` | a product of that company, not removed (except an input purchase's entry, see Input purchases in `docs/tickets-and-purchases.md`) |
| owner_id | `Option<Uuid>` | whose stock it is; `None` = the company's own stock; a partner must exist in the line's company (`PartnerDirectory`) |
| harvest_id | `Option<Uuid>` | for a `Grain` product: the balance's harvest, a harvest of the line's company of the product's crop, or `None` (sem safra); always `None` for other products (see Harvests in `docs/products-and-harvests.md`) |
| quantity | `i64` | never 0; positive adds to the balance, negative takes out |
| cost | `i64` | for a product outside `Grain`: the value in cents it adds to or takes out of the balance, with the sign of `quantity` (see Average cost in `docs/stock-balances.md`); 0 for grain; a typed `cost` is capped at R$ 100 bilhões (see Money in `backend/docs/http.md`), on `lines.0.cost` |

The lines of each kind:

| Kind | Lines |
|---|---|
| `Entry` | one, positive |
| `Exit` | one, negative |
| `Transfer` | two with opposite quantities: the origin (negative), then the destination (positive): another owner, another harvest, or both in the same company, or a balance of another company |
| `Adjustment` | one, positive for an increase and negative for a decrease (the request says `direction`) |
| `Loss` | one, negative |
| `Reversal` | the lines of the movement it reverses, with their signs flipped |

## Value objects

- `MovementKind`: from `shared_kernel`, because `finance` reads it in `MovementRegistered`: `Entry`, `Exit`, `Transfer`, `Adjustment`, `Loss`, or `Reversal`, stored as `entry` / `exit` / `transfer` / `adjustment` / `loss` / `reversal`.
- `MovementOrigin`: an enum with data, stored as two columns, `origin` and `origin_id`:

| Variant | `origin` | `origin_id` | Kinds |
|---|---|---|---|
| `Manual` | `manual` | `NULL` | any but `Reversal`; registered through the API |
| `Ticket(ticket_id)` | `ticket` | the `weighing` ticket | `Entry` and `Exit` (see Tickets in `docs/tickets-and-purchases.md`); not unique, because a ticket can be posted, reversed, and posted again, and one posting may have an `Exit` per harvest, all with the same `created_at` (ADR 0055) |
| `Purchase(purchase_id)` | `purchase` | the `finance` purchase | a `Transfer` with purpose `Purchase` (see Purchases in `docs/tickets-and-purchases.md`); unique |
| `InputPurchase(input_purchase_id)` | `input_purchase` | the `finance` input purchase | `Entry`, one per item, of each receipt when it comes in parts (see Input purchases in `docs/tickets-and-purchases.md`) |
| `FieldApplication(application_id)` | `field_application` | the `farming` application | `Exit`, one per item, with `used_in_harvest_id` (see Field applications in `docs/tickets-and-purchases.md`) |
| `HarvestClosing(closing_id)` | `harvest_closing` | the `finance` harvest closing | `Adjustment` increase of the company's own stock, one per product (see A harvest's sobra técnica in `docs/tickets-and-purchases.md`); not reversible |
| `Reversal(movement_id)` | `reversal` | the movement it reverses, in the same company | `Reversal`; unique, so a movement is reversed at most once |
| `GrainDebtAction(action_id)` | `grain_debt` | the `inventory.grain_debt_actions` row (see Grain debts in `docs/stock-balances.md`) | a `Transfer` with purpose `Sale` (charge), `DebtWaived` (waive) or `Correction` (offset); unique (ADR 0046 D2.1). Decoded since slice G1; only the grain-debt usecases (G2, G4, G5) write it |
| `TicketResidue(ticket_id)` | `ticket_residue` | the `weighing` ticket | `Entry` of one line into the company's own stock of the grain's residue product; not unique (ADR 0046 D2.1, D7.3). Written with the ticket's own entry (see Residue from cleaning in `docs/tickets-and-purchases.md`). Not reversible by `POST /movements/{id}/reverse` (only with its ticket) |

- `AdjustmentDirection`: `Increase` or `Decrease`; only in an adjustment's request, to set its line's sign.
- `TransferPurpose`: from `shared_kernel`, because `finance` reads it in `MovementRegistered`: `Purchase`, `Sale`, or `Correction`, stored as `purchase` / `sale` / `correction` (see Transfer purposes in `docs/transfers-and-reversals.md`).

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | by kind, see Who registers what | origin `Manual`; see Movement, Stock and owners in `CLAUDE.md`, and Transfer between companies in `docs/transfers-and-reversals.md`; a `Reversal` never comes in its request (see `docs/tickets-and-purchases.md` and `docs/transfers-and-reversals.md`), nor a `Purchase` transfer, which comes only from `finance` (see Purchases in `docs/tickets-and-purchases.md`); for a product outside `Grain`, a manual `Entry` and an `Adjustment` increase carry the `cost` the user types (see Average cost in `docs/stock-balances.md`); updates the balances in the same transaction (see Concurrency in `docs/integration.md`); with an `Idempotency-Key`, the same request again answers the movement it saved (see Retries of a register) |
| changes (`GET /movements/changes`) | owner, signed in (no assistant) | `ListStockChangesUseCase`: what the bell tells the owner, see Who registers what |
| at_grain_merchants (`GET /movements/at-grain-merchants`) | owner or `movement:read` in the farm, signed in (no key, no assistant), and `movement:read` in the cerealista | `ExitsAtGrainMerchantsUseCase`; see Exits at a linked cerealista |
| get / list | owner or `movement:read` | with its lines; see Transfer between companies in `docs/transfers-and-reversals.md` for what each company sees; `list` filters: `product_id`, `owner_id`, and `harvest_id` (in any line of the active company), `kind`, `used_in_harvest_id`, `origin` with `origin_id` (e.g., the movements of a ticket or of an input purchase), and a period by `occurred_at` |
| post_ticket_stock | `System` only | `PostTicketStockUseCase`; see Tickets in `docs/tickets-and-purchases.md` |
| reverse_ticket_stock | `System` only | `ReverseTicketStockUseCase`; see Tickets in `docs/tickets-and-purchases.md` |
| accept_reversal | owner, or `ticket:update` with `movement:create` and `stock_balance:read`, in person; its preview with `ticket:read` | `AcceptEntryReversalUseCase`; see Undoing an entry already used in `docs/tickets-and-purchases.md` |
| reverse | owner or `movement:create` | `ReverseMovementUseCase`; see Reversing a movement in `docs/transfers-and-reversals.md` |
| register_input_purchase_entries | `System` only | `RegisterInputPurchaseEntriesUseCase`, called by the `InputPurchaseRegistered` subscriber; see Input purchases in `docs/tickets-and-purchases.md` |
| register_purchase_transfer | `System` only | `RegisterPurchaseTransferUseCase`, called by the `PurchaseRegistered` subscriber; see Purchases in `docs/tickets-and-purchases.md` |
| post_field_application_stock | `System` only | `PostFieldApplicationStockUseCase`, called by the `FieldApplicationStockRequested` subscriber; see Field applications in `docs/tickets-and-purchases.md` |
| reverse_field_application_stock | `System` only | `ReverseFieldApplicationStockUseCase`, called by the `FieldApplicationReversalRequested` subscriber; see Field applications in `docs/tickets-and-purchases.md` |
| register_harvest_surplus | `System` only | `RegisterHarvestSurplusUseCase`, called by the `HarvestClosed` subscriber; see A harvest's sobra técnica in `docs/tickets-and-purchases.md` |
| update / remove / purge | — | not exposed: the ledger is never changed (see Movement) |

**AC-14a** (user, 2026-12-15). A movement typed by someone who is not the owner (entry, increase adjustment, correction, transfer without charge; integration keys too) never adds to a partner's balance below zero: 403 `forbidden`, "Só o dono pode lançar entrada em saldo negativo de parceiro. Use Cobrar, Abater com o saldo ou Não cobrar.", nothing written. The repository checks it under the balance's lock. Sales, purchases, tickets and every movement the system writes on its own are not affected.

## Who registers what

Loss, adjustment and correction need their own permission, apart from the one of entries and exits (EST-P2, user, 2026-12-29). The owner is told inside the system, never by e-mail or WhatsApp.

| Movement | Who |
|---|---|
| `Entry`, `Exit`, `Sale` transfer, transfer to another company | owner or `stock_entry_exit:create` |
| `Loss`, `Adjustment`, `Correction` (the transfer without charge too), and undoing any movement | owner or `movement:create` |
| `Correction` between a partner and the company's own stock | owner only, with a `reason` (EST-P8, user, 2026-12-29); the owner's own assistant with full access too, see below |

- The same rule on the single route, the batch, its preview, the assistant and the integration keys.
- **The owner's own assistant, on a connection with full access,** may register the correction between a partner and the company (our reading of EST-P8, not yet confirmed by the user): the rule says who and with a reason, not through which channel, it goes through the preview and the owner's confirmation, and refusing it would take away something they already do. The owner's assistant on a limited connection, a member's assistant and an integration key never may.
- **Nobody lost access on the day of the release, and no saved permission changed:** `movement:create` kept its code and its reach, and implies `stock_entry_exit:create` (`IMPLIED_PERMISSIONS`, derived on each check). To keep someone from losses, adjustments and corrections, the owner takes `movement:create` away and gives `stock_entry_exit:create`. The one thing members stopped doing is the correction between a partner and the company.
- **The bell:** `GET /movements/changes` answers an owner the losses, adjustments and corrections someone else registered by hand in the last 7 days, at most the 20 newest, with the product, the reason and who did it, and `total`, how many there are, for the bell to say "E mais {n}". `by_integration` tells a key from someone who left the company: both come without a name. They come from the audit (`StockChangeDirectory` port): the movement doesn't say who registered it.

## Closed harvests

A harvest with a closing in force ("Fechar safra", partial included) refuses one thing on `POST /movements`, the batch and its preview, until it is reopened: a withdrawal typed by hand, the `Exit` of a partner's grain (EST-P6 and the recommendations of questions 16 and 35, accepted by the user on 2026-12-30: "Recusar compra e retirada à mão e deixar o ticket da balança entrar com aviso"; "Manter só esses dois"). The assistant and the integration keys get the same answer.

- Every other typed movement is accepted there: entry, the company's own exit, loss, adjustment, correction, sale by transfer, transfer between companies.
- What the closed harvest already refused stays: undoing a movement typed by hand (`docs/transfers-and-reversals.md`) and a manual ticket dated in it (`weighing`).
- Scale tickets, the transfer of a purchase `finance` registered before the closing, input purchases, field applications, the sobra técnica, and the charge, the offset and the waiver of a grain debt are accepted.
- The closing is read through `HarvestClosingDirectory` just before the write, with no lock, as in ADR 0032 D8: a closing saved in the same instant is not seen.
- A purchase typed by hand is refused too, by `finance` (`crates/finance/docs/stock-and-pricing.md`, Registering a purchase), and every movement accepted after the closing marks it as outdated (`crates/finance/docs/harvest-position.md`).

## Exits at a linked cerealista

Backlog #161, slices 1 and 2 (`docs/product/features/farm-grain-notice.md`, at the repository root): a farm reads its own grain leaving each cerealista linked to it (`crates/party/docs/company-links.md`), so that it records the delivery on its side. It only reads: nothing is stored, posted, audited or sent, in either company.

- `GET /movements/at-grain-merchants?from=&to=`, with the farm as the active company; `from` and `to` as in `GET /movements`. The links come from `CompanyLinkDirectory`, never from the request, and each check comes before the reads it protects, as in Balance at a linked cerealista (`docs/stock-balances.md`): `forbidden` (no `movement:read` there), `partner_removed`, `document_mismatch` (the link's partner no longer has the farm's document), then `ok`.
- **An exit** is an `Exit` of a `Grain` product out of the balance of the link's partner, by a ticket or typed by hand. Grain the cerealista bought from the farm, a correction, a loss, an adjustment and what comes in are not exits, so the lines don't explain the farm's balance there.
- **One line per posting:** the exits of one posting of a ticket share `created_at` (ADR 0055 D2) and are one line, even out of several harvests. A ticket undone and posted again is two lines, the first `undone`.
- **What crosses:** the cerealista's name, the day in Brasília, the product's name, the grams, `by_ticket`, `undone`, and the ticket's code (`TicketCodes`) only for who also has `ticket:read` there. Never the buyer, plate, driver, reason, harvest, who registered it, any id, or another owner's grain.
- `lines` are the 100 newest of the period and `more` says there are others; `totals` sums by product the whole period, those others too, without the undone ones. `recent_count` is how many exits registered there in the last 7 days still stand, whatever their day and the period asked: what the farm's bell counts. `standing_count` is the same without the 7 days: the bell sounds when it goes up, so a load that enters as another leaves the 7 days is heard. One undone and another registered between two readings leave it the same, and the bell stays silent. Both are `null` unless `ok`.

## Retries of a register

`POST /movements` takes an optional `Idempotency-Key` (`crates/shared_kernel/docs/register-retries.md`), kept in `inventory.write_idempotency` for 7 days. The same key and body again answers 200 with the movement it saved, and saves nothing: no other movement, balance change, action or event. `negative_balances` comes empty. The permission is checked first, and for a transfer between companies also in the destination company. A movement reversed since answers `idempotency_record_removed`. `POST /movements/batch` doesn't take the header.

`POST /grain-debts/charge` takes it too; see Charge in `docs/stock-balances.md`.

## Routes

The standard routes (`/products`, `/harvests`, `/movements`, `/stock-balances`), plus `GET /harvests/{id}/costs`, `GET /movements/at-grain-merchants` (see Exits at a linked cerealista), `GET /movements/old-exits` (see Old exits that would leave the oldest harvest in `docs/tickets-and-purchases.md`), `POST /movements/{id}/reverse`, and, for a ticket's entry already used, `GET /movements/{id}/reversal-preview` and `POST /movements/{id}/reversal-acceptance`. Movements have no update, remove, or purge route, and balances only `GET /stock-balances`.

- `GET /stock-balances` and `GET /movements` take `company_stock=true` (only the company's own stock) and `without_harvest=true` (only stock without harvest) besides `owner_id` and `harvest_id`; an `owner_id` with `company_stock`, or a `harvest_id` with `without_harvest`, is `invalid`. In movements, `product_id`, the owner, and the harvest match one same line of the active company; `from` and `to` are ISO 8601 times with an offset on `occurred_at`, both included; `origin_id` needs `origin`.
- Movements are ordered by `created_at DESC, id DESC`. A movement carries `reversed_by_id`, the reversal that undid it; a reversal's `origin_id` is the movement it undid.
- `POST /movements` takes `kind`, `transfer_purpose`, `direction`, `reason`, `counterparty_id`, `used_in_harvest_id`, `occurred_at`, and `lines`: one line, or two for a transfer (the origin, then the destination), each with `company_id` (only on a destination in another company), `product_id`, `owner_id`, `harvest_id`, a positive `quantity`, and `cost` (only on an entry or an increase of a product outside `Grain`), `price_per_sack` (only on a `Sale` transfer of grain) and `without_charge` (only on a `Correction` between two partners), see `docs/transfers-and-reversals.md`, and `confirm_negative_balance` (see Errors). The kind and `direction` give the signs. The answer of `POST /movements` and of `POST /movements/{id}/reverse` carries `negative_balances: [{ product_id, owner_id, harvest_id, quantity }]`, the balances the movement left below zero (empty when none). `quantity` is the balance after the movement for the owner or a member with `stock_balance:read`, and `null` for anyone else, who only learns which balances went below zero (ADR 0013 D9). An `invalid` error on a line names its field as `lines.<index>.<field>` (`lines.1.quantity`).
- `POST /movements/batch` (ADR 0031 D4) registers 1 to 50 movements, `{ movements: [<the body of POST /movements>] }`, in one transaction, all or nothing (no movement, audit or event on a refusal). It answers 201 `{ data: [MovementData], negative_balances: [{ index, product_id, owner_id, harvest_id, quantity }] }` in item order. A refusal is the item's own error plus `error.index` (the first refused in balance-key order, not item order), and `error.balance` on the two balance codes. Only session users and assistant connections may call it (an integration key gets 403); an assistant applies it with its confirmation token, so each item's `confirm_negative_balance` is the one its preview set, and every movement's audit `after` carries `batch_id`, the confirmation's id. Each lock wait is at most `INVENTORY_BATCH_LOCK_TIMEOUT_MS` (3 s), and the repository's work before the commit at most `INVENTORY_BATCH_DEADLINE_MS` (10 s, also the server's `statement_timeout`), plus up to one lock wait to roll back; a lock not obtained, a deadlock, a serialization failure, a statement timeout, or the deadline answers 409 `contention` ("Outra operação está usando estes saldos agora. Tente de novo em instantes."), nothing written. The commit is never bounded (Ferrolho S2 L-1): once it is sent it is awaited, and a failed commit answers 500 (outcome unknown, the assistant's "Não confirmado; confira na tela."), never `contention`. The movements' names are read after the commit and a failed read leaves them out rather than failing a written batch. The single route and the inbox flows keep no lock timeout.
- `POST /movements/batch/preview` (ADR 0031 D5) runs exactly that write (`MovementRepository::check_register`: the same steps, every `OnConfirmation` line taken as confirmed, then a rollback; it has no commit step) and answers 200 `{ data: { balance_checked, negative_balances: [{ index, line, product_id, owner_id, harvest_id, unit, current, resulting, confirmation_required }] } }`, or what the write would refuse. It needs what the write needs; without `stock_balance:read` every field check still runs but no balance outcome is reported (`balance_checked: false`, empty list; AC-24a). Assistant class `full_read`.

The names each line and balance carries are in Routes in `docs/stock-balances.md`; the `reason`'s guard, in Routes in `docs/products-and-harvests.md`.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `insufficient_stock` | 422 | Saldo insuficiente. ("Saldo insuficiente no estoque da companhia." when the origin is the company's own stock) | a movement that would make a balance negative where that is not allowed (see Negative balances in `docs/stock-balances.md`); with `field` `lines.<n>.quantity` and `balance` (below) |
| `application_required` | 422 | Defensivo e fertilizante só saem do estoque por uma aplicação no talhão. Registre a aplicação; em venda ou devolução ao fornecedor, informe o comprador, sem a safra em que foi usado. (a loss: "Defensivo e fertilizante só entram no custo da safra por uma aplicação no talhão. Registre a aplicação; em perda, não informe a safra em que foi usado.") | in a Farm, a manual `Exit` of the company's own stock (`owner_id` empty) of an `agrochemical` or `fertilizer` product without `counterparty_id`, or with `used_in_harvest_id` (user, 2026-12-29, FAZ-31; no switch), and a manual `Loss` of the same stock with `used_in_harvest_id`, which would cost the harvest without an application (user, 2026-12-30): single, batch and preview. A return to the supplier is this exit with the supplier as `counterparty_id` and no harvest. A ticket exit follows the same rule and is rejected with this code (`docs/tickets-and-purchases.md`). A partner's own supplies, losses without a harvest, adjustments, transfers, reversals, other categories and the Cerealista are unchanged; exits and losses already recorded stay and can be reversed |
| `harvest_closing_in_force` | 422 | A safra {safra} está fechada. Reabra o fechamento da safra antes de registrar este movimento. | a withdrawal typed by hand from a harvest that has a closing in force (`error.harvest_id`; see Closed harvests). "…antes de desfazer esta entrada." when accepting the undo of a ticket's entry |
| `balance_changed` | 409 | O saldo mudou enquanto você lia. Confira de novo e aceite. | accepting the undo of a ticket's entry with a `preview_token` that isn't of the balance now |
| `negative_balance_unconfirmed` | 422 | O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo. (for a product outside `Grain`: "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo."; for the company's own grain: "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo.") | a manual `Exit`, a `Correction` transfer origin, or a decrease `Adjustment`, of a partner's balance (any product) or of the company's own grain (its loss, `Sale` and undone purchase too), that would leave the balance below zero, without `confirm_negative_balance: true` (decided by the repository inside the transaction); with `field` and `balance` (below) |

On both codes from `POST /movements`, `error.balance` is `{ index, line, product_id, owner_id, harvest_id, unit, current, resulting }` (ADR 0031 D3): `index` 0 on this route, `line` 0 for the origin, `harvest_id` null for "sem safra", quantities in the product's smallest unit, and `current`/`resulting` only for the owner or a member with `stock_balance:read` (`null` otherwise). The audit record of a movement that left a balance below zero by a confirmation carries `after.negative_balance_confirmed: true` (no channel key: the audit actor tells the screen from the assistant). A flag that was not needed is ignored and not marked.

The other codes are in Errors in `docs/products-and-harvests.md` and `docs/transfers-and-reversals.md`.

A product, harvest, or partner that doesn't exist where the request says answers 404 `not_found`. A destination company that doesn't exist, or where the user lacks `stock_entry_exit:create`, answers 403 `forbidden`, so the answer never tells whether a company exists.

A movement whose line would take a balance's quantity or value past the largest number a `BIGINT` holds writes nothing and answers 422 `invalid` on that line's quantity (`lines.<index>.quantity`; for `reverse`, the index of the reversal's line).

## Audit

Every movement's `ActionPerformed` (`inventory.movement.<usecase>`, see Audit in `backend/docs/gateways-and-audit.md`) has the movement in `after`, with its lines:

- `personal_fields` is `["/reason"]`: the reason is free text the user types, and may name people.
- `after.without_charge` is `true` on a transfer without charge, and absent otherwise; `after.input_receipt_id` is there only when a receipt brought the entry (or the one it reverses).
- `after.negative_balances` lists the balances the movement left below zero (`company_id`, `product_id`, `owner_id`, `harvest_id`, `quantity`), empty when none: the audit of who made a balance negative.
- `inventory.movement.accept_reversal` is not a movement: its `after` has the `ticket_id`, the balance key, the entry's `quantity`, `balance_before` and `balance_after`, with `read_permission` `stock_balance:read`.
- `subject_ids` are the partners it names: the owners of its lines, in either company, and the buyer (`counterparty_id`), so a partner's purge anonymizes them.

## Tables

| Table | Description |
|---|---|
| `inventory.movements` | the ledger's headers; rows are only inserted, and deleted only by the company purge; `without_charge` is `TRUE` on a transfer without charge and `NULL` on every other movement, the ones before the column included; `moved_entry_id` is the ticket's entry whose grain a harvest correction moved, `NULL` on every other movement (nothing writes it yet, see Tickets in `docs/tickets-and-purchases.md`); `input_receipt_id`, without an index (a purchase's entries are found by their origin); `origin` and `origin_id` (`NULL` only for `manual`), with a `CHECK` tying the origin to the kind (`field_application` added with `exit`; `grain_debt` with `transfer` and `ticket_residue` with `entry`, ADR 0046 M-I2: each widening only widens it, and M-I2 checks the three CHECKs' catalog text before widening them `NOT VALID`, validated by the next migration; a later widening of `movements_origin_check`, `movements_origin_kind_check` or `movements_transfer_purpose_check`, such as #128 S3 adding `shareholder_debt_charge`, must accept the text M-I2 left, with `grain_debt`, `ticket_residue` and `debt_waived`, as its "before" text); `CHECK` constraints tying `transfer_purpose`, `reason`, `counterparty_id`, and `used_in_harvest_id` to the kind; unique `origin_id` among the `purchase`, the `reversal` and the `grain_debt` origins (partial unique indexes; `movements_grain_debt_key` built `CONCURRENTLY`); indexes on `(company_id, occurred_at)`, `(origin, origin_id)`, and `used_in_harvest_id` |
| `inventory.movement_lines` | one row per balance a movement changes; primary key `(movement_id, line)`, where `line` is 1 for the origin and 2 for a transfer's destination; `CHECK (quantity <> 0)`; indexes on `(company_id, product_id)`, `owner_id`, and `harvest_id` |
| `inventory.entry_reversal_acceptances` | who accepted undoing a ticket's entry already used: `movement_id` and `accepted_by` (the primary key: accepting again replaces the row), `company_id`, `harvest_id` and `balance_after` as shown, `accepted_at`. A row goes with its movement (`ON DELETE CASCADE`), so the company purge takes it, also that of a version that doesn't know the table |
