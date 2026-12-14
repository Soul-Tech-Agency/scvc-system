# ADR 0046: Inventory matches reality (#127, slices S1 to S5)

**Status:** proposed (2026-12-14 night, America/Sao_Paulo), Software Architect. Track **Full** (stock ledger, money, owner-only writes, events between three modules, migrations). Reviews needed: Database Architect (D2, D5, D7, D9), Code Reviewer, QA [Security] (D3.4 owner gate, D3.6 preview token, D8 company isolation and assistant).
**Spec:** `docs/product/features/inventory-reality.md` rev 3 (`agent/po-inventory` @ `48711267`): AC-1 to AC-23a, decisions Q-1 to Q-27, the night decisions (quirera in grain, S1's opening quantity, sócio fees always), open Q-30. **Not here:** S6/S7 (blocked by Q-18), the data fixes DF-1..DF-8 (operational runs, AC-32..AC-35; D10 only states what they need from this design).
**Screens:** `frontend/docs/design/screens/inventory/grain-debts.md`, `grain-debt-actions.md`, `cleaning-residue.md`, `screens/weighing/owner-vs-destination.md` (`agent/ux-inventory` @ `8b922c39`); their questions are answered in D11.
**Aligned with:** ADR 0042 amendment #140 "Não cobrar" (`agent/arch-alloc` @ `11f0925d`: reason 10–200, owner only, preview with an HMAC token, reversal with a reason, `find_negative_partner_balances` of A5, slice I-K8 on `agent/ik8`); #128 sócio current account (`agent/po-socio` @ `ccbdfac6`: D-7, AC-15..AC-19, AC-30, AC-33, G-2, G-3); ADR 0013 and ADR 0031 (negative balances), ADR 0032 (manual reversals), ADR 0034 (W1 shortfall), ADR 0008 (ticket redo). The #129 period close (ADR 0045, written in parallel) decides how a closed month blocks stock movements; every write here is a stock movement and follows it with no special case.
**Route contracts:** [0046-inventory-reality.openapi.yaml](0046-inventory-reality.openapi.yaml).
**Privacy:** no production names, ids or figures; partners are P1, P2, S1 as in the spec.

## Context

The stock does not match the warehouse (spec findings F1–F7). Five decided changes fix the causes: the depositor (not the carrier) is the owner of an outbound load (S1); a partner's negative balance is a grain debt that the company charges, waives or settles with grain (S2–S4); the impurity removed by cleaning enters the company's own stock as residue (S5). Each one crosses modules: `weighing` decides what a ticket sends, `inventory` owns the ledger, `finance` turns movements into sales and titles. Ports only read; every cross-module write is an event (`backend/docs/events-and-queries.md`).

## D1. Where each decision lives

| Decision | Owner module | Why |
|---|---|---|
| Charge, waive, offset a grain debt | `inventory` (new use cases) | each is one stock transfer whose refusal (own stock short, debt smaller than asked) must be synchronous and atomic with the balances (AC-10: "nothing is written"); `finance` prices it from the event, as it already prices every `Sale` transfer |
| The typed price of a charge | travels in `MovementRegistered` (new optional field) | `finance` stays the only module that creates sales and titles; `inventory` never computes money, it carries one number the user typed, as it carries `counterparty_id` |
| A sócio's conversion into R$ (#128 S3) | `inventory` moves the grain, `finance` posts the ledger debit from the event | same shape as a charge; `finance` never guesses a sócio from a `Sale` (D3.7) |
| "Não é depositante" and "Dono a confirmar" | `weighing` | it decides when a ticket is complete |
| The impurity mark | `weighing` (`DiscountAlias.impurity`) | discounts are weighing's |
| The residue product of each grain | `inventory` (`products.residue_product_id`) | a product setting; `weighing` never needs to know it |
| The residue movement | `inventory`, a movement of its own in the ticket's posting transaction | C-10 (D7) |

## D2. Ledger vocabulary (additive)

### D2.1 `MovementOrigin`

| Variant | `origin` | `origin_id` | Kinds | Reversible by |
|---|---|---|---|---|
| `GrainDebtAction(action_id)` | `grain_debt` | `inventory.grain_debt_actions.id` | `Transfer` (purposes `Sale`, `DebtWaived`, `Correction`; `ShareholderDebtCharge` from #128 S3) | D3.8 |
| `TicketResidue(ticket_id)` | `ticket_residue` | the `weighing` ticket | `Entry` (one line: the company's own stock of the residue product) | only with its ticket (D7.4); `POST /movements/{id}/reverse` answers `movement_not_reversible` |

`grain_debt`: unique `origin_id` (partial unique index, as `purchase`). `ticket_residue`: not unique (a ticket is posted, reversed and posted again).

### D2.2 `TransferPurpose` (`shared_kernel`)

| Variant | Stored | Lines | `finance` |
|---|---|---|---|
| `DebtWaived` | `debt_waived` | the company's own stock → a partner, same product and harvest; only from the waive use case | nothing (step 6) |
| `ShareholderDebtCharge` | `shareholder_debt_charge` | as `Sale`; only from the sócio conversion | a debit in the sócio's ledger (#128 S3). **Added only by #128 S3** (value, CHECK widening and `finance` branch in that slice); reserved here so the contract is fixed |

`POST /movements` (and its batch) refuses `transfer_purpose` `debt_waived` / `shareholder_debt_charge` with `invalid` on `transfer_purpose` ("Use a tela Dívidas de grão para esta operação."). A test enumerates the writers: only D3's use cases write origin `grain_debt`, and only D7's write `ticket_residue`.

### D2.3 `MovementRegistered` (payload only grows, `#[serde(default)]`)

| New field | Type | Set when |
|---|---|---|
| `grain_debt_action_id` | `Option<Uuid>` | origin `grain_debt` (and its reversal: the reversed movement's) |
| `price_per_sack` | `Option<i64>` (cents) | a charge (`Sale`) or a sócio conversion; `None` otherwise |
| `residue_of_ticket_id` | `Option<Uuid>` | origin `ticket_residue` (and its reversal). **`source_ticket_id` stays `None` on these**, so `finance`'s W1 shortfall levelling (step 6) never counts a residue entry as a ticket entry (invariant R-6) |

## D3. Grain debts (S2–S4)

### D3.1 The debt

A grain debt is a partner's balance `(owner_id, product_id, harvest_id)` with `quantity < 0`; its open quantity is `−quantity`. It has no id and no table of its own: it is read live from `inventory.stock_balances`. Each decision on it is an **action**: one row of `inventory.grain_debt_actions` plus one transfer (origin `grain_debt`). The list includes the negative balances of **every product** (designer Q-D1, recommended (a)); which actions a row offers is computed by the API (`actions`, D3.9).

### D3.2 Table `inventory.grain_debt_actions` (new, inserted only, never updated except the reversal columns)

| Column | Type | Rule |
|---|---|---|
| id | `uuid` PK | |
| company_id | `uuid` | the active company; composite FKs below use it |
| kind | `text` | `charge`, `waive`, `offset` (`shareholder_charge` added by #128 S3, by content) |
| owner_id | `uuid` | the partner of the debt |
| product_id | `uuid` | FK `(company_id, product_id)` → `products` |
| harvest_id | `uuid` NULL | the debt's harvest; FK `(company_id, harvest_id)` → `harvests` |
| from_harvest_id | `uuid` NULL | `offset` only: the harvest (or `NULL` = sem safra) the grain came from; CHECK `kind = 'offset' OR from_harvest_id IS NULL`; for `offset`, CHECK `from_harvest_id IS DISTINCT FROM harvest_id` |
| quantity | `bigint` | grams, `> 0` |
| price_per_sack | `bigint` NULL | cents, `> 0`, capped as every money input; CHECK `(kind IN ('charge','shareholder_charge')) = (price_per_sack IS NOT NULL)` |
| due_on | `date` NULL | `charge` only (Q-A1, D11; dropped from the contract if the user answers (b)) |
| board_price_shown | `bigint` NULL | `charge`: the "Lousa de hoje" the dialog showed (AC-11 audit), as sent by the client, display only |
| reference_board_price_id | `uuid` NULL | `waive`: the lousa entry in effect at the waiver (Q-5 (a)), read server-side; `NULL` when none |
| reference_price_per_sack | `bigint` NULL | `waive`: a copy of that entry's price (a later lousa never changes it) |
| reason | `text` NULL | `waive` only: required, trimmed, 10..200 characters, no control character (D3.4); CHECK as #140's `offsets_not_charged_reason_check` (same character class and trim, fixed by the DBA at build) |
| movement_id | `uuid` | the transfer; unique; FK `(company_id, movement_id)` → `movements` |
| created_by | `uuid` | the user |
| created_at | `timestamptz` | |
| reversal_movement_id | `uuid` NULL | set in the reversal's transaction; FK → `movements` |
| reversed_by | `uuid` NULL | |
| reversal_reason | `text` NULL | `waive` reversal: 10..200, same CHECK; other kinds: NULL |

CHECK `(reversal_movement_id IS NULL) = (reversed_by IS NULL)`. Indexes: `(company_id, created_at DESC, id DESC)` for the history; `(company_id, owner_id, product_id, harvest_id)`. Purge: the company purge deletes the rows before the movements; a partner purge anonymizes `reason` and `reversal_reason` through the audit `personal_fields` path only (rows keep the partner id as history, as movements do).

### D3.3 Charge ("Cobrar", S2; AC-8 to AC-11)

`POST /grain-debts/charge` `{ owner_id, product_id, harvest_id, quantity, price_per_sack, expected_open_quantity, board_price_shown?, due_on? }`. Who: owner or `movement:create` (Q-8 (a)); users and assistant connections only, an integration key 403.

Checks before any write, in order: body (`quantity` > 0, `price_per_sack` > 0 and within the money cap, `due_on` not before today when given); the partner exists in the company (`PartnerDirectory`, 404), the product exists and is not removed (404), the harvest is the company's and of the product's crop (404); the product is `Grain` (422 `grain_debt_charge_not_grain`, "Só dívidas de grão são cobradas em dinheiro."); the product is not a residue product of any grain (422 `residue_debt_grain_only`, "A quirera é cobrada em grão, nunca em dinheiro.", night decision); the partner is not a sócio (`ShareholderDirectory`, 422 `shareholder_debt_in_account`, "A dívida de sócio é cobrada na conta corrente dele."; AC-15).

The write, one transaction (the repository, in the existing key order with `None` first):
1. lock the partner's balance row `FOR UPDATE`; when its open quantity differs from `expected_open_quantity` → 409 `grain_debt_changed` ("Esta dívida mudou desde que você abriu. Atualize e tente de novo."); when the balance is not below zero → 404 `grain_debt_not_found` ("Esta dívida já foi resolvida."); when `quantity` > the open quantity → 422 `grain_debt_exceeded` ("A quantidade passa da dívida em aberto: {x} sc.", `field: quantity`);
2. the `Sale` transfer: origin line = the company's own stock, same product and harvest, policy `Never` (AC-10: 422 `insufficient_stock` with the spec's text "O estoque da companhia não tem {x} sc de {produto} em {safra} para cobrir esta dívida. Registre as entradas que faltam ou compre o grão antes de cobrar." and `error.balance`); destination line = the partner, a **bounded increase** (`UPDATE … SET quantity = quantity + $q WHERE … AND quantity + $q <= 0`; no row → `grain_debt_exceeded`), so an action never takes a partner above zero, whatever runs at the same time;
3. the action row, the `ActionPerformed` (`inventory.grain_debt.charge`), `MovementRegistered` with `grain_debt_action_id` and `price_per_sack`, all in the same commit.

`finance` (step 3, new branch): a `Transfer` `Sale` with `price_per_sack: Some(p)` creates the `Sale` to the partner **priced at `p` with no `withdrawal_markup_per_sack`**, `Priced` at once, its receivable = `round_half_up(quantity_grams × p / 60_000)`, due `due_on` when the event carries it (D11 Q-A1) else its date (the rule already written in `stock-and-pricing.md`). A `Sale` transfer without the field keeps today's lousa-plus-markup pricing. The event carries `due_on` as one more optional field when Q-A1 is (a).

### D3.4 Waive ("Não cobrar", S3; AC-12, AC-13; #140 AC-24..AC-26)

Aligned with #140 A2: owner only, one balance at a time, preview then register with a token, reason 10..200, reversible by the owner with a reason.

- `POST /grain-debts/waive/preview` and `POST /grain-debts/waive`, same body `{ owner_id, product_id, harvest_id, quantity, reason, expected_open_quantity }`, the register adds `preview_token`. No date field: the movement is dated now (designer Q-A3 agreed).
- **Who:** `require_user` (integration key 403), then the caller is an **owner of the active company** (`Actor` role, as #140 A2.2 step 1), else 403 `forbidden` with the body unread. No permission grants it. A request with an `assistant_connection_id` on the **register** gets 403; the **preview** is `full_read` and answers `preview_token: null` to it (#140 A12.4).
- **Body:** `reason` trimmed (Unicode spaces included, #140 A11.1), 10..200, no control character: `invalid` on `reason` "Escreva o motivo para não cobrar (pelo menos 10 caracteres)." (#140's text; the spec's "Informe o motivo para deixar de cobrar (mínimo 10 caracteres)." is replaced by the shared one, D11 Q-D4). `quantity` > 0.
- Existence checks as D3.3 (404). Any product category may be waived (grain, residue, other).
- **Preview answer:** the debt (names, open quantity), `quantity`, `open_after`, the company's own balance now and after (`own_balance_before`, `own_balance_after`, read live; `own_stock_sufficient: false` when short, the register will refuse), `reference_price_per_sack` and `reference_value` (the lousa in effect now for the product, `BoardPriceDirectory`; `null` when none, D3.10), the reason as it will be stored, `preview_token`, `expires_at`.
- **Token:** #140 A11.5's construction with its own HKDF label `grain-debt-waive-preview`: HMAC over `company_id ‖ actor_id ‖ channel ‖ owner_id ‖ product_id ‖ harvest_id ‖ partner balance ‖ own balance ‖ quantity ‖ normalized reason ‖ reference_board_price_id ‖ expires_at` (15 min). The register recomputes it from the rows **under the locks**; a different, expired, other-actor or non-`session` token → 409 `preview_stale`.
- **The write:** as D3.3 steps 1–3, purpose `DebtWaived`; the own-stock refusal text (designer Q-A2, D11): "O estoque da companhia não tem {x} sc de {produto} em {safra} para absorver esta perda. Registre as entradas que faltam antes de não cobrar."; the action row with `reason` and the reference price; audit `inventory.grain_debt.waive`. `finance` writes nothing (step 6; a test).
- **Reverse:** `POST /grain-debts/waivers/{action_id}/reverse` `{ reason }`: owner only (same gate, assistant `closed`), reason 10..200 ("Escreva o motivo do estorno (pelo menos 10 caracteres)."). One transaction: the `Reversal` of the transfer (own stock +q, partner −q; the partner line is `Always`, D3.8), the action's `reversal_movement_id`, `reversed_by`, `reversal_reason`; audit `inventory.grain_debt.waive_reverse`. Already reversed → 422 `movement_not_reversible` (`already_reversed`). The generic `POST /movements/{id}/reverse` on a `debt_waived` movement answers `movement_not_reversible` with `error.reason` `use_grain_debt_route` ("Estorne este «Não cobrar» na tela Dívidas de grão.").

### D3.5 Offset with another harvest ("Abater", S4; AC-14)

`POST /grain-debts/offset` `{ owner_id, product_id, harvest_id, from_harvest_id, quantity, expected_open_quantity }`; owner or `movement:create`. Grain products only (a product outside `Grain` has no harvests: 422 `grain_debt_offset_not_grain`). `from_harvest_id` ≠ `harvest_id`, a harvest of the product's crop or `null` (sem safra). One `Correction` transfer of the same owner, origin line `from_harvest_id` with policy **`Never`** (the source balance never goes below zero: `insufficient_stock` "O saldo de {safra} mudou e já não tem {x} sc. Atualize e tente de novo."), destination line the bounded increase of D3.3. Same 404/409/422 of D3.3 step 1. Audit `inventory.grain_debt.offset`. Sócios too (AC-15).

### D3.6 Debt covered by any other entry (AC-14, "Quitada com grão" with no action)

A delivery into the debt's own harvest (a ticket `Entry`, a `Correction` from another partner, a `Purchase` reversal, any increase) already nets the balance. To show it in the history without recomputing balances, the repository records on the line the part of the increase that covered a negative balance: new nullable column `inventory.movement_lines.debt_covered BIGINT` (CHECK `debt_covered IS NULL OR debt_covered > 0`), set when an increase of a **partner** line starts below zero: `debt_covered = min(q, −before)` (the increase statement already returns the new quantity: `before = after − q`). Written for every origin except `grain_debt` (those are already actions). **No back-fill**: lines written before the release have `NULL`, so the history of deliveries begins at the release.

### D3.7 Sócio conversion (#128 S3) — contract only, built with #128

Answer to #128 C-6 and #127 AC-15: **the conversion moves the company's own stock** (one transfer own → sócio, purpose `ShareholderDebtCharge`, origin `grain_debt`, kind `shareholder_charge`, `price_per_sack` typed), so the debt is closed in the ledger exactly as a charge closes it and physical stock still adds up; AC-10 applies (own stock short → `insufficient_stock`; see question P-1 in D12). It is always the **whole** open quantity of one product and harvest (#128 Q-1), so `quantity` must equal `expected_open_quantity` (`invalid` otherwise). `finance` posts the ledger debit from the event (#128 AC-16) and reverses it on the movement's reversal (AC-18). Route `POST /grain-debts/shareholder-charge` (+ `/preview`), owner only, built in #128 S3; until then the charge route answers `shareholder_debt_in_account` for a sócio and nothing else exists. P-1 (#128) gates its use in production.

### D3.8 Reversals and the negative policy

`enterprise::stock_policy::negative_policy` gains, and stays the only place deciding:

| Movement | Line | Policy |
|---|---|---|
| a `grain_debt` transfer | origin line (own stock for charge/waive, source harvest for offset) | `Never` |
| a `grain_debt` transfer | destination line (the partner) | bounded increase (`quantity + q <= 0`), not a policy of decrease |
| the `Reversal` of a `grain_debt` transfer | the partner line (it recreates the debt the action settled) | `Always` |
| the `Reversal` of a `ticket_residue` entry | the company's own line | `Always` (#127 Q-13 (a), D7.4) |
| everything else | | unchanged |

Reversal routes: charge (`Sale`) and offset (`Correction`) by `POST /movements/{id}/reverse` (owner or `movement:create`, assistant `write` as today; for the offset this widens `Movement::reversibility`: a `Correction` with origin `grain_debt` is reversible); `finance` cancels the charge's sale and removes its unsettled receivable, or marks it `Reverted` when settled (step 5, unchanged; designer Q-D6 answered). Waive: D3.4's own route. A reversal writes the action's reversal columns in the same transaction (generic route included: the repository updates `grain_debt_actions` when the reversed movement's origin is `grain_debt`).

### D3.9 Reads

- `GET /grain-debts` (owner or `stock_balance:read`): the company's negative partner balances through `find_negative_partner_balances` (#140 A5, slice I-K8), filters `product_id`, `owner_id`, `harvest_id`, ordered by open quantity desc then owner name, paginated. Each row: owner (`owner_name`, `owner_is_shareholder`), product (`product_name`, `category`, `unit`, `is_residue`), harvest, `open_quantity` (grams, positive), `status: open`, and `actions: { charge, offset, waive }` computed for the caller **and** the row (charge: grain, not residue, not sócio, caller may; offset: grain, caller may; waive: caller is owner). The server still checks every write.
- `GET /grain-debts/summary`: per product with an open debt **or** a negative company-wide total: `open_quantity` and `system_total_quantity` (the signed sum of every balance of the product in the company, own included, all harvests; AC-7), ignoring the list filters.
- `GET /grain-debts/history` (owner or `stock_balance:read`): the actions (`charged`, `waived`, `paid_with_grain`) plus the covered lines of D3.6 (`paid_with_grain`, `source: delivery|correction`, with `ticket_id`/`ticket_code` when the line's origin is a ticket), filters `from`, `to`, `product_id`, `owner_id`, `action`; each entry carries `reversed: { at, by_name, reason } | null`. A charge carries `price_per_sack`, `value` and `title_id` (`finance::find_sale_titles_by_movement` through a new `SaleDirectory` port; `null` until the event is applied). A waiver carries `reason` (D8.2), the reference price and `reference_value` = `round_half_up(quantity × reference_price / 60_000)` for grain, `null` without a lousa. The `waived` filter with its totals is #140 AC-32's "Dívidas perdoadas" report (designer Q-D5: the tab now, an export later).

### D3.10 Ports added to `inventory`

| Port | Method | `app` implements with |
|---|---|---|
| `ShareholderDirectory` | `shareholder_ids(company_id) -> HashSet<Uuid>` | new `finance::find_shareholder_ids` (Settings `shareholder_ids`) |
| `BoardPriceDirectory` | `in_effect(company_id, product_ids, at) -> HashMap<Uuid, { board_price_id, price_per_sack }>` | new `finance::find_board_prices_in_effect` |
| `SaleDirectory` | `titles_by_movement(company_id, movement_ids) -> HashMap<Uuid, Uuid>` | new `finance::find_sale_titles_by_movement` |
| `TicketDirectory` | `parties(company_id, ticket_ids)` (D6) | new `weighing::find_ticket_parties` |

The lousa is read **before** the transaction (a lousa registered in the same second may be missed; it is a reference value only).

## D4. The own-stock rule, residue and the data fixes

- Charge, waive and conversion take from the company's own balance of the **same product and harvest**, `Never` below zero (Q-6 (a)). Missing history is registered first (an `Entry`, through the data fixes), never by letting own stock go negative.
- **Quirera (#140 W-4):** the residue debts of the other partners (about 107 sc) can be waived only after residue enters the company's own stock: S5 (D7) for new tickets, and DF-7 for the past. This design supports #140 W-4 (a) with no extra mechanism.
- **DF-7's target (finding, for the user and the PO):** the physical count is the **total** in the warehouse. The system's total of a residue product is own + Σ partners (negative ones included). So DF-7 must bring the company's own residue balance to `physical count + Σ |partners' negative residue balances|` (today 299 sc), not to the count itself; otherwise the system total is 299 sc below the warehouse and every later waiver makes it worse. The same holds for grain (AC-7's "Estoque total no sistema" is the figure to compare with a physical count). Question D12 Q-7.
- A waiver or a charge never changes a product's total in the system: it moves grain between own and partner. A test asserts the total before and after.

## D5. Owner vs destination (S1; AC-1 to AC-5)

### D5.1 The mark

`weighing.participant_aliases.not_depositor BOOLEAN NOT NULL DEFAULT false`; CHECK `NOT not_depositor OR partner_type = 'producer'`; CHECK `NOT (not_depositor AND own_stock)` (designer Q-S1: refused). `PATCH /participant-aliases/{id}` takes `not_depositor` (owner or `participant_alias:update`); on a non-producer alias 422 `not_depositor_not_producer` ("Só um código de produtor pode ser marcado como não depositante."); on an `own_stock` alias, and linking a marked alias to `own_stock`, 422 `not_depositor_own_stock` ("Este código está ligado ao estoque da companhia, que é o dono do grão."). `save` locks the alias `FOR UPDATE` (as `no_stock`); `register` and correction read it `FOR SHARE`. Same value again: no change, no audit. The list takes `not_depositor` as a filter and answers it.

### D5.2 The wait

A ticket's links are complete (`Ticket::stock_readiness`) when, as today, the product alias is linked and the `Producer` alias is linked or `own_stock`, **and**, for an `Outbound` ticket, the `Producer` alias is not `not_depositor`. The reasons are computed, never stored: `awaiting_reasons: [missing_product | missing_producer | owner_to_confirm]` on every ticket answer (`[]` unless `awaiting_links`). `GET /tickets?awaiting_reason=owner_to_confirm|missing_link` filters (`missing_link` = the two others), so the strip's counts never overlap. Inbound tickets are never held by the mark (AC-3). `RequestTicketStockUseCase` (every minute) applies the same predicate: a ticket whose `Producer` was corrected (or whose alias was unmarked) goes to `Requested` at the next run, oldest first. **Unmarking therefore releases the waiting tickets automatically** (designer Q-S2; question D12 Q-3 recommends accepting it). A ticket already `Requested` or `Posted` when the mark lands is not touched (as links); AC-4's revert-correct-repost fixes it.

### D5.3 Alert

With `AWAITING_ALERT_MODE=immediate`, a ticket entering `AwaitingLinks` for `owner_to_confirm` is alerted like a missing link (designer Q-S3, recommended): `TicketAwaitingLinkDetected` gains `owner_to_confirm: bool` (default `false`); `notification` adds the sentence "O produtor está marcado como transportadora ou comprador: corrija o dono do grão." (proposed). The hourly mode counts it as any awaiting ticket. Question D12 Q-4.

### D5.4 Destination and carrier (AC-1, AC-5)

No new stored data: the ticket already holds the `Customer` and `Carrier` participants. New public query `weighing::find_ticket_parties(company_id, ticket_ids) -> { ticket_id, scale_code, customer: { partner_id, name }?, carrier: { partner_id, name }? }` (the linked partner's name through `party`, else the name as the ticket brought it). `finance`'s withdrawal reads and `inventory`'s movement reads use it through a `TicketDirectory` port: withdrawals answer `destination_name`, `carrier_name` (`null` → "—"); a movement with origin `ticket` answers `carrier_name` beside the existing `counterparty_name`. Batched per page (one call per list), active company only.

## D6. Company isolation

- Every route reads and writes only the active company; every id in a body or query (`owner_id`, `product_id`, `harvest_id`, `from_harvest_id`, `residue_product_id`, `action_id`) is checked in that company and answers 404 otherwise; composite FKs `(company_id, …)` on every new reference (D3.2, D7.1). No route takes a company id.
- `find_negative_partner_balances`, the summary and the history filter by `company_id`; the ports take an explicit `company_id` and filter by it (`backend/docs/events-and-queries.md`).
- A transfer between companies is never a grain-debt action (both lines in the active company; a test).
- Tests (invariant GD-11): every route with ids of another company answers 404 and writes nothing; the lists of company A never show company B's balances or actions.

## D7. Residue from cleaning (S5; AC-16 to AC-23a; resolves C-10)

### D7.1 Settings

`inventory.products.residue_product_id UUID NULL`, FK `(company_id, residue_product_id)` → `products (company_id, id)`; CHECK `residue_product_id IS NULL OR residue_product_id <> id`. Rules (use case): only a `Grain` product has one; the residue product exists in the company, is not removed, is measured in kilograms (422 `product_not_in_kilograms`), is not the grain itself, and has no residue product of its own; if it is a `Grain` product it must be of the same crop (422 `residue_product_crop_mismatch`, so the entry can take the ticket's harvest). Removing a product that is some grain's residue product is refused (422 `product_is_residue_product`, "Este produto é o resíduo da limpeza de {grão}. Tire-o da configuração antes de remover.").
Routes (company kind `GrainMerchant` only, the existing kind gate): `GET /residue-settings` (owner or `product:read`) → one row per grain product; `PUT /residue-settings` `[{ grain_product_id, residue_product_id | null, version }]` (owner or `product:update`, designer Q-R1 recommended), one transaction, all or nothing, each row versioned by the product's `version` (409 `conflict`). Changing it moves no stock (designer Q-R2: the old balance stays in the old product). Audit `inventory.residue_setting.update` per changed product.

### D7.2 The impurity mark

`weighing.discount_aliases.impurity BOOLEAN NOT NULL DEFAULT false`; CHECK `NOT (moisture AND impurity)`. `PATCH /discount-aliases/{id}` takes `impurity` (owner or `discount_alias:update`); turning one on while the other is on → 422 `discount_mark_conflict` ("Um desconto não pode ser umidade e impureza ao mesmo tempo."). The list filters and answers `impurity`. No ticket changes when a code is marked (no back-fill).

### D7.3 What travels

- `TicketStockRequested` gains `impurity_grams: Option<i64>`: for an `Inbound` ticket, the sum of its discounts' grams on aliases marked `impurity` at request time, `Some` only when > 0; `None` for outbound and for old events.
- `PostTicketStockUseCase`, after its existing checks and in the **same transaction** as the ticket's movement: when `impurity_grams` is `Some`, the ticket's product is `Grain` and has a residue product that exists, is not removed and is in kg, it registers a **second movement**: `Entry`, origin `TicketResidue(ticket_id)`, `occurred_at` = the ticket's movement's, one line in the company's own stock of the residue product, `quantity = impurity_grams`, cost 0, `harvest_id` = the ticket line's harvest when the residue product is `Grain`, else `None`. Its `MovementRegistered` carries `residue_of_ticket_id` and **no** `source_ticket_id` (R-6). Otherwise no residue movement, and the answer says why.
- `TicketStockPosted` gains `residue: Option<{ movement_id, product_id, quantity_grams }>` and `residue_skipped: Option<"no_residue_product" | "residue_product_unavailable">` (both `None` when there was no impurity). The ticket's main posting never fails because of residue.
- `weighing.ticket_stock` gains `residue_movement_id`, `residue_product_id`, `residue_grams` (`BIGINT > 0`), `residue_skipped` (text), CHECK: the three residue columns all set or all `NULL`; set only while `posted` or `reversal_requested`; `residue_skipped` only while `posted`, `reversal_requested` or `reverted`. The ticket answer: `residue: { weight_kg, product_id, product_name, movement_id, would_go_negative } | null` and `residue_skipped`; `discounts[].impurity`. `would_go_negative` = the company's own residue balance is below `residue_grams` now (`StockDirectory.find_balances`, for the revert dialog's warning, AC-20).

### D7.4 Reversal and correction

- `TicketStockReversalRequested` gains `residue_movement_id: Option<Uuid>` (from `ticket_stock`). `ReverseTicketStockUseCase` reverses the main movement **and** the residue movement in one transaction; the residue reversal's own line is `Always` (D3.8), the only path where the company's own stock goes below zero. If the main reversal is refused, nothing is written (both). `TicketStockReversed` gains `residue_reversal_id`; `weighing` clears the residue columns; `repost` also clears `residue_skipped`.
- A correction and repost recomputes `impurity_grams` and posts a new residue entry (AC-21). ADR 0008's automatic redo follows revert/repost, so residue follows with no change there.
- **Database (DBA):** `stock_balances` CHECK `quantity >= 0 OR (owner_id IS NOT NULL AND value = 0)` is replaced, by content, with `quantity >= 0 OR value = 0` (`NOT VALID` then `VALIDATE`; a widening, every existing row passes). The guard for own stock stays in `negative_policy`; invariant R-3 enumerates every path and proves only the residue reversal reaches a negative own balance. The down migration refuses while an own-stock row is below zero.
- `GET /stock-balances?negative=true` includes the company's own negative rows (designer Q-R3: yes); `company_stock=true&negative=true` returns them; `find_negative_partner_balances` stays partners-only.

### D7.5 Sales of residue and residue debts

- An outbound residue ticket with `own_stock` is an own-stock exit, as any product (AC-22): `finance` makes it a sale **only if the residue product is `Grain`** (step 1 ignores other categories). See question D12 Q-6 (production check).
- A partner's negative residue balance is a grain debt (D3): listed, waived per balance with a reason, offset across harvests when it is `Grain`, **never charged in money** (`residue_debt_grain_only`). How it is paid in grain is Q-30: with the recommended (a) (quirera kg for kg), a delivery of the residue product under the partner (an inbound ticket of that product) nets it with no new mechanism; (b) and (c) would need a new two-product movement and are not designed here.
- S1's 192 sc of quirera "go to his sócio account" (#128 G-3, AC-33): the account shows them in sacas through `find_negative_partner_balances`; `inventory` changes nothing for it.

## D8. Audit, privacy, assistant

### D8.1 Audit

| Action | `after` | `personal_fields` | `subject_ids` |
|---|---|---|---|
| `inventory.grain_debt.charge` | the action, the movement with its lines, `price_per_sack`, `board_price_shown`, `due_on` | — | owner |
| `inventory.grain_debt.waive` | the action, the movement, the reference price, `reason` | `/reason` | owner |
| `inventory.grain_debt.waive_reverse` | the action, the reversal, `reversal_reason` | `/reversal_reason`, `/reason` | owner |
| `inventory.grain_debt.offset` | the action, the movement | — | owner |
| generic reverse of a charge or offset | as `inventory.movement.reverse` today, plus `grain_debt_action_id` | `/reason` | owner |
| `inventory.residue_setting.update` | product, before/after residue product | — | — |
| `weighing.participant_alias.update`, `weighing.discount_alias.update` | today's, with the new field | as today | as today |

The waiver records set `read_permission = stock_balance:read` (the same audience that sees the reason on the screen). Reasons never go to logs or spans (#140 A12.3).

### D8.2 Who sees the reason

`reason` and `reversal_reason` are answered on the history to whoever may read it (owner or `stock_balance:read`), as #140 A12.3 answers a title's reason to whoever reads the title (Z-4). They are not in `inventory.movements.reason` (the waiver's movement carries the fixed text "Dívida de grão não cobrada", so the movement list never shows free text).

### D8.3 Assistant classes

| Operation | Class |
|---|---|
| `inventory_grain_debt_list`, `inventory_grain_debt_summary` | `read` |
| `inventory_grain_debt_history` | `full_read` (reasons) |
| `inventory_grain_debt_waive_preview` | `full_read` (allow-listed POST, owner check on the actor, `preview_token: null`) |
| `inventory_grain_debt_charge`, `_offset`, `_waive`, `_waive_reverse` | `closed` (money or owner decisions; an enricher would be a later slice) |
| `inventory_residue_settings_get` / `_put` | `read` / `closed` |
| `weighing_participant_alias_update`, `weighing_discount_alias_update` | unchanged classes (new fields) |
| `inventory_movement_reverse` | unchanged (`write`); refuses `debt_waived` movements (D3.4) |

An integration key gets 403 on every grain-debt write.

## D9. Migrations (all additive; widenings by content)

| # | Module | Migration | Content | Slice |
|---|---|---|---|---|
| M-I1 | inventory | `add_grain_debt_actions` | D3.2 table, FKs, CHECKs (reason CHECK with #140's class), indexes | G1 |
| M-I2 | inventory | `widen_movement_origins` | the origin/kind CHECK gains `grain_debt` (with `transfer`) and `ticket_residue` (with `entry`), the `transfer_purpose` CHECK gains `debt_waived`; partial unique index on `origin_id` where `origin = 'grain_debt'`; `NOT VALID` → `VALIDATE`; content guard: read `pg_get_constraintdef` and accept only the known texts (as #140 A11.1/A11.11 G1), so the order with other widenings never matters | G1 |
| M-I3 | inventory | `add_movement_line_debt_covered` | D3.6 column and CHECK | G5 |
| M-I4 | inventory | `add_product_residue_product` | D7.1 column, composite FK `NOT VALID` → validated, CHECK | R1 |
| M-I5 | inventory | `widen_stock_balances_negative_check` | D7.4 replacement by content; down refuses while an own negative row exists | R3 |
| M-W1 | weighing | `add_participant_alias_not_depositor` | D5.1 column and CHECKs | O1 |
| M-W2 | weighing | `add_discount_alias_impurity` | D7.2 column and CHECK | R2 |
| M-W3 | weighing | `add_ticket_stock_residue` | D7.3 columns and CHECKs | R2 |
| M-F1 | finance | none for S2–S5 | the charge's sale uses existing columns (typed price, its `stock_movement_id`); the DBA confirms `sales.stock_movement_id` exists and is indexed for `find_sale_titles_by_movement` | G3 |

No existing row changes; every new column is nullable or has a default every existing row satisfies; no constraint narrows. #128 S3 adds `shareholder_charge` to M-I1's kind CHECK and `shareholder_debt_charge` to the purpose CHECK, by content.

## D10. What the data fixes need from this design (not run here)

- DF-8 (S1's opening quantity): one manual `Entry` (`POST /movements`, reason "Ajuste da conciliação com a planilha de {data}") into S1's corn balance, in the harvest the user names (question D12 Q-5); `finance` ignores an `Entry`. Run before any conversion (D3.7).
- DF-7: an `Adjustment` of the company's residue balance to D4's target, after M-I5 and R3 are in production; then #140 N5 waivers of the other partners' quirera can pass the own-stock check.
- DF-4 (Porto's loads under the carrier): AC-4's revert-correct-repost per ticket; mark the carrier's producer alias `not_depositor` **after** the fix run, so the reposts aren't held (or the correction sets the right producer first, which D5.2 accepts).

## D11. Designer questions answered (contract)

| Q | Answer |
|---|---|
| Q-D1 | every product listed; `actions` per row (D3.9) |
| Q-D2 | product wording; the API's `action` is `waived`, the screen says "Não cobrada" |
| Q-D3 | `owner_is_shareholder` on the row; the button stays disabled until #128's route exists |
| Q-D4 | reason 10..200 (#140 W-9 = 200, Z-3); the spec's 500 and "1 to" are superseded (question D12 Q-2 only to confirm) |
| Q-D5 | history tab `action=waived` with totals; export later |
| Q-D6 | `POST /movements/{id}/reverse` for charge and offset; the waive has its own route |
| Q-A1 | optional `due_on` in the contract; user question D12 Q-1 |
| Q-A2 | the adapted refusal text for "Não cobrar" (D3.4) |
| Q-A3 | no date: dated now |
| Q-A4 | the lousa shown is audited only (`board_price_shown`) |
| Q-S1 | refused (CHECK and 422) |
| Q-S2 | unmark releases at the next minute (D5.2); D12 Q-3 |
| Q-S3 | yes (D5.3); D12 Q-4 |
| Q-S4 | names as in the fragment: `not_depositor`, `awaiting_reasons`, `awaiting_reason`, `owner_to_confirm`, `missing_link`, `destination_name`, `carrier_name` |
| Q-S5 | yes, producer codes only (CHECK) |
| Q-R1 | owner or `product:update` |
| Q-R2 | no move |
| Q-R3 | yes |
| Q-R4 | stored on the grain product, edited on the page `/residue-settings` |
| Q-R5 | later |
| Q-R6 | the ticket's harvest when the residue product is `Grain`, else none |

## D12. Perguntas para o usuário (pt-BR)

1. **Q-1 (Q-A1). Vencimento da conta a receber criada ao cobrar uma dívida de grão.** (a) um campo "Vencimento" no diálogo, já preenchido com a data de hoje, que a pessoa pode mudar; (b) sem campo: vence no dia da cobrança. **Recomendação: (a)**: custa pouco agora e evita contas que já nascem vencidas quando o combinado é pagar depois.
2. **Q-2. Motivo do "Não cobrar" na dívida de grão: de 10 a 200 caracteres**, igual ao "Não cobrar" das contas (você escolheu 200 em 14/12). A especificação do #127 dizia até 500. **Recomendação: 200**, um só limite em todo o sistema.
3. **Q-3 (Q-S2). Ao desmarcar "Não é depositante", os tickets de saída que estavam esperando em "Dono a confirmar" entram sozinhos no estoque (em até um minuto), em nome desse código?** (a) sim, como já acontece quando se vincula um código; (b) não, cada ticket espera a correção de uma pessoa. **Recomendação: (a)**: é o comportamento que o sistema já tem para vínculos e não exige guardar uma trava por ticket. Atenção: desmarcar por engano lança esses tickets no nome errado, e a correção é desfazer e relançar cada um.
4. **Q-4 (Q-S3). O alerta de WhatsApp de ticket parado vale também para "Dono a confirmar"?** **Recomendação: sim**, a carga está parada do mesmo jeito; a mensagem ganha a frase "O produtor está marcado como transportadora ou comprador: corrija o dono do grão."
5. **Q-5 (DF-8). A quantidade de abertura do milho de S1 entra em qual safra?** **Recomendação: na mesma safra em que está a dívida dele**, para abater direto. Falta também o número (já pedido).
6. **Q-6. Como a quirera está cadastrada hoje (consulta só de leitura em produção, antes de construir o S5):** como "Grão" (milho) ou como outro tipo de produto? Isso muda duas coisas: se for "Grão", a quirera entra nos totais de milho da posição da safra e da capacidade de recebimento; se não for, a venda de quirera pela balança não gera conta a receber no financeiro (o financeiro só trata grão). **Recomendação:** fazer a consulta primeiro e trazer as duas opções com os números; nada muda em produção até você decidir.
7. **Q-7 (DF-7). A contagem física da quirera é o total do armazém.** Para o sistema bater com ela, o saldo da quirera da companhia precisa ficar em "contagem física + o que os parceiros devem de quirera" (hoje 299 sc), e não só na contagem física; senão o total do sistema fica 299 sc abaixo do armazém. **Recomendação: sim, ajustar assim.**
8. **P-1 (#128 C-6). A conversão da dívida de S1 em reais também tira o milho do estoque da companhia** (como qualquer cobrança), e por isso é recusada se o estoque da companhia não tiver o milho. Hoje a dívida de S1 é maior que o milho da companhia. **Recomendação: manter a recusa**: primeiro registrar a quantidade de abertura (DF-8) e as entradas que faltam; a conversão vem depois, e o estoque fica igual ao armazém. Alternativa (não recomendada): converter sem mexer no estoque, deixando o saldo de S1 negativo para sempre.
9. **Q-30 (já com o PO). Como a quirera devida é paga em grão.** Recomendação do PO: (a) quirera por quirera, quilo por quilo. **Do lado técnico, (a) não exige nada novo** (a entrega de quirera em nome do parceiro já abate o saldo); (b) e (c) exigem um movimento novo, de troca entre dois produtos.

## D13. Invariants (each a test)

| Id | Statement |
|---|---|
| GD-1 | A charge writes exactly one `Sale` transfer own → partner (same product and harvest), one action, one audit, one `MovementRegistered` with `price_per_sack`; `finance` creates a sale `Priced` at the typed price, **no markup**, receivable = `round_half_up(q × p / 60_000)` |
| GD-2 | Own stock short → 422 `insufficient_stock`, nothing written (no action, movement, balance change, audit, event) — for charge, waive and (later) conversion |
| GD-3 | No action takes a partner above zero or a source balance below zero, also with a concurrent delivery or a second action on the same debt (one 409/422, balances consistent; run many times) |
| GD-4 | Waive / waive reverse: a non-owner member, an integration key, an assistant connection → 403, nothing written; the preview on an assistant connection answers `preview_token: null` |
| GD-5 | A reason under 10 (after Unicode trim), over 200, or with a control character is refused by the use case and by the CHECK |
| GD-6 | A waiver: `DebtWaived` transfer, reference price recorded, `finance` writes nothing (no sale, title, withdrawal) |
| GD-7 | Preview → register with a changed balance, own stock, quantity, reason, actor or channel, or an expired token → 409 `preview_stale` |
| GD-8 | Charge refused for a sócio, a residue product, a non-grain product; offset refused for a non-grain product |
| GD-9 | Reversal of any action restores exactly the debt it settled (partner line may go below zero only here); a charge's reversal cancels the sale or marks it `Reverted`; a second reversal → `already_reversed`; a waiver only through its route |
| GD-10 | Only D3's use cases write origin `grain_debt` and purpose `debt_waived`; `POST /movements` with those purposes → `invalid` |
| GD-11 | Company isolation (D6) |
| GD-12 | A waiver or charge never changes the product's company-wide total |
| GD-13 | `debt_covered` = the part of an increase that covered a negative partner balance; `NULL` otherwise; never on own stock |
| R-1 | Inbound ticket with an impurity-marked discount and a residue product: two movements in one transaction; the partner gets the final weight; own residue + `impurity_grams` |
| R-2 | Moisture or unmarked discounts, outbound tickets, a grain without residue product: no residue movement (`residue_skipped` set when impurity existed) |
| R-3 | Only the reversal of a `ticket_residue` entry can leave an own-stock balance below zero (enumeration over `negative_policy`); a ticket revert reverses both movements or neither |
| R-4 | Correction and repost post the residue at the new weight; old events without `impurity_grams` post as before |
| R-5 | `moisture` and `impurity` never both (use case and CHECK) |
| R-6 | A residue `MovementRegistered` has `source_ticket_id = None`; W1 shortfall charges are unchanged by residue entries |
| R-7 | Residue settings: kg, not itself, same company, same crop when grain, no chain; removing a residue product refused |
| O-1 | An outbound ticket whose producer alias is `not_depositor` waits with `owner_to_confirm` and publishes nothing; inbound posts; the carrier's and buyer's balances never change |
| O-2 | `not_depositor` with `own_stock` or on a non-producer alias refused (use case and CHECK) |
| O-3 | Correcting the producer (or unmarking, per Q-3) sends the ticket at the next job run |

## D14. Slices (each ≤ 1 day; dependencies explicit)

| # | Slice | Owner | Size | Depends on |
|---|---|---|---|---|
| I-0 | Shared: `TransferPurpose::DebtWaived`; `MovementRegistered` (+3 fields, + `due_on`), `TicketStockRequested`/`Posted`/`ReversalRequested`/`Reversed` and `TicketAwaitingLinkDetected` fields; `finance` match arm for `DebtWaived` (step 6, nothing) | backend-dev **Integration** (`shared_kernel`) | ½ d | this ADR approved |
| G1 | M-I1, M-I2; `MovementOrigin::GrainDebtAction`, `TicketResidue` decode; `negative_policy` rows; reads `GET /grain-debts`, `/summary`, `/history` (actions only) | backend-dev `Owns: inventory` | 1 d | I-0, I-K8 |
| G2 | Charge use case and route, bounded increase, 409/422s, audit; ports `ShareholderDirectory`, `BoardPriceDirectory` (fakes) | inventory | 1 d | G1 |
| G3 | `finance`: typed-price branch of step 3, `find_shareholder_ids`, `find_board_prices_in_effect`, `find_sale_titles_by_movement` | backend-dev `Owns: finance` | ½ d | I-0; the finance lane free (after #140 N1 per the Maestro) |
| G4 | Waive preview/register/reverse (owner gate, HMAC token, reason CHECK), generic-reverse refusal, audit | inventory, top tier | 1 d | G2 |
| G5 | Offset; `Correction` `grain_debt` reversibility; M-I3 `debt_covered` and the covered lines in the history | inventory | 1 d | G2 |
| O1 | `weighing`: M-W1, alias update and filter, `stock_readiness`, `awaiting_reasons`/filter, alert flag | backend-dev `Owns: weighing` | 1 d | I-0 |
| O2 | `weighing::find_ticket_parties`; `finance` withdrawal and `inventory` movement fields | weighing, then finance/inventory lanes | ½ d each | O1 |
| R1 | M-I4, residue settings routes, product removal guard | inventory | ½ d | G1 |
| R2 | M-W2, M-W3; impurity mark; `impurity_grams` in the request; apply the residue answer; ticket `residue` fields | weighing | 1 d | I-0, O1 (same module, sequential) |
| R3 | Residue post/reverse in `inventory`, M-I5, negative list includes own | inventory, top tier | 1 d | R1, G1 |
| INT | `app` adapters for the new ports, `openapi.json`, `assistant-operations.txt` (D8.3), `schema.ts` | backend-dev then frontend-dev Integration | ½ d + ½ d | per batch |

Order: I-0 → (G1 ∥ O1) → (G2 ∥ R1 ∥ G3) → (G4 ∥ G5 ∥ R2) → R3; S2 (G1–G3) is the first usable slice. The frontend builds against the fragment with MSW from the start. Every backend slice: `backend-qa` and Code Reviewer in parallel; QA [Security] on G4 (owner gate, token) and O1 (alias marks); the Database Architect on G1, G5, R1, R2, R3 migrations. #128 S3 (conversion) builds D3.7 in its own lane after G2.

## Consequences

- One ledger concept per decision; history comes from rows that already exist (actions, lines), with no recomputation of balances.
- `finance` keeps owning money: the only new knowledge it needs is "a `Sale` transfer with a typed price is priced at it, with no markup".
- The company's own stock can now be negative in exactly one case (a residue reversal), guarded in code and tested; the database safety net is wider than before (DBA review).
- A residue product's category decides whether its sales create receivables (Q-6): to settle before S5 is used in production.
- Rejected: a finance-owned charge with an asynchronous stock rejection (the `Purchase` shape) — it writes a sale before knowing the grain exists, against AC-10's "nothing is written"; a second line on the ticket's movement for residue — it breaks the one-line `Entry` and `finance`'s "first line's product" reading; a stored "hold" per ticket for "Dono a confirmar" — computed reasons need no state and follow the existing job.
