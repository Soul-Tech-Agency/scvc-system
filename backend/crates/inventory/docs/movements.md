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
| reason | `Option<String>` | required for `Adjustment` and `Loss`; optional for the other kinds |
| counterparty_id | `Option<Uuid>` | only for `Exit`: the buyer, when the exit is a sale; must exist in the company (checked with `PartnerDirectory`); from a ticket, the event's `counterparty_id` |
| used_in_harvest_id | `Option<Uuid>` | only for an `Exit` or a `Loss` of a product outside `Grain`: the harvest the item was used in, of any crop (see Harvests in `docs/products-and-harvests.md`) |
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
| `Ticket(ticket_id)` | `ticket` | the `weighing` ticket | `Entry` and `Exit` (see Tickets in `docs/tickets-and-purchases.md`); not unique, because a ticket can be posted, reversed, and posted again |
| `Purchase(purchase_id)` | `purchase` | the `finance` purchase | a `Transfer` with purpose `Purchase` (see Purchases in `docs/tickets-and-purchases.md`); unique |
| `InputPurchase(input_purchase_id)` | `input_purchase` | the `finance` input purchase | `Entry`, one per item (see Input purchases in `docs/tickets-and-purchases.md`) |
| `FieldApplication(application_id)` | `field_application` | the `farming` application | `Exit`, one per item, with `used_in_harvest_id` (see Field applications in `docs/tickets-and-purchases.md`) |
| `HarvestClosing(closing_id)` | `harvest_closing` | the `finance` harvest closing | `Adjustment` increase of the company's own stock, one per product (see A harvest's sobra técnica in `docs/tickets-and-purchases.md`); not reversible |
| `Reversal(movement_id)` | `reversal` | the movement it reverses, in the same company | `Reversal`; unique, so a movement is reversed at most once |
| `GrainDebtAction(action_id)` | `grain_debt` | the `inventory.grain_debt_actions` row (see Grain debts in `docs/stock-balances.md`) | a `Transfer` with purpose `Sale` (charge), `DebtWaived` (waive) or `Correction` (offset); unique (ADR 0046 D2.1). Decoded since slice G1; only the grain-debt usecases (G2, G4, G5) write it |
| `TicketResidue(ticket_id)` | `ticket_residue` | the `weighing` ticket | `Entry` of one line into the company's own stock of the grain's residue product; not unique (ADR 0046 D2.1, D7.3). Decoded since slice G1; written only with S5's residue posting (R3). Not reversible by `POST /movements/{id}/reverse` (only with its ticket) |

- `AdjustmentDirection`: `Increase` or `Decrease`; only in an adjustment's request, to set its line's sign.
- `TransferPurpose`: from `shared_kernel`, because `finance` reads it in `MovementRegistered`: `Purchase`, `Sale`, or `Correction`, stored as `purchase` / `sale` / `correction` (see Transfer purposes in `docs/transfers-and-reversals.md`).

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `movement:create` | origin `Manual`; see Movement, Stock and owners in `CLAUDE.md`, and Transfer between companies in `docs/transfers-and-reversals.md`; a `Reversal` never comes in its request (see `docs/tickets-and-purchases.md` and `docs/transfers-and-reversals.md`), nor a `Purchase` transfer, which comes only from `finance` (see Purchases in `docs/tickets-and-purchases.md`); for a product outside `Grain`, a manual `Entry` and an `Adjustment` increase carry the `cost` the user types (see Average cost in `docs/stock-balances.md`); updates the balances in the same transaction (see Concurrency in `docs/integration.md`) |
| get / list | owner or `movement:read` | with its lines; see Transfer between companies in `docs/transfers-and-reversals.md` for what each company sees; `list` filters: `product_id`, `owner_id`, and `harvest_id` (in any line of the active company), `kind`, `used_in_harvest_id`, `origin` with `origin_id` (e.g., the movements of a ticket or of an input purchase), and a period by `occurred_at` |
| post_ticket_stock | `System` only | `PostTicketStockUseCase`; see Tickets in `docs/tickets-and-purchases.md` |
| reverse_ticket_stock | `System` only | `ReverseTicketStockUseCase`; see Tickets in `docs/tickets-and-purchases.md` |
| reverse | owner or `movement:create` | `ReverseMovementUseCase`; see Reversing a movement in `docs/transfers-and-reversals.md` |
| register_input_purchase_entries | `System` only | `RegisterInputPurchaseEntriesUseCase`, called by the `InputPurchaseRegistered` subscriber; see Input purchases in `docs/tickets-and-purchases.md` |
| register_purchase_transfer | `System` only | `RegisterPurchaseTransferUseCase`, called by the `PurchaseRegistered` subscriber; see Purchases in `docs/tickets-and-purchases.md` |
| post_field_application_stock | `System` only | `PostFieldApplicationStockUseCase`, called by the `FieldApplicationStockRequested` subscriber; see Field applications in `docs/tickets-and-purchases.md` |
| reverse_field_application_stock | `System` only | `ReverseFieldApplicationStockUseCase`, called by the `FieldApplicationReversalRequested` subscriber; see Field applications in `docs/tickets-and-purchases.md` |
| register_harvest_surplus | `System` only | `RegisterHarvestSurplusUseCase`, called by the `HarvestClosed` subscriber; see A harvest's sobra técnica in `docs/tickets-and-purchases.md` |
| update / remove / purge | — | not exposed: the ledger is never changed (see Movement) |

## Routes

The standard routes (`/products`, `/harvests`, `/movements`, `/stock-balances`), plus `GET /harvests/{id}/costs` and `POST /movements/{id}/reverse`. Movements have no update, remove, or purge route, and balances only `GET /stock-balances`.

- `GET /stock-balances` and `GET /movements` take `company_stock=true` (only the company's own stock) and `without_harvest=true` (only stock without harvest) besides `owner_id` and `harvest_id`; an `owner_id` with `company_stock`, or a `harvest_id` with `without_harvest`, is `invalid`. In movements, `product_id`, the owner, and the harvest match one same line of the active company; `from` and `to` are ISO 8601 times with an offset on `occurred_at`, both included; `origin_id` needs `origin`.
- Movements are ordered by `created_at DESC, id DESC`. A movement carries `reversed_by_id`, the reversal that undid it; a reversal's `origin_id` is the movement it undid.
- `POST /movements` takes `kind`, `transfer_purpose`, `direction`, `reason`, `counterparty_id`, `used_in_harvest_id`, `occurred_at`, and `lines`: one line, or two for a transfer (the origin, then the destination), each with `company_id` (only on a destination in another company), `product_id`, `owner_id`, `harvest_id`, a positive `quantity`, and `cost` (only on an entry or an increase of a product outside `Grain`), and `confirm_negative_balance` (see Errors), and `covers_closing_id` (see Cover entry). The kind and `direction` give the signs. The answer of `POST /movements` and of `POST /movements/{id}/reverse` carries `negative_balances: [{ product_id, owner_id, harvest_id, quantity }]`, the balances the movement left below zero (empty when none; always empty for a reversal). `quantity` is the balance after the movement for the owner or a member with `stock_balance:read`, and `null` for anyone else, who only learns which balances went below zero (ADR 0013 D9). An `invalid` error on a line names its field as `lines.<index>.<field>` (`lines.1.quantity`).
- `POST /movements/batch` (ADR 0031 D4) registers 1 to 50 movements, `{ movements: [<the body of POST /movements>] }`, in one transaction, all or nothing (no movement, audit or event on a refusal). It answers 201 `{ data: [MovementData], negative_balances: [{ index, product_id, owner_id, harvest_id, quantity }] }` in item order. A refusal is the item's own error plus `error.index` (the first refused in balance-key order, not item order), and `error.balance` on the two balance codes. Only session users and assistant connections may call it (an integration key gets 403); an assistant applies it with its confirmation token, so each item's `confirm_negative_balance` is the one its preview set, and every movement's audit `after` carries `batch_id`, the confirmation's id. Each lock wait is at most `INVENTORY_BATCH_LOCK_TIMEOUT_MS` (3 s), and the repository's work before the commit at most `INVENTORY_BATCH_DEADLINE_MS` (10 s, also the server's `statement_timeout`), plus up to one lock wait to roll back; a lock not obtained, a deadlock, a serialization failure, a statement timeout, or the deadline answers 409 `contention` ("Outra operação está usando estes saldos agora. Tente de novo em instantes."), nothing written. The commit is never bounded (Ferrolho S2 L-1): once it is sent it is awaited, and a failed commit answers 500 (outcome unknown, the assistant's "Não confirmado; confira na tela."), never `contention`. The movements' names are read after the commit and a failed read leaves them out rather than failing a written batch. The single route and the inbox flows keep no lock timeout.
- `POST /movements/batch/preview` (ADR 0031 D5) runs exactly that write (`MovementRepository::check_register`: the same steps, every `OnConfirmation` line taken as confirmed, then a rollback; it has no commit step) and answers 200 `{ data: { balance_checked, negative_balances: [{ index, line, product_id, owner_id, harvest_id, unit, current, resulting, confirmation_required }] } }`, or what the write would refuse. It needs `movement:create`; without `stock_balance:read` every field check still runs but no balance outcome is reported (`balance_checked: false`, empty list; AC-24a). Assistant class `full_read`.

The names each line and balance carries are in Routes in `docs/stock-balances.md`; the `reason`'s guard, in Routes in `docs/products-and-harvests.md`.

### Cover entry

ADR 0052 A7 (decided by the user 2026-12-19, Q-15 (negco) (a), Q-16 (negco) (a)): after a harvest is closed with "Cobrir com entrada" for a product, the missing entry may be posted into that closed harvest, for that product only, capped at the remaining negative; nothing else in the closed harvest is unlocked.

- `POST /movements` with `covers_closing_id`: only an `adjustment` `increase` of one line of the company's own stock (`owner_id` null) of a `Grain` product (otherwise 422 `invalid` on `covers_closing_id`); `/movements/batch` and its preview refuse the field the same way, with `index`. Who: the same as any increase adjustment (owner or `movement:create`, an integration key included).
- `RegisterMovementUseCase` reads the closing's line through `HarvestClosingDirectory.cover_line` (see `docs/integration.md`): a closing that is not the company's answers 404 `not_found`; a closing (in force or reopened) with no "Cobrir com entrada" line for the product, or whose harvest is not the line's `harvest_id`, answers `negative_cover_not_chosen`.
- The repository locks the company's balance row of `(company, product, null, harvest)` and then, under that lock, sums `covered`, the line quantities of this closing's cover entries of the product in the harvest that are not reversed (ADR 0052 A7.1 R1); `remaining = min(N − covered, max(−quantity, 0))`, floored at 0, where `N` is the closing's negative and `quantity` the locked balance. Nothing left answers `negative_cover_settled`; a quantity above `remaining` answers `negative_cover_exceeds`. The entry is refused whole, never cut down or split, and nothing is written. Two cover entries at once (and a reversal of one) serialize on the row lock, so together they never pass the remainder; a reversed cover entry (possible only after a reopening) gives its quantity back. A deeper negative left by later movements is a new negative for the next closing's choice, never covered through this path.
- The entry is a manual increase `Adjustment` (origin `Manual`) whose header stores `covers_closing_id`, set only here and never changed: `finance` ignores it, the stored closing does not change, and its reversal is a manual reversal (refused while the harvest's closing is in force). The other entries into a closed harvest (a purchase, a correction, a plain increase adjustment, an imported ticket) stay uncapped.
- Its audit `after` carries `covers_closing_id` and `negative_cover_remaining` (the locked `remaining` before the entry).

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `insufficient_stock` | 422 | Saldo insuficiente. ("Saldo insuficiente no estoque da companhia." when the origin is the company's own stock: outside `Grain`, or a flow that is `Never` for it) | a movement that would make a balance negative where that is not allowed (see Negative balances in `docs/stock-balances.md`); with `field` `lines.<n>.quantity` and `balance` (below) |
| `negative_balance_unconfirmed` | 422 | O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo. (for a product outside `Grain`: "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo."; for the company's own grain stock, #145, N12 (approved by the user on 2026-12-18) "O estoque da companhia não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.", and sem safra, N13 (approved by the user on 2026-12-18) "O estoque da companhia não tem essa quantidade no saldo sem safra. Se lançar assim, o saldo dele fica negativo.") | a manual `Exit`, a `Correction` transfer origin, or a decrease `Adjustment` of a partner's balance (any product) or of the company's own balance of a `Grain` product (#145) that would leave the balance below zero, without `confirm_negative_balance: true` (decided by the repository inside the transaction); with `field` and `balance` (below; `owner_id` null for the company). For the company's grain stock it replaces `insufficient_stock` |
| `negative_cover_not_chosen` | 422 | Este fechamento não tem saldo negativo de {produto} para cobrir com entrada. | see Cover entry |
| `negative_cover_exceeds` | 422 | A entrada de {quantidade} sc passa do que falta cobrir do saldo negativo de {produto} na safra {safra}: {restante} sc. Lance no máximo {restante} sc. (without `stock_balance:read`: "A entrada de {quantidade} sc passa do que falta cobrir do saldo negativo de {produto} na safra {safra}.") | see Cover entry; `field` `lines.0.quantity`; for the owner or a member with `stock_balance:read`, `balance` (`current` the locked balance, `resulting` what the entry would leave), omitted for anyone else (ADR 0052 A7.1 R2). Sacas of 60 kg with two decimals, pt-BR: `{quantidade}` rounded half up, `{restante}` rounded down to 0,01 sc; when the excess is below 0,01 sc both figures are in kg with three decimals and the unit "kg" (R3). Without a harvest name the clause " na safra {safra}" is left out |
| `negative_cover_settled` | 422 | O saldo negativo de {produto} na safra {safra} já foi coberto. Não há mais entrada a lançar por este fechamento. | see Cover entry; `field` `covers_closing_id` and `balance` as above |

On both codes from `POST /movements`, `error.balance` is `{ index, line, product_id, owner_id, harvest_id, unit, current, resulting }` (ADR 0031 D3): `index` 0 on this route, `line` 0 for the origin, `harvest_id` null for "sem safra", quantities in the product's smallest unit, and `current`/`resulting` only for the owner or a member with `stock_balance:read` (`null` otherwise). The audit record of a movement that left a balance below zero by a confirmation carries `after.negative_balance_confirmed: true` (no channel key: the audit actor tells the screen from the assistant). A flag that was not needed is ignored and not marked.

The other codes are in Errors in `docs/products-and-harvests.md` and `docs/transfers-and-reversals.md`.

A product, harvest, or partner that doesn't exist where the request says answers 404 `not_found`. A destination company that doesn't exist, or where the user lacks `movement:create`, answers 403 `forbidden`, so the answer never tells whether a company exists.

A movement whose line would take a balance's quantity or value past the largest number a `BIGINT` holds writes nothing and answers 422 `invalid` on that line's quantity (`lines.<index>.quantity`; for `reverse`, the index of the reversal's line).

## Audit

Every movement's `ActionPerformed` (`inventory.movement.<usecase>`, see Audit in `backend/docs/gateways-and-audit.md`) has the movement in `after`, with its lines:

- `personal_fields` is `["/reason"]`: the reason is free text the user types, and may name people.
- `after.negative_balances` lists the balances the movement left below zero (`company_id`, `product_id`, `owner_id`, `harvest_id`, `quantity`), empty when none: the audit of who made a balance negative.
- `subject_ids` are the partners it names: the owners of its lines, in either company, and the buyer (`counterparty_id`), so a partner's purge anonymizes them.

## Tables

| Table | Description |
|---|---|
| `inventory.movements` | the ledger's headers; `covers_closing_id` (nullable, ADR 0052 A7.1 M-I6: the closing a cover entry covers, `CHECK movements_covers_closing_shape` only on a manual adjustment, partial index `(company_id, covers_closing_id)`);  rows are only inserted, and deleted only by the company purge; `origin` and `origin_id` (`NULL` only for `manual`), with a `CHECK` tying the origin to the kind (`field_application` added with `exit`; `grain_debt` with `transfer` and `ticket_residue` with `entry`, ADR 0046 M-I2: each widening only widens it, and M-I2 checks the three CHECKs' catalog text before widening them `NOT VALID`, validated by the next migration; a later widening of `movements_origin_check`, `movements_origin_kind_check` or `movements_transfer_purpose_check`, such as #128 S3 adding `shareholder_debt_charge`, must accept the text M-I2 left, with `grain_debt`, `ticket_residue` and `debt_waived`, as its "before" text); `CHECK` constraints tying `transfer_purpose`, `reason`, `counterparty_id`, and `used_in_harvest_id` to the kind; unique `origin_id` among the `purchase`, the `reversal` and the `grain_debt` origins (partial unique indexes; `movements_grain_debt_key` built `CONCURRENTLY`); indexes on `(company_id, occurred_at)`, `(origin, origin_id)`, and `used_in_harvest_id` |
| `inventory.movement_lines` | one row per balance a movement changes; primary key `(movement_id, line)`, where `line` is 1 for the origin and 2 for a transfer's destination; `CHECK (quantity <> 0)`; indexes on `(company_id, product_id)`, `owner_id`, and `harvest_id` |
