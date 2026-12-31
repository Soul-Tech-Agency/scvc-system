# ADR 0046: Inventory matches reality (#127, slices S1 to S7)

**Status:** proposed (2026-12-14 night, America/Sao_Paulo), Software Architect. **Revision 14** (2026-12-16: G1's scope confirmed, the `UserDirectory` port, G1's derived choices checked, the export's slice, and G1's Security review L-1 to L-3; section R14; text only). **Revision 13** (2026-12-16: the integration's `MovementRegistered.origin` type recorded, two follow-ups for G4 and O1/O3, section R13; text only). **Revision 12** (2026-12-15 night: the K-14/R11 review, DBA and QA [Security] approved with changes, folded as text, section R12; no further round). **Revision 11** (2026-12-15 night: the user's answers to R9-Q1..R9-Q6, Q-25 (estoque), the two PO rules and K-14 folded; PO notes C-17, C-18 and the AC-26a, AC-13a, DF-9 mapping on spec rev 8 in R11.7; section R11 wins over R9/R10; only R11.4 (K-14) goes to a short review round: Database Architect, QA [Security]). **Revision 10** (2026-12-15: review round 1 of R9 on `c84ce15c`, DBA, QA [Security] and Code Reviewer approved with changes; section R10 wins over R9 where they differ). **Revision 9** (2026-12-15: S6 and S7 designed after G-18/Q-18 (a) and Q-33 (a) with a per-contract exit override; section R9; reviews: Database Architect, Code Reviewer, QA [Security] on R9 and the fragment's "Rev 9" paths). **Revision 8** (2026-12-15 night, 3: R7-Q1 decided (a), R7-Q2 moved to the backlog; section R8). **Revision 7** (2026-12-15 night: R4-Q1 decided, production residue facts; section R7 wins over every earlier section). **Revision 6** (2026-12-15: the user's answers in `decisions.md` "2026-12-15", folded by the PO in `agent/po-inventory` @ `791fdcb8`; section R6 wins over every earlier section). **Revision 5** (2026-12-15, R4 review fixes, section R5 wins over R4 where they differ). **Revision 4** (2026-12-15, the user's EST-03: a reversed charge's receivable is never removed; section R4 wins over every earlier section). **Revision 3** (2026-12-15, round 2 text fixes on `f0f17b78`, section R3, edits in place). **Revision 2** (2026-12-15, review round 1 on `f04f0ca1`): section R2 at the end wins over every earlier section where they differ; Q_res, Q_s1, Q_other are production figures kept in the user's conversation, never here (I-1). Track **Full** (stock ledger, money, owner-only writes, events between three modules, migrations). Reviews needed: Database Architect (D2, D5, D7, D9), Code Reviewer, QA [Security] (D3.4 owner gate, D3.6 preview token, D8 company isolation and assistant).
**Spec:** `docs/product/features/inventory-reality.md` rev 3 (`agent/po-inventory` @ `48711267`): AC-1 to AC-23a, decisions Q-1 to Q-27, the night decisions (quirera in grain, S1's opening quantity, sócio fees always), open Q-30. **S6/S7:** section R9 (spec rev 6, `agent/po-inventory` @ `108c0a25`, AC-26 to AC-31). **Not here:** the data fixes DF-1..DF-8 (operational runs, AC-32..AC-35; D10 only states what they need from this design).
**Screens:** `frontend/docs/design/screens/inventory/grain-debts.md`, `grain-debt-actions.md`, `cleaning-residue.md`, `screens/weighing/owner-vs-destination.md` (`agent/ux-inventory` @ `8b922c39`); their questions are answered in D11.
**Aligned with:** ADR 0042 amendment #140 "Não cobrar" (`agent/arch-alloc` @ `11f0925d`: reason 10–200, owner only, preview with an HMAC token, reversal with a reason, `find_negative_partner_balances` of A5, slice I-K8 on `agent/ik8`); #128 sócio current account (`agent/po-socio` @ `ccbdfac6`: D-7, AC-15..AC-19, AC-30, AC-33, G-2, G-3); ADR 0013 and ADR 0031 (negative balances), ADR 0032 (manual reversals), ADR 0034 (W1 shortfall), ADR 0008 (ticket redo). The #129 period close (ADR 0045, written in parallel) decides how a closed month blocks stock movements; every write here is a stock movement and follows it with no special case.
**Route contracts:** [0046-inventory-reality.openapi.yaml](0046-inventory-reality.openapi.yaml).
**Privacy:** no production names, ids or figures; partners are P1, P2, S1 as in the spec.

**Amendment 2026-12-30 (EST-10, SOC-07):** the company's own grain may go below zero, on a scale load, on a movement a person confirms, and on a charge or a waiver, which are never refused for lack of it: their origin line is `Always` for grain. D3.3's step 2, D3.8's first row, the first rule of D4 and GD-2 hold only for a product that isn't grain, and a residue reversal is no longer the one case of an own balance below zero (D7.4, Consequences). See Negative balances in [inventory stock balances](../../backend/crates/inventory/docs/stock-balances.md).

**Amendment 2026-12-31 (SOC-09, #160):** quirera owed may also be charged in money, at the price the owner types. D3.3's `residue_debt_grain_only`, R2.4's on the charge and the charge's row of R7.3 hold only while `RESIDUE_DEBT_CHARGE_ACTIVE` is off; the write refuses a residue product only when the company's own stock of it is short. See Quirera in money in [inventory stock balances](../../backend/crates/inventory/docs/stock-balances.md).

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
| `origin` | `Option<String>` | the stored origin text (D2.1 values: `grain_debt`, `ticket_residue`, ...); `None` on an event written before the field (R2.7, R13) |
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
| ~~board_price_shown~~ | — | **superseded (R2.1): withdrawn**; the server-read reference below replaces it |
| reference_board_price_id | `uuid` NULL | `charge` and `waive` (R2.1): the lousa entry in effect at the action (Q-5 (a)), read server-side; `NULL` when none |
| reference_price_per_sack | `bigint` NULL | `waive`: a copy of that entry's price (a later lousa never changes it) |
| reason | `text` NULL | `waive` only: required, trimmed, 10..200 characters, no control character (D3.4); CHECK as #140's `offsets_not_charged_reason_check` (same character class and trim, fixed by the DBA at build) |
| movement_id | `uuid` | the transfer; unique; FK `(company_id, movement_id)` → `movements` |
| created_by | `uuid` | the user |
| created_at | `timestamptz` | |
| reversal_movement_id | `uuid` NULL | set in the reversal's transaction; FK → `movements` |
| reversed_by | `uuid` NULL | |
| reversal_reason | `text` NULL | `waive` reversal: 10..200, same CHECK; other kinds: NULL |

CHECK `(reversal_movement_id IS NULL) = (reversed_by IS NULL)`. Indexes: `(company_id, created_at DESC, id DESC)` for the history; `(company_id, owner_id, product_id, harvest_id)`. Purge: the company purge deletes the rows before the movements; a partner purge replaces `reason` and `reversal_reason` with "Removido a pedido do titular" through `inventory`'s guarded path (**superseded by R11.4/R12**), and the audit copies are anonymized through `personal_fields` (rows keep the partner id and figures as history, as movements do).

### D3.3 Charge ("Cobrar", S2; AC-8 to AC-11)

`POST /grain-debts/charge` `{ owner_id, product_id, harvest_id, quantity, price_per_sack, expected_open_quantity, due_on? }` (`board_price_shown` superseded by R2.1). Who: owner or `movement:create` (Q-8 (a); a price below the lousa waits for R2-Q1, see R2.1 and R3); users and assistant connections only, an integration key 403.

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
- **The write:** as D3.3 steps 1–3, purpose `DebtWaived`; the own-stock refusal text (designer Q-A2, D11): "O estoque da companhia não tem {x} sc de {produto} em {safra} para absorver esta perda. Registre as entradas que faltam antes de não cobrar." (a residue's has its own, for a donation: `stock-balances.md`, 2026-12-31); the action row with `reason` and the reference price; audit `inventory.grain_debt.waive`. `finance` writes nothing (step 6; a test).
- **Reverse:** `POST /grain-debts/waivers/{action_id}/reverse` `{ reason }`: owner only (same gate, assistant `closed`), reason 10..200 ("Escreva o motivo do estorno (pelo menos 10 caracteres)."). One transaction: the `Reversal` of the transfer (own stock +q, partner −q; the partner line is `Always`, D3.8), the action's `reversal_movement_id`, `reversed_by`, `reversal_reason`; audit `inventory.grain_debt.waive_reverse`. Already reversed → 422 `movement_not_reversible` (`already_reversed`). The generic `POST /movements/{id}/reverse` on a `debt_waived` movement answers `movement_not_reversible` with `error.reason` `use_grain_debt_route` ("Estorne este «Não cobrar» na tela Dívidas de grão.").

### D3.5 Offset with another harvest ("Abater", S4; AC-14)

`POST /grain-debts/offset` `{ owner_id, product_id, harvest_id, from_harvest_id, quantity, expected_open_quantity }`; only the owner, in person (SOC-P5, user 2026-12-29). Grain products only (a product outside `Grain` has no harvests: 422 `grain_debt_offset_not_grain`). `from_harvest_id` ≠ `harvest_id`, a harvest of the product's crop or `null` (sem safra). One `Correction` transfer of the same owner, origin line `from_harvest_id` with policy **`Never`** (the source balance never goes below zero: `insufficient_stock` "O saldo de {safra} mudou e já não tem {x} sc. Atualize e tente de novo."), destination line the bounded increase of D3.3. Same 404/409/422 of D3.3 step 1. Audit `inventory.grain_debt.offset`. Sócios too (AC-15).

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

Reversal routes: charge (`Sale`) and offset (`Correction`) by `POST /movements/{id}/reverse` (charge: owner or `movement:create`, assistant `write` as today; offset: only the owner, in person; for the offset this widens `Movement::reversibility`: a `Correction` with origin `grain_debt` is reversible); `finance` cancels the charge's sale and removes its unsettled receivable, or marks it `Reverted` when settled (step 5, unchanged; designer Q-D6 answered). Waive: D3.4's own route. A reversal writes the action's reversal columns in the same transaction (generic route included: the repository updates `grain_debt_actions` when the reversed movement's origin is `grain_debt`).

### D3.9 Reads

- `GET /grain-debts` (owner or `stock_balance:read`): the company's negative partner balances through `find_negative_partner_balances` (#140 A5, slice I-K8), filters `product_id`, `owner_id`, `harvest_id`, ordered by open quantity desc then owner name, paginated. Each row: owner (`owner_name`, `owner_is_shareholder`), product (`product_name`, `category`, `unit`, `is_residue`), harvest, `open_quantity` (grams, positive), `status: open`, and `actions: { charge, offset, waive }` computed for the caller **and** the row (charge: grain, not residue, not sócio, caller may; offset: grain, caller may; waive: caller is owner). The server still checks every write.
- `GET /grain-debts/summary`: per product some partner owes (an open debt; changed on 2026-12-30: the company's own negative alone gives no row and no alert): `open_quantity` and `system_total_quantity` (the signed sum of every balance of the product in the company, own included, all harvests; AC-7), ignoring the list filters.
- `GET /grain-debts/history` (owner or `stock_balance:read`): the actions (`charged`, `waived`, `paid_with_grain`) plus the covered lines of D3.6 (`paid_with_grain`, `source: delivery|correction`, with `ticket_id`/`ticket_code` when the line's origin is a ticket), filters `from`, `to`, `product_id`, `owner_id`, `action`; each entry carries `reversed: { at, by_name, reason } | null`. A charge carries `price_per_sack`, `value` and `title_id` (`finance::find_sale_titles_by_movement` through a new `SaleDirectory` port; `null` until the event is applied). A waiver carries `reason` (D8.2), the reference price and `reference_value` = `round_half_up(quantity × reference_price / 60_000)` for grain, `null` without a lousa. The `waived` filter with its totals is #140 AC-32's "Dívidas perdoadas" report (designer Q-D5: the tab now, an export later).

### D3.10 Ports added to `inventory`

| Port | Method | `app` implements with |
|---|---|---|
| `ShareholderDirectory` | `shareholder_ids(company_id) -> HashSet<Uuid>` | new `finance::find_shareholder_ids` (Settings `shareholder_ids`) |
| `BoardPriceDirectory` | `in_effect(company_id, product_ids, at) -> HashMap<Uuid, { board_price_id, price_per_sack }>` | new `finance::find_board_prices_in_effect` |
| `SaleDirectory` | `titles_by_movement(company_id, movement_ids) -> HashMap<Uuid, Uuid>` | new `finance::find_sale_titles_by_movement` |
| `TicketDirectory` | `parties(company_id, ticket_ids)` (D6) | new `weighing::find_ticket_parties` |
| `UserDirectory` (R14, slice G1) | `names(company_id, user_ids) -> HashMap<Uuid, String>`: the names of those users who are users of that company, for the history's `user_name` and `reversed.by_name` | a new `app` adapter built like `audit`'s `PartyAuthActorDirectory` (a thin read over `party`), but **limited to the company**: `party::find_member_contacts(company_id, ids)` (or the member-names query), never the unscoped `find_user_contacts`; a user who is not a member of the company is absent from the map, and the name answers `null` |

The lousa is read **before** the transaction (a lousa registered in the same second may be missed; it is a reference value only).

## D4. The own-stock rule, residue and the data fixes

- Charge, waive and conversion take from the company's own balance of the **same product and harvest**, `Never` below zero (Q-6 (a)). Missing history is registered first (an `Entry`, through the data fixes), never by letting own stock go negative.
- **Quirera (#140 W-4):** the residue debts of the partners other than S1 (Q_other sc) can be waived only after residue enters the company's own stock: S5 (D7) for new tickets, and DF-7 for the past. This design supports #140 W-4 (a) with no extra mechanism.
- **DF-7's target (finding, for the user and the PO):** the physical count is the **total** in the warehouse. The system's total of a residue product is own + Σ partners (negative ones included). So DF-7 must bring the company's own residue balance to `physical count + Σ |partners' negative residue balances|` (today Q_res sc in production), not to the count itself; otherwise the system total is Q_res sc below the warehouse and every later waiver makes it worse. The same holds for grain (AC-7's "Estoque total no sistema" is the figure to compare with a physical count). Question D12 Q-7.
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

**Older than the API; superseded by R7.6 and `backend/crates/inventory/docs/products-and-harvests.md` (Residue settings):** only the owner, in person, changes the settings, the compare-and-set is `expected_residue_product_id` (there is no `version`), and a residue product is never a `Grain` product.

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
- S1's quirera (Q_s1 sc) "go to his sócio account" (#128 G-3, AC-33): the account shows them in sacas through `find_negative_partner_balances`; `inventory` changes nothing for it.

## D8. Audit, privacy, assistant

### D8.1 Audit

| Action | `after` | `personal_fields` | `subject_ids` |
|---|---|---|---|
| `inventory.grain_debt.charge` | the action, the movement with its lines, `price_per_sack`, the server-read `reference_board_price_id` and `reference_price_per_sack` (R2.1), `due_on` | — | owner |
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
| M-I4 | inventory | `add_product_residue_product` | D7.1 column, composite FK `NOT VALID` → validated, CHECK; plus `products.is_residue` (R2.4) | G1 (R2.4, R3.3, R14) |
| M-I5 | inventory | `widen_stock_balances_negative_check` | D7.4 replacement by content **plus** the R3.4 trigger `stock_balances_own_negative_guard` and its function; down drops the trigger and function and refuses while an own negative row exists | R3 |
| M-W1 | weighing | `add_participant_alias_not_depositor` | D5.1 column and CHECKs | O1 |
| M-W2 | weighing | `add_discount_alias_impurity` | D7.2 column and CHECK | R2 |
| M-W3 | weighing | `add_ticket_stock_residue` | D7.3 columns and CHECKs | R2 |
| M-F1 | finance | none for S2–S5 | the charge's sale uses existing columns (typed price, its `stock_movement_id`); the DBA confirms `sales.stock_movement_id` exists and is indexed for `find_sale_titles_by_movement` | G3 |

No existing row changes; every new column is nullable or has a default every existing row satisfies; no constraint narrows. #128 S3 adds `shareholder_charge` to M-I1's kind CHECK and `shareholder_debt_charge` to the purpose CHECK, by content.

## D10. What the data fixes need from this design (not run here)

- DF-8 (S1's opening quantity): one manual `Entry` (`POST /movements`, reason "Ajuste da conciliação com a planilha de {data}") into S1's corn balance, in the harvest the user names (question D12 Q-5); `finance` ignores an `Entry`. Run before any conversion (D3.7).
- DF-7: an `Adjustment` of the company's residue balance to D4's target, after M-I5 and R3 are in production; then #140 N5 waivers of the other partners' quirera can pass the own-stock check.
- DF-4 (a service client's loads recorded under its carrier): AC-4's revert-correct-repost per ticket; mark the carrier's producer alias `not_depositor` **after** the fix run, so the reposts aren't held (or the correction sets the right producer first, which D5.2 accepts).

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
| Q-A4 | superseded (R2.1): the server-read lousa is stored and audited (`reference_price_per_sack`) |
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
7. **Q-7 (DF-7). A contagem física da quirera é o total do armazém.** Para o sistema bater com ela, o saldo da quirera da companhia precisa ficar em "contagem física + o que os parceiros devem de quirera" (hoje Q_res sc), e não só na contagem física; senão o total do sistema fica Q_res sc abaixo do armazém. **Recomendação: sim, ajustar assim.**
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
| G1 | M-I1, M-I2, M-I4 with `is_residue` (R2.4); `MovementOrigin::GrainDebtAction`, `TicketResidue` decode; `negative_policy` rows; the ports `ShareholderDirectory`, `BoardPriceDirectory`, `SaleDirectory`, `UserDirectory` with fakes (R2.12, R14); reads `GET /grain-debts`, `/summary`, `/history` (actions only) | backend-dev `Owns: inventory` | 1 d | I-0, I-K8 |
| G2 | Charge use case and route, bounded increase, 409/422s, audit (ports and fakes are in G1, R2.12) | inventory | 1 d | G1, R1 (R2-Q1 decided 2026-12-15, R6); deployed only after the release gate of R3.3 |
| G3 | `finance`: typed-price branch of step 3, `find_shareholder_ids`, `find_board_prices_in_effect`, `find_sale_titles_by_movement` | backend-dev `Owns: finance` | ½ d | I-0; the finance lane free (after #140 N1 per the Maestro) |
| G4 | Waive preview/register/reverse (owner gate, HMAC token, reason CHECK), generic-reverse refusal, audit | inventory, top tier | 1 d | G2; **release gate (R14): ships only in the same release as K14** |
| G5 | Offset; `Correction` `grain_debt` reversibility; M-I3 `debt_covered` and the covered lines in the history | inventory | 1 d | G2 |
| O1 | `weighing`: M-W1, alias update and filter, `stock_readiness`, `awaiting_reasons`/filter, alert flag | backend-dev `Owns: weighing` | 1 d | I-0 |
| O2 | `weighing::find_ticket_parties`; `finance` withdrawal and `inventory` movement fields | weighing, then finance/inventory lanes | ½ d each | O1 |
| R1 | residue settings routes and the product-removal guard only (M-I4, `is_residue` and the three ports are in G1: R2.4, R2.12, R3.3, R14) | inventory | ½ d | G1 |
| R2 | M-W2, M-W3; impurity mark; `impurity_grams` in the request; apply the residue answer; ticket `residue` fields | weighing | 1 d | I-0, O1 (same module, sequential) |
| R3 | Residue post/reverse in `inventory`, M-I5, negative list includes own | inventory, top tier | 1 d | R1, G1 |
| INT | `app` adapters for the new ports (including `UserDirectory`, R14), `openapi.json`, `assistant-operations.txt` (D8.3), `schema.ts` | backend-dev then frontend-dev Integration | ½ d + ½ d | per batch |

Order: I-0 → (G1 ∥ O1) → (G2 ∥ R1 ∥ G3) → (G4 ∥ G5 ∥ R2) → R3; S2 (G1–G3) is the first usable slice. The frontend builds against the fragment with MSW from the start. Every backend slice: `backend-qa` and Code Reviewer in parallel; QA [Security] on G4 (owner gate, token) and O1 (alias marks); the Database Architect on G1, G5, R1, R2, R3 migrations. #128 S3 (conversion) builds D3.7 in its own lane after G2.

## Consequences

- One ledger concept per decision; history comes from rows that already exist (actions, lines), with no recomputation of balances.
- `finance` keeps owning money: the only new knowledge it needs is "a `Sale` transfer with a typed price is priced at it, with no markup".
- The company's own stock can now be negative in exactly one case (a residue reversal), guarded in code and tested; the database safety net is wider than before (DBA review).
- A residue product's category decides whether its sales create receivables (Q-6): to settle before S5 is used in production.
- Rejected: a finance-owned charge with an asynchronous stock rejection (the `Purchase` shape) — it writes a sale before knowing the grain exists, against AC-10's "nothing is written"; a second line on the ticket's movement for residue — it breaks the one-line `Entry` and `finance`'s "first line's product" reading; a stored "hold" per ticket for "Dono a confirmar" — computed reasons need no state and follow the existing job.

## R2. Revision 2: review round 1 on `f04f0ca1` (wins over every earlier section)

Reviews: Database Architect (approved with changes, items 1–15), QA [Security] (approve with changes: H-1, M-1, M-2, L-1..L-8, I-1..I-3), Code Reviewer (changes requested: F1–F11 and lows). The fragment is changed in place to match. Reviewers re-check only this section and the fragment.

### R2.1 A charge below the lousa is a decision of the owner (Sec H-1, L-1)

A charge at a price the caller types, below the market, is a waiver in money without the waiver's gate. So:
- The server reads the lousa of the debt's product in effect **now** (`BoardPriceDirectory`, before the transaction). The body's `board_price_shown` is withdrawn; the action stores the server-read `reference_board_price_id` and `reference_price_per_sack` for **every** kind that has one (charge and waive), one name for both (CR low "one name").
- `price_per_sack` ≥ the lousa: owner or `movement:create`, as before.
- `price_per_sack` < the lousa, or **no lousa in effect**: **decided by the user 2026-12-15 (R2-Q1 (a), R6)**: only the company's **owner**; anyone else 422 `charge_below_board_price_owner_only` ("Preço abaixo da lousa de hoje (ou sem lousa): só o dono da companhia pode cobrar assim.", proposed). The answer's `error.reference_price_per_sack` lets the dialog say why. The owner's charge below the lousa is audited with both prices.
- **Superseded by R3.1, then by R6 (decided):** no interim rule was needed. Q-8 (a) / AC-8 / AC-9 (owner or `movement:create`, any price) stay the decided rule, and **G2 waits for R2-Q1**; it is built once, with the answer.
- `due_on` ≤ today + 365 days (L-6), `invalid` otherwise.

### R2.2 Unmarking "Não é depositante" never releases tickets silently (Sec M-1; CR F7)

- `PATCH /participant-aliases/{id}` with `not_depositor: false` on an alias whose outbound tickets wait for `owner_to_confirm` answers 409 `not_depositor_has_waiting_tickets` ("{n} tickets de saída esperam a correção do dono. Desmarque confirmando que eles entram no estoque em nome deste código.", proposed) with `error.waiting_count`, and succeeds only with `release_waiting_tickets: true` in the body. The audit `after` records `released_ticket_ids` (ids only). The minute job then posts them (D5.2).
- `assistant_gate::check_write` refuses `not_depositor: false` from an assistant connection (403, "Desmarcar «Não é depositante» só pelo sistema.").
- **Pending Q-3 (R2-Q3):** until the user answers, O1 builds AC-3 literally: `release_waiting_tickets` is **not accepted** (400) and an unmark with waiting tickets is always 409; a person corrects each ticket. The user's "sim" adds the flag (a few lines and their tests).

### R2.3 What the history calls "Quitada com grão" (Sec M-2; CR F2)

- `movement_lines.debt_covered` is written on a partner increase line that starts below zero for every origin **except** `grain_debt` (already an action) and `reversal` (a reversal is not a payment).
- The history derives `source` from the movement, never from a free choice: a `ticket` `Entry` → `delivery`, shown "Quitada com grão" (entrega no ticket {código}); a `Correction` whose origin line is **another partner** → `correction_from_partner`, "Coberta por outro parceiro"; a manual `Entry`, an increase `Adjustment`, a `Correction` whose origin line is the company's own stock → `manual`, "Coberta por lançamento manual" (proposed); a `Sale` transfer from `POST /movements` (lousa plus markup) → `sale`, "Vendida ao parceiro". Only `delivery` (and the `offset` action) count as `paid_with_grain`; the filter `action=paid_with_grain` returns only them; `manual`, `correction_from_partner` and `sale` are `action: covered`. So S1's opening entry (DF-8) shows "Coberta por lançamento manual", never as a payment (GD-13 cases: each source, reversal excluded, DF-8 shape).
- **Decided R2-Q4 (widened by R3.2; user 2026-12-15, R6):** any manual increase into a negative partner balance (a `Correction` from the company's own stock, a manual `Entry`, an increase `Adjustment`) is today a way to clear a debt without the owner and without a reason. Recommended: owner only; for anyone else `POST /movements` and its batch answer 403 `forbidden` ("Só o dono pode lançar entrada em saldo negativo de parceiro. Use Cobrar, Abater com o saldo ou Deixar de cobrar."). Built (AC-14a).

### R2.4 Residue products are known by a stored mark (CR F1, F5)

- M-I4 moves into **G1** and adds `inventory.products.is_residue BOOLEAN NOT NULL DEFAULT false`, set in the same transaction that makes a product some grain's residue product. It is cleared only when the product is no longer any grain's residue product **and** has no partner balance below zero; otherwise it stays `true`. Changing or clearing a grain's residue product while the old one has partner balances below zero: the setting changes, the mark stays (so its debts stay grain-only).
- `residue_debt_grain_only` reads `is_residue`; it applies to the charge, to the sócio conversion (#128 S3), and to `POST /movements` / batch `Sale` transfers to a partner (F5). `POST /movements` also refuses a `Sale` transfer to a sócio (`shareholder_debt_in_account`, F5). GD-8 and GD-10 gain these cases and "setting cleared, mark kept".
- **Rollout:** the residue settings of production are filled by the owner (after R2-Q6's read-only check) **before** the charge route is enabled; the Maestro sequences G1 (with the settings) → owner configures → G2 enabled, and the release note says so.
- S1's quirera reaches his #128 account **with no price**: his position lists it in sacas from `find_negative_partner_balances` (#128 AC-33); no conversion exists for a residue product; it is settled only in grain (Q-30). Nothing in `inventory` writes for it.

### R2.5 Locks and the write path (DBA 1, 9, 12; CR F6)

One order for charge, waive, offset and conversion, inside the repository:
1. `lock_references` (products, harvests `FOR SHARE`, as every movement);
2. no insert before the locks (R3.4): **one** `SELECT … FROM stock_balances WHERE (key) IN (…) ORDER BY company_id, product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST FOR UPDATE` (own first), locking only rows that exist: a missing partner row → 404 `grain_debt_not_found`; a missing own or source row → 422 `insufficient_stock`;
3. compare `expected_open_quantity` (409), the open quantity bound (422), and, for the waive, recompute and verify the token from the **locked** values (R2.6);
4. apply the lines through `stage()` with the locked `before` values; `increase()` returns `quantity` (`RETURNING`), which also feeds `debt_covered`;
5. the action row, audit, event.
Arithmetic is checked (`i128` for `q × p / 60_000`; overflow → `invalid`). GD-3 adds concurrent runs against a manual `Correction` and a manual `Sale` on the same balances. GD-10/L-3: every other writer of `MovementRegistered` sets `price_per_sack: None` (test over the writers).

### R2.6 The waive token (Sec L-4; CR lows)

- It also binds the **id of the latest `grain_debt_actions` row for the key** (or none) and `own_stock_sufficient`, so an action between preview and register invalidates it, and a token is effectively single-use (the register adds a row).
- Verified in constant time (`hmac::verify_slice`). The key is an HKDF sub-key (label `grain-debt-waive-preview`) of a server secret read from the environment by `app` and handed to `inventory` (the module never reads env); #140's token uses the same arrangement (note for its builders).
- `channel` and `assistant_connection_id` come only from the `Actor`; a body field with them → 400 (`deny_unknown_fields`); test.

### R2.7 Finance takes a typed price only from a grain-debt action (Sec L-3; DBA 11)

`finance` prices at `price_per_sack` only when the event has `grain_debt_action_id` **and** the movement's origin is `grain_debt` (the event carries `origin: Option<String>`, the stored origin text (D2.1 values); added to D2.3's fields with `due_on`, CR low; `finance` compares it with a shared constant, `ORIGIN_GRAIN_DEBT = "grain_debt"`, never a literal, R13); otherwise the field is ignored and logged as a broken contract. `POST /movements` and its batch have no `price_per_sack` (unknown field → 400). The sale is found by `sales.movement_id` (the column's real name, DBA 11; `find_sale_titles_by_movement` reads it; its index exists or is added `CONCURRENTLY` in G3).

### R2.8 Assistant and reversal (Sec L-8; CR lows)

- `inventory_movement_reverse` from an assistant connection on any movement with origin `grain_debt` → 403 ("Estorne ações de dívida de grão pelo sistema."). With D3.4 this removes the asymmetry: the assistant reverses no grain-debt action.
- INT adds `inventory_grain_debt_waive_preview` to the allow-list of `full_read` POSTs; no enricher.
- History reads: `price_per_sack`, `value` and `title_id` are `null` unless the caller is the owner or has `title:read` (L-7). **`reference_price_per_sack` and `reference_value` are `null` unless the caller is the owner or has `board_price:read` or `title:read`** (G1 Security L-1, R14), the permissions that already show prices in `finance`; `stock_balance:read` alone (a member or an integration key) never sees them. Lists: `per_page` ≤ 100 (CR low).

### R2.9 Database (DBA 2, 4, 5, 6, 7, 8, 13; Sec L-2, L-5)

- **M-I0 (new, first; approved by the user 2026-12-15, R2-Q8, R6):** `UNIQUE (company_id, id)` on `inventory.products` and `inventory.harvests` (small, in a transaction) and on `inventory.movements` (`CREATE UNIQUE INDEX CONCURRENTLY`, no-transaction migration, then `ADD CONSTRAINT … UNIQUE USING INDEX`), so the composite FKs can exist. `production-data.md` lists a unique index over existing rows as needing approval; the DBA brings it to the user. If refused: simple FKs on `id` plus a use-case check of the company and a test.
- **Composite FKs** (L-2): `(company_id, from_harvest_id)` → harvests, `(company_id, reversal_movement_id)` → movements, besides D3.2's.
- **`grain_debt_actions` shape (DBA 8):** named CHECKs per kind, each written as an implication (R3.5 wins on the exact clauses). New column `reversed_at`. The reversal update is `… WHERE id = $1 AND reversal_movement_id IS NULL` (0 rows → `already_reversed`).
- **NOT VALID / VALIDATE (DBA 5):** every added CHECK or FK on `movements`, `movement_lines`, `stock_balances` is `NOT VALID` in one migration and `VALIDATE`d in the next. M-I2's partial unique index on `movements (origin_id) WHERE origin = 'grain_debt'` is `CONCURRENTLY`. M-I2's content guard covers `movements_origin_check`, `movements_transfer_purpose_check` and `movements_origin_kind_check`, each matched against its exact known clauses.
- **`debt_covered` (DBA 9):** CHECK `debt_covered IS NULL OR (owner_id IS NOT NULL AND debt_covered > 0 AND debt_covered <= quantity AND quantity > 0)` (`NOT VALID` → `VALIDATE`); partial index `movement_lines (company_id, product_id) WHERE debt_covered IS NOT NULL`, `CONCURRENTLY`.
- **Purges (DBA 6):** the company purge's CTE deletes `grain_debt_actions` before the movements; the product `purge` refuses a product that is a residue product or `is_residue` (`product_is_residue_product`); the export adds `estoque/acoes_dividas_de_grao.csv` (kind, partner, product, harvest, quantity, price, reference price, reason, who, when, reversal) and lists the new origins and purpose (`grain_debt`, `ticket_residue`, `debt_waived`) in `movimentos.csv` (CR F11; `MovementOriginData` and the export's contract values gain them).
- **Partner purge (L-5; superseded by R11.4 and R12, K-14):** `inventory` subscribes to `PartnerPurged` and replaces `reason` and `reversal_reason` of that partner's waivers with "Removido a pedido do titular" through the guarded path of R11.4/R12 (transaction-local setting, single setter, guard trigger), with an `ActionPerformed` count only; the rows keep their figures as history. The earlier text "Motivo removido com o parceiro." is withdrawn.
- **Residue settings concurrency (DBA 7):** `products` has no `version`; the body carries `expected_residue_product_id` per row (compare-and-set) instead of `version`; the products are locked `FOR UPDATE` in id order; a mismatch → 409 `conflict`. `maxItems: 100`, no duplicate `grain_product_id` (L-6, `invalid`).
- **M-W3 (DBA 13):** `ticket_stock_residue_all_or_none` (the three residue columns), `ticket_stock_residue_xor_skipped` (not both residue and `residue_skipped`), `ticket_stock_residue_status` (residue only while `posted`/`reversal_requested`; `residue_skipped` while `posted`/`reversal_requested`/`reverted`), `residue_grams > 0`.

### R2.10 The company's own negative residue balance (DBA 3, 4, 10; CR F10)

- **Domain:** `StockBalance::restore` accepts `quantity < 0 AND value = 0` for **any** owner (it rejected own negatives). Roll forward only once an own negative exists (the previous build would 500 on it); the release note says so.
- **Policy:** `negative_policy` checks the residue-reversal exception **explicitly and first**, before the early `Never` for own stock.
- **Safety net (DBA 4, adopted; exact form in R3.4):** a trigger on `stock_balances` refuses a write that lowers an own row below zero unless the transaction-local setting allows it; only the residue-reversal repository path sets it.
- **Valuation (F10):** an own negative row carries value 0 (the reversal crossing zero takes all the value); an entry into it keeps only the cost above zero, the same rule as for partners (ADR 0013 A2). R-3 adds the case.
- **Readers that assumed own ≥ 0 (DBA 3):** `GET /stock-balances` doc (own rows can be negative, `negative=true` includes them); `finance` harvest position and harvest closing `owing_total` count only partners' negatives, never the company's (test); `find_grain_balances` keeps "above 0".
- **One call (DBA 10):** the ticket's movement and its residue movement are written by one repository `register_many` call (posting), and both reversals by one call (reversal). Inventory finds the live residue movement by `origin = 'ticket_residue' AND origin_id = ticket_id AND not reversed`; the event's `residue_movement_id` is only checked against it (CR low).

### R2.11 Per product and harvest (CR F4)

DF-7, DF-8 and P-1 are per `(product, harvest)`: DF-7 adjusts each residue balance key (a `Grain` residue product has harvests); DF-8 enters S1's opening quantity into the named harvest (R2-Q5); P-1's own-stock check is against the company's own balance in the debt's harvest.

### R2.12 Slices after the review (CR F3, F7, F8, lows)

| # | Change |
|---|---|
| G1 | also M-I0 (after the user's OK), M-I4 with `is_residue`, the ports `ShareholderDirectory`, `BoardPriceDirectory`, `SaleDirectory` with fakes; R1 keeps only the settings routes and the removal guard |
| G2 + G3 | ship in the **same release**; GD-1 end to end after INT; G2 depends on R1 and the residue configuration (R3.3); R2-Q1 decided (R6) |
| G4 | split: **G4a** preview + register (token, owner gate), **G4b** reverse + generic-reverse refusal + `PartnerPurged` subscriber; both wait for the PO aligning AC-12 to 10–200 (R2-Q2) |
| O1 | builds AC-3 literally (no release flag, no alert) until R2-Q3/R2-Q4b are answered |
| O3 (new; was "N1") | `notification`: the `owner_to_confirm` sentence, own lane, after R2-Q4b; with its INT |
| O1 low | `Ticket::send_to_stock` / `TicketLinks` gain `producer_not_depositor` (the readiness input) |

### R2.13 Screen deltas for the designer (CR F9)

| Screen spec says | Contract says |
|---|---|
| `board_price_per_sack_shown` in the charge body | withdrawn; the server reads the lousa (`reference_price_per_sack` in the answer); below the lousa or without one, owner only |
| "Não cobrar" posts once | preview (`/grain-debts/waive/preview`) then register with `preview_token`; both carry `expected_open_quantity` (also charge and offset) |
| reason 1..200, "Informe o motivo para não cobrar." | 10..200, "Escreva o motivo para não cobrar (pelo menos 10 caracteres)."; estorno the same rule |
| success 200 | 201 on charge, offset, waive; 200 on the waive reverse |
| no due date | optional `due_on` (R2-Q1 = Q-A1) |
| `status=open` | no such parameter: the list is only open debts |
| `GET /grain-debts/history?action=` | values `charged`, `waived`, `paid_with_grain`, `covered`; `source` per entry |
| unmark "Não é depositante" | 409 with `waiting_count` (R2.2) |
| residue settings "Salvar" | body `expected_residue_product_id` per row; ≤ 100 rows |

### R2.14 Pending (not built until the user answers)

R2-Q1 (price below the lousa), R2-Q2 (AC-12 10–200, PO alignment), R2-Q3 (release on unmark), R2-Q4 (manual own → partner owner-only), R2-Q4b (alert), R2-Q5 (DF-8 harvest), R2-Q6 (quirera's category, read-only check), R2-Q7 (DF-7 target), R2-Q8 (M-I0 unique indexes), P-1 (conversion and own stock), Q-1 (due date), Q-30 (with the PO). Each slice names the answer it waits for in R2.12 and R3.3. **Nothing is built on an assumed answer:** a slice that needs one waits (G2 for R2-Q1; G4a/G4b for R2-Q2; O3 for R2-Q4b; the `use_grain_debt_route` refusal for R2-Q4); a slice that only needs it for an optional part builds the decided spec text without it (O1 builds AC-3 literally, with no `release_waiting_tickets`, until R2-Q3).

### R2.15 Perguntas para o usuário (pt-BR), lista única — substitui D12

1. **R2-Q1. Cobrar uma dívida de grão abaixo da lousa do dia (ou quando não há lousa).** Um preço muito baixo é, na prática, um "não cobrar" em dinheiro. (a) só o dono pode cobrar abaixo da lousa ou sem lousa; (b) qualquer um com permissão de movimentar, até um desconto máximo que você define (ex.: 10% abaixo da lousa); acima disso, só o dono; (c) uma permissão nova "Cobrar abaixo da lousa". **Recomendação: (a).**
2. **R2-Q2 (Q-2). Motivo do "Não cobrar" da dívida de grão: de 10 a 200 caracteres**, igual ao das contas. **Recomendação: sim, 200.**
3. **R2-Q3 (Q-3). Desmarcar "Não é depositante" com tickets esperando:** (a) o sistema avisa quantos tickets estão esperando e só desmarca se a pessoa confirmar que eles entram no estoque em nome daquele código (e o assistente nunca desmarca); (b) não deixa desmarcar enquanto houver tickets esperando: cada um é corrigido antes. **Recomendação: (a).**
4. **R2-Q4. Lançamento manual que cobre a dívida de um parceiro** (uma correção do estoque da companhia para o parceiro, uma entrada manual ou um ajuste para mais no saldo negativo dele): hoje é uma forma de zerar uma dívida sem o dono e sem motivo. (a) só o dono pode fazer; os demais usam a tela Dívidas de grão; (b) continua como está. **Recomendação: (a).**
5. **R2-Q4b (Q-4). O alerta de WhatsApp de ticket parado vale também para "Dono a confirmar"?** **Recomendação: sim.**
6. **R2-Q5 (Q-5). A quantidade de abertura do milho de S1 entra em qual safra?** **Recomendação: na safra da dívida.** Falta também o número.
7. **R2-Q6 (Q-6). Consulta só de leitura: a quirera está cadastrada como Grão (milho) ou como outro tipo de produto?** Se for Grão, entra nos totais de milho (posição da safra, capacidade); se não for, vender quirera pela balança não gera conta a receber. **Recomendação: fazer a consulta antes do S5 e trazer as opções com os números.** Antes de liberar "Cobrar", o produto do resíduo de cada grão precisa estar configurado.
8. **R2-Q7 (Q-7). Ajuste da quirera (DF-7):** o saldo da companhia fica em "contagem física + o que os parceiros devem de quirera", safra por safra, para o total do sistema bater com o armazém. **Recomendação: sim.**
9. **R2-Q8. Índices novos no banco** (só garantem que cada registro pertence à mesma empresa; nenhum dado muda): o administrador de banco pede seu OK, como manda a regra de dados de produção. **Recomendação: aprovar.**
10. **P-1 (#128 C-6). A conversão da dívida de S1 em reais tira o milho do estoque da companhia na safra da dívida** e é recusada se faltar. **Recomendação: manter a recusa**: primeiro a quantidade de abertura e as entradas que faltam.
11. **Q-1 (Q-A1). Vencimento da conta a receber ao cobrar:** (a) campo "Vencimento", padrão hoje, até um ano à frente; (b) vence no dia. **Recomendação: (a).**
12. **Q-30 (com o PO). Quirera devida paga em grão:** a opção (a), quirera por quirera, quilo por quilo, não exige nada novo. **Recomendação: (a).**

### R2.16 Finding → change

| Finding | Change |
|---|---|
| Sec H-1, L-1 | R2.1; fragment (body, 422, `reference_price_per_sack`); R2-Q1 |
| Sec M-1 | R2.2; assistant gate; fragment; R2-Q3 |
| Sec M-2, CR F2 | R2.3 sources; GD-13; R2-Q4 |
| Sec L-2 | R2.9 composite FKs |
| Sec L-3 | R2.7 |
| Sec L-4 | R2.6 |
| Sec L-5 | R2.9 `PartnerPurged` |
| Sec L-6 | R2.1 `due_on`; R2.9 settings limits; fragment |
| Sec L-7 | R2.8; fragment |
| Sec L-8 | R2.8 |
| Sec I-1 | placeholders Q_res, Q_s1, Q_other in the text; fragment examples synthetic |
| Sec I-2, I-3 | noted; no change in the contract |
| CR F1, F5 | R2.4 `is_residue`, `POST /movements` refusals, rollout |
| CR F3 | R2.12 |
| CR F4 | R2.11 |
| CR F6 = DBA 1 | R2.5 |
| CR F7 | R2.2, R2.12, R2.14 |
| CR F8 | R2.12 N1 |
| CR F9 | R2.13 |
| CR F10 | R2.10 valuation |
| CR F11 | R2.9 export and origin values |
| CR lows | R2.12 (`producer_not_depositor`, G4 split); R2.7 (`sales.movement_id`, D2.3 `due_on`/`origin`); R2.1 (one name); R2.6 (Actor-only channel test, sub-key from `app`, `own_stock_sufficient`); R2.8 (allow-list, asymmetry, `per_page`); R2.10 (residue found by origin); GD-6 adds: the reversal of a `DebtWaived` writes nothing in `finance` |
| DBA 2 | R2.9 M-I0; R2-Q8 |
| DBA 3, 4, 10 | R2.10 |
| DBA 5, 9 | R2.9 |
| DBA 6 | R2.9 purges, export |
| DBA 7 | R2.9; fragment `expected_residue_product_id` |
| DBA 8 | R2.9 shapes, `reversed_at`, guarded update |
| DBA 11 | R2.7 |
| DBA 12 | R2.5 |
| DBA 13 | R2.9 M-W3 |
| DBA 14, 15 | noted |

## R3. Revision 3: round 2 text fixes on `f0f17b78` (Security approved; DBA and Code Reviewer approved with changes; spot check only)

Edits were also made in place (D3.2, D3.3, D8.1, D9 M-I5, D11 Q-A4, D14 G2, R2.1, R2.3, R2.5, R2.9, R2.12, R2.14, R2.15 Q-4); this section states the rules they point to.

### R3.1 No interim rule for a charge below the lousa (CR M1, Maestro)

R2-Q1 would narrow the decided Q-8 (a) / AC-8 / AC-9, so nothing narrower is built before the user answers: **G2 waits for R2-Q1** and is built once with the answer. R2.1's owner rule is the recommendation (a), not an interim rule. The server-read reference price (R2.1, L-1) is part of G2 whatever the answer. When (a) is chosen, the charge route's 403/422 descriptions name the rule ("Preço abaixo da lousa de hoje (ou sem lousa): só o dono da companhia pode cobrar assim.") (Sec R-3, fragment).

### R3.2 R2-Q4 covers every manual increase into a negative partner balance (Sec R-1)

The refusal, 403 `forbidden`, covers a `Correction` from the company's own stock, a manual `Entry`, an increase `Adjustment` and a transfer without charge into a partner balance below zero by anyone but the owner (single route and batch). Built (AC-14a, `backend/crates/inventory/docs/movements.md`).

### R3.3 Slices and release gates (CR M2, L1, L3)

- **R1 (the residue settings routes and the removal guard) is a dependency of G2**; M-I4 with `is_residue` stays in G1. Order: G1 → R1 → owner configures the residue product of each grain in production (after R2-Q6's read-only check) → G2 deployed. **Release gate:** G2 is not deployed before that configuration; the Maestro records it on the board.
- The notification slice is **O3** (was "N1", which collided with #140's N1).
- `release_waiting_tickets`: **accepted** since R2-Q3 (a) was decided (R6); the earlier "not accepted yet" is withdrawn.

### R3.4 Database (DBA A, B, C, 9)

- **Trigger (DBA A):** function `inventory.guard_own_negative()` with trigger `stock_balances_own_negative_guard` `BEFORE INSERT OR UPDATE OF quantity ON inventory.stock_balances FOR EACH ROW WHEN (NEW.owner_id IS NULL AND NEW.quantity < 0)`, not deferred. The function lets the row pass when `NEW.quantity >= COALESCE(OLD.quantity, 0)` (on `INSERT`, `OLD` counts as 0; a partial refill of a negative row is not a lowering), or when `current_setting('inventory.own_negative_allowed', true) = txid_current()::text || ':' || NEW.company_id || ':' || NEW.product_id`; otherwise it raises (`check_violation`). The residue-reversal path runs `SET LOCAL inventory.own_negative_allowed = '<txid_current()>:<company>:<product>'` in its transaction. Part of M-I5 with its down (drop trigger and function). Tests: a partial refill of a negative own row succeeds without the setting; a direct lowering without it fails; with a setting for another product or transaction it fails; the residue reversal succeeds.
- **Locks (DBA B):** R2.5 step 2 inserts nothing before the sorted `FOR UPDATE`; it locks only the rows that exist. Missing partner row → 404 `grain_debt_not_found`; missing own (charge, waive) or source (offset) row → 422 `insufficient_stock`.
- **`is_residue` (DBA C):** clearing it locks the product `FOR UPDATE`, then checks partner balances below zero; the charge (and `POST /movements` `Sale`) re-reads `is_residue` after taking its `FOR SHARE` product lock (`lock_references`), so a concurrent change is seen.
- **`debt_covered` (DBA 9):** the CHECK carries `owner_id IS NOT NULL` again (edited in R2.9).

### R3.5 `grain_debt_actions` shape CHECKs (DBA 8), as implications

- `gda_charge_shape`: `kind NOT IN ('charge','shareholder_charge') OR (price_per_sack IS NOT NULL AND reason IS NULL AND from_harvest_id IS NULL)`
- `gda_waive_shape`: `kind <> 'waive' OR (reason IS NOT NULL AND price_per_sack IS NULL AND from_harvest_id IS NULL AND due_on IS NULL)`
- `gda_offset_shape`: `kind <> 'offset' OR (from_harvest_id IS DISTINCT FROM harvest_id AND price_per_sack IS NULL AND reason IS NULL AND due_on IS NULL AND reference_board_price_id IS NULL AND reference_price_per_sack IS NULL)`
- `gda_price_only_charge`: `price_per_sack IS NULL OR kind IN ('charge','shareholder_charge')`; `gda_due_only_charge`: `due_on IS NULL OR kind = 'charge'`
- `gda_reversal_shape`: `(reversal_movement_id IS NULL) = (reversed_by IS NULL) AND (reversal_movement_id IS NULL) = (reversed_at IS NULL)`
- `gda_reversal_reason`: `(reversal_reason IS NOT NULL) = (kind = 'waive' AND reversal_movement_id IS NOT NULL)`
- No unique index on `reversal_movement_id` (the movements' unique `reversal` origin already makes it unique).

### R3.6 Finding → change

| Finding | Change |
|---|---|
| CR M1 + Maestro | R3.1; R2.1 and R2.14 edited; G2 row waits for R2-Q1 |
| CR M2 | R3.3; G2 depends on R1; release gate |
| CR L1 | O3 |
| CR L2 | fragment: origin/purpose values, `POST /movements` refusals, 403 on `inventory_movement_reverse` from an assistant |
| CR L3 | R3.3; fragment marks the field not accepted yet |
| CR L4 = DBA A | R3.4 trigger; D9 M-I5 |
| Sec R-1 | R3.2; R2.3 and R2-Q4 widened |
| Sec R-2 | `board_price_shown` struck as superseded in D3.2, D3.3, D8.1, D11; audit carries the server-read price |
| Sec R-3 | R3.1; fragment 403/422 descriptions |
| DBA B, C, 9 | R3.4 |
| DBA 8 | R3.5 |
| R2-Q8 | unchanged: M-I0 still waits for the user's OK before G1's migration ships |

## R4. Revision 4: a reversed charge's receivable becomes "Estornado", never removed (user, 2026-12-15, EST-03)

Source: `docs/delivery/decisions.md`, "screen texts approved", EST-03. Reviews: Database Architect and Code Reviewer on this section only (no new route; one CHECK widening; one port method).

### R4.1 What the design did until now

A charge is undone by reversing its transfer (`POST /movements/{id}/reverse`, D3.8). `finance` handles that `MovementRegistered` (`Reversal`) with step 5 of Applying a movement, as built: the sale becomes `Canceled` and **its unsettled receivable is removed** (soft delete, `deleted_at`); a receivable with settlements is kept and the sale is marked `Reverted`. The screen spec (`grain-debts.md`, Estorno) repeated it. EST-03 changes both halves.

### R4.2 The rule now

1. **The receivable is never removed.** In the transaction that applies the reversal event, `finance` cancels the charge's sale and retires its receivable with a **full `reversal`** (ADR 0042 D2.R, through `Title::reverse`): one `finance.offsets` row `purpose = 'reversal'`, its settlements over every open installment, the title's `reversed_by_offset_id` set; the title stays, shown **"Estornado"**, and can never reopen (D2.R 4). No account, no transaction, no cash.
   - (as built: `sale_canceled`, R5.9) `reason_code` **`grain_debt_charge_reversed`**, `reason` "Cobrança da dívida de grão estornada" (proposed); a widening **by content** of `offsets_reason_code_check` (R2's D9.R), through the shared guard function (#140 A11.1). `created_by` = the member who reversed (carried as the reversal's actor in the event; `NULL` if absent).
   - `settled_on` = the business date of the reversal movement's `occurred_at` (D2.R 2, event rule), moved to the first open month when #129 has closed that month (D2.R 2).
   - The audit of the `finance` side carries the offset, the title, `reason_code` and `settled_on` (D2.R 6); the export lists it as "Estorno" (D2.R 7).
2. **With a settlement, the charge cannot be reversed.** "Settlement" = any live settlement except `reversal`: a payment, a "Não cobrar" (#140 `not_charged`), an encontro, a barter (#140 A11.2's predicate `has_live_settlement_except_reversal`). The user reverses them first (estorno da baixa; "Estornar o Não cobrar"). So `inventory` checks **before** writing the reversal:
   - new `SaleDirectory` method `charge_title_state(company_id, movement_id) -> Option<{ title_id, has_live_settlement }>` over a new `finance::find_charge_title_state` (reads the sale by `sales.movement_id` and its title);
   - `has_live_settlement` → 422 `grain_debt_charge_has_settlements` ("A conta a receber desta cobrança tem baixas. Estorne as baixas (e o «Não cobrar», se houver) antes de estornar a cobrança.", proposed), `error.title_id`; nothing written;
   - (as built: refused with 409 `grain_debt_charge_pending` instead, because a message that failed for good and is put back later would open a bill with the grain already returned; see Reversing a charge in [stock balances](../../backend/crates/inventory/docs/stock-balances.md)) no title yet (the charge's event not applied) → the reversal proceeds; `finance` applies the charge first (outbox order is not guaranteed: step 5's existing "the sale doesn't exist yet → error, retried" covers it).
3. **The race.** A settlement committed in `finance` between that check and the event's application cannot be refused (an event is never refused, D2.R 2; the stock already moved). Then the title stays as it is, the sale is `Reverted`, and it appears on R2's worklist (ADR 0043 slice W) for the user, exactly as a ticket reversal over a settled title does. No title is ever deleted on this path either. Test: the concurrent case ends either refused (422) or `Reverted` with the title intact, never deleted.
4. **Unchanged:** a waiver (`DebtWaived`) has no title; an offset (`Correction`) has none; the sócio conversion (#128 S3) reverses a ledger entry, not a title. A manual `Sale` transfer from `POST /movements` (lousa plus markup) keeps step 5 as R2 defines it for `sale_canceled` (outside #127).

### R4.3 Technical reason to remove the receivable?

**None.** The retired title is the R2 mechanism every sale-side undo is moving to; the reports already treat `reversal` (never cash, never `done`, a deduction in the month of `settled_on`; ADR 0042 D3) and the readers filter retired titles (R2 1-0b2). The only constraint is **availability**: the `reversal` purpose, `reason_code`, the titles pointer and its triggers and the readers' filters are R2 slices 1-0a, 1-0b1, 1-0b2, which per ADR 0043 §9.1/§9.2 ship only in the R2 release (with B3, after the user's "pode aplicar" on the R2 dry run). #140 N1a (`generalize_offsets`), already built, is a prerequisite of 1-0a and is not enough on its own.

### R4.4 Slice order

| Slice | Change |
|---|---|
| G3 | adds the `finance` branch of step 5 for a charge (`grain_debt_action_id` + origin `grain_debt` on the `Reversal` event → full `reversal` with `grain_debt_charge_reversed`), the reason-code widening, and `find_charge_title_state`; **depends on R2 1-0a, 1-0b1, 1-0b2 on `main`** |
| G2 | the charge reversal path in `inventory` (the pre-check, the 422) and the port method with its fake |
| Release | one of two, the Maestro asks the user (R4.5): **(A)** G2 + G3 ship after the R2 release (the charge waits for R2); **(B)** the charge ships before R2 with its **reversal refused** until R2 is on `main`: `POST /movements/{id}/reverse` on a charge answers 422 `grain_debt_charge_reversal_unavailable` ("O estorno de cobrança fica disponível com o estorno de contas («Estornado»). Até lá, confira o preço e a quantidade antes de cobrar.", proposed); G3's step-5 branch and the widening land with R2, which lifts the 422. Never: a removal in the meantime |

Either way G2 still waits for R2-Q1 (R3.1). Invariants: GD-9 now reads "a charge's reversal cancels the sale and retires its receivable as `reversal` (`grain_debt_charge_reversed`), never deleted; refused with any live settlement except `reversal`"; new GD-14: no path of #127 sets `deleted_at` on a title (enumeration test over the `finance` writers reached from a grain-debt movement).

### R4.5 Pergunta para o usuário (pt-BR)

**R4-Q1. A cobrança de dívida de grão sai antes ou depois do "Estornado" das contas?** O "Estornado" (a conta fica no histórico, nunca é apagada) faz parte da entrega das partes de venda (R2), que só vai para produção junto com a versão anterior (B3) e depois do seu "pode aplicar". (A) a cobrança de dívida de grão espera essa entrega; (B) a cobrança sai antes, mas **sem estorno** até o "Estornado" chegar: quem cobrar errado não consegue desfazer nesse período (pode usar "Não cobrar" na conta a receber, com motivo, mas o grão continua vendido). **Recomendação: (A)** se a entrega do R2 estiver próxima; (B) só se a cobrança for urgente. Nada é apagado em nenhum dos dois.

### R4.6 Screen delta

| Screen spec (`grain-debts.md`, Estorno, Cobrada) | Contract |
|---|---|
| "A conta a receber sem baixa é removida. Se ela já tem baixa, é mantida e fica como «Desfeita»: estorne antes as baixas." | "A conta a receber fica como «Estornado» e continua no histórico." With a settlement: the API refuses (`grain_debt_charge_has_settlements`, `error.title_id`); the dialog shows the message and "Ver a conta a receber". Under (B), until R2: `grain_debt_charge_reversal_unavailable` |

### R4.7 Decision → change

| Item | Change |
|---|---|
| EST-03 "never removed" | R4.2.1 full `reversal`, new `reason_code`; GD-9, GD-14 |
| EST-03 "settlements first" | R4.2.2 pre-check, 422; R4.2.3 race → `Reverted` + worklist |
| Order | R4.4; R4-Q1 |

## R5. Revision 5: review of R4 on `c2d485b2` (CR and DBA approved with changes; wins over R4 where they differ)

### R5.1 A waiver's or an offset's reversal is never retried forever (CR 1)

On `main`, `finance` matches the `Reversal` of a `Grain` transfer as "reverses an exit or a sale" and answers `NotFound("sale")` when no sale exists, so the event of a `DebtWaived` reversal would fail on each of the outbox's 10 tries (about 43 minutes) and stay marked as failed. A `grain_debt` `Correction` never reached that error, as both its lines are the partner's; it is ignored by name all the same. The reversal of a loss or of a decrease adjustment of grain reaches it too and has no transfer purpose: `finance` asks the stock for the kind of the original movement and ignores it.
- `MovementRegistered` gains `reverses_transfer_purpose: Option<TransferPurpose>` (additive, `#[serde(default)]`; set on every `Reversal` of a `Transfer`, from the reversed movement), besides `grain_debt_action_id` (D2.3).
- `finance` answers **Ignored** for a `Reversal` whose `reverses_transfer_purpose` is `debt_waived` or `correction`, **before** the `NotFound` fallback. An old event without the field keeps today's path (no `DebtWaived` exists before this release).
- Test: a waiver's reversal (and an offset's) is applied once, `finance` writes nothing, the inbox records it, no retry.

### R5.2 The race is decided in `finance`, under the title lock (DBA 1)

`inventory`'s pre-check (R4.2.2) is **advisory** (it gives the user the 422 early). The decision is taken in `finance`'s event transaction:
1. lock the charge's title `FOR UPDATE` (D2.11, `id` order with any other title of the transaction);
2. re-evaluate `has_live_settlement_except_reversal` on the locked rows;
3. none → full `reversal` (`grain_debt_charge_reversed`), sale `Canceled`; some → the title stays as it is, sale `Reverted` (R2 worklist).
A settlement register racing it locks the same title: it either sees the title retired (422 `title_reversed`) or commits first and the event takes branch 3b. Concurrency test (many runs): settlement register vs event application ends in exactly one of those two outcomes; never a deletion, never a stuck event.

### R5.3 Undoing the late settlement retires the title (CR 3)

When a settlement is removed (estorno da baixa, "Estornar o Não cobrar", or any other undo of a settlement) on a title whose sale is a **`Reverted` grain-debt charge** (R5.5's marker), and after it no live settlement except `reversal` remains, the **same use case**, in the same transaction and under the title lock, retires the title with a full `reversal` (`grain_debt_charge_reversed`) and sets the sale `Canceled`. Test: race → sale `Reverted` → reverse the settlement → title "Estornado", sale `Canceled`, nothing deleted.

### R5.4 `created_by` of the reversal (CR 4, DBA 4)

Chosen: `MovementRegistered` gains `actor_user_id: Option<Uuid>` (additive), set by every movement a user starts (routes) and `None` for system ones. For `grain_debt_charge_reversed`, `created_by` = that field (the member who reversed the charge); `NULL` when absent. Text for ADR 0042's owner (R5.6) amends D2.R 3 accordingly; every other `reason_code` keeps `NULL` for events.

### R5.5 Fail closed: no path deletes a charge's receivable (DBA 2)

- **Marker in `finance`'s own data:** M-F1 is no longer "none": `finance.sales.grain_debt_action_id UUID NULL` (additive, nullable; set only by G3a's typed-price branch; partial index `WHERE grain_debt_action_id IS NOT NULL`, `CONCURRENTLY`). Every decision below reads this column, never the event's optional fields.
- **Today's soft-delete branch of step 5 refuses** when the sale has `grain_debt_action_id`: it returns an error (`UseCaseError::Rule`, logged with the sale id) instead of setting `deleted_at`. Under option (B) this branch is never reached (the inventory route refuses first, R5.7); under (A) G3b's branch handles the event before it.
- **Manual title routes:** `DELETE /titles/{id}` and `POST /titles/{id}/purge` accept only `manual` titles today (`finance` titles doc); the developer confirms it in G3a and GD-14 includes both routes on a charge's title (422, nothing changed). If either accepts a `sale` title, G3a adds the refusal.
- **GD-14 (strengthened):** after **every** scenario (reversal with and without settlements, the race both ways, the late settlement undone, an event missing the new fields, the two manual routes), a database assertion: the charge's title exists, `deleted_at IS NULL`, and the company's title count is unchanged.

### R5.6 Text for ADR 0042's owner (D2.R, D9.R) (CR 5, DBA 3)

**Withdrawn as built (R5.9):** no code of its own, no change to ADR 0042 nor to the CHECK.

To be folded into ADR 0042 by its owner (this ADR changes nothing there by itself):
- **D2.R 1, full reversal, titles allowed:** add "a `sale` receivable of a grain-debt charge (`sales.grain_debt_action_id` set) whose charge transfer was reversed (#127, ADR 0046 R4/R5)".
- **D2.R 3 table:** add `grain_debt_charge_reversed` | "Cobrança da dívida de grão estornada". Add: "`created_by` = the event's `actor_user_id` for `grain_debt_charge_reversed`; `NULL` for the other event codes."
- **D9.R `offsets_reason_code_check`:** the list gains `grain_debt_charge_reversed`, by a migration of its own: `add_offsets_reason_code_grain_debt_charge` (in G3b), versioned **after** R2 1-0a's `add_offsets_reversal_purpose`:
  - guard: D9.R's full-text guard (`finance.assert_offsets_checks_known()`, #140 A11.1), whose accepted set for this CHECK becomes every combination of the base list ± `commission_reversed` (ADR 0037 §13 option 2) ± `grain_debt_charge_reversed`;
  - proof before the change: `SELECT count(*) FROM finance.offsets WHERE (<new expression>) IS NOT TRUE` = 0;
  - drop and re-add the CHECK `NOT VALID`; `VALIDATE` in the **next** migration;
  - down: refuses while any row has `reason_code = 'grain_debt_charge_reversed'`, then restores the previous text by content;
  - tests: both orders against S-P's widening and #140 N1d's `commission_reversals` widening (and with/without `commission_reversed`), up and down, the guard passing at each step.

### R5.7 Slices (CR 2, DBA 5) — replaces R4.4's rows

| Slice | Content | Depends on |
|---|---|---|
| **G3a** | typed-price branch of step 3 (only with `grain_debt_action_id` + origin `grain_debt`, R2.7), `sales.grain_debt_action_id` (M-F1), the fail-closed refusal of the soft-delete branch (R5.5), `find_shareholder_ids`, `find_board_prices_in_effect`, `find_sale_titles_by_movement`, the **Ignored** branch for `debt_waived`/`correction` reversals (R5.1); confirms the manual title routes | I-0 (with `reverses_transfer_purpose` and `actor_user_id`); ships **with G2** |
| **G3b** | step-5 branch (R5.2), the late-settlement retirement (R5.3), `add_offsets_reason_code_grain_debt_charge` + validate (R5.6), `find_charge_title_state` | R2 1-0a, 1-0b1, 1-0b2 on `main` |
| G2 | as before (R2-Q1 decided, R6); with option **(B)** the charge-reversal path answers 422 `grain_debt_charge_reversal_unavailable` **in the inventory route, before any write**, until G3b is on `main` (then the pre-check of R4.2.2 replaces it); with option (A), G2 ships with G3b | G1, R1, the residue configuration (R3.3), R4-Q1 |

### R5.8 Finding → change

| Finding | Change |
|---|---|
| CR 1 | R5.1; test |
| CR 2, DBA 5 | R5.7 G3a/G3b; (B)'s 422 in the inventory route |
| CR 3 | R5.3; test |
| CR 4, DBA 4 | R5.4 `actor_user_id` |
| CR 5, DBA 3 | R5.6 text for ADR 0042 and the migration |
| DBA 1 | R5.2 decision under the title lock; concurrency test |
| DBA 2 | R5.5 `sales.grain_debt_action_id`, fail-closed branch, GD-14 on the database, manual routes |

### R5.9 As built in `finance` (2026-12-30, SOC-08)

Where it differs from the text above, this is the rule:
- **Reason:** `sale_canceled` ("Venda cancelada"), which the database already accepts. There is no `grain_debt_charge_reversed` and `offsets_reason_code_check` is not widened.
- **Author:** `created_by` = the event's `actor_user_id`, only for a sale with `grain_debt_action_id` stored. Any other sale undone by an event keeps `ticket_reversed` and no author.
- **The race (R5.2)** is decided by the title's `version`, with no new lock: who commits second is refused, and the event, delivered again, reads the payment and ends the sale `Reverted` with the bill as it was.
- **R5.3** is in `retire_undone` (`usecases/reversal.rs`), which every undo of a payment already calls: the last one retires the bill and ends the sale of a charge `Canceled`. Any other sale in that case stays `Reverted`.
- **R5.5's refusal is gone with the branch it closed:** a sale's bill is always reversed, never removed. `finance` refuses the event for good in no case; it only tries again while the charge itself was not applied.
- The bill's label is "Estornada" (SOC-P4), as in the filter and in the history of the debts.

## R6. Revision 6: R2-Q1 and R2-Q8 decided (user, 2026-12-15)

Source: `docs/delivery/decisions.md`, entry "2026-12-15" ("aceito todas as recomendações"; EST-07/EST-08 texts approved).

| Question | Decision | Effect |
|---|---|---|
| R2-Q1 | (a): a charge below the lousa of the day, or with no lousa in effect, only by the company's owner; 422 `charge_below_board_price_owner_only` for anyone else | R2.1's rule is the decided rule (R3.1's wait is over). G2 no longer waits on a question: it depends on G1, R1 and the owner configuring the residue product of each grain in production (R3.3's release gate), and on R4-Q1 for how its reversal ships (R5.7) |
| R2-Q8 | approved: M-I0's `UNIQUE (company_id, id)` on `inventory.products`, `inventory.harvests` and `inventory.movements` (the last `CONCURRENTLY`) | G1's migrations no longer wait; the fallback of R2.9 (simple FKs) is withdrawn |

All R2.15 recommendations were accepted in the same entry, except P-1, and the PO folded them into the spec (`agent/po-inventory` @ `791fdcb8`). The full list, which replaces R2.14's pending list:

| Question | Decision | Effect on this ADR |
|---|---|---|
| R2-Q2 | reason 10..200, #140's text | as D3.4/R2.13; G4a/G4b no longer wait |
| R2-Q3 | (a) unmark with waiting tickets only with the confirmation; the assistant never unmarks | R2.2 built as written: `release_waiting_tickets` **accepted** (R3.3's "not accepted yet" withdrawn; fragment updated); O1 builds it |
| R2-Q4 | (a), widened: **any** manual increase into a negative partner balance (`Correction` from the company's own stock, manual `Entry`, increase `Adjustment`; single route and batch) is the owner's only; anyone else 403 `forbidden` | R2.3/R3.2: now built, in G5 (with the history sources); invariant GD-15: those three shapes by a non-owner are refused, by the owner accepted and shown as `manual` coverage |
| R2-Q4b | yes, the alert covers "Dono a confirmar" | O3 proceeds after O1 |
| R2-Q5 | moot: S1's opening quantity is 0 | DF-8 writes no opening `Entry`; D10's DF-8 bullet does not run |
| R2-Q7 | per harvest: the company's residue balance = physical count + partners' negative residue, per (product, harvest) | D4, R2.11 |
| R2-Q8 | approved | M-I0 in G1 |
| Q-1 | (a) a "Vencimento" field, default today, up to today + 365 | `due_on` stays in the contract (R2.1) |
| Q-31 | (a) "Abater" keeps owner or `movement:create` (replaced 2026-12-29 by SOC-P5: only the owner) | as D3.5 |
| **P-1** | **conditional** on the S1 conversion simulation: the rule of D3.7 (the conversion moves the company's own stock and is refused when it is short) stands; if the simulation shows it refused because the corn already left physically, the rule goes back to the user before #128 S3 builds it | D3.7 unchanged; #128 S3 waits for the simulation's outcome |

Not decisions, still to do: R2-Q6 is a read-only production check (the residue product's category) before S5 is used; Q-30 stays with the PO (the recommended (a) needs nothing new here).

The PO folds R2-Q1 into the spec (AC-8/AC-9: below the lousa or without one, owner only) and the module docs (`stock-balances.md`, Grain debts). R2.14 and R2.15 read with these two removed. **R4-Q1 was decided later (R7.1); R7-Q1 and R7-Q2 too (R8).** Open with the user: only P-1's conditional return after the simulation.

## R7. Revision 7: R4-Q1 decided and the residue products as they are in production (user, 2026-12-15 night, 2)

Source: `docs/delivery/decisions.md`, entry "2026-12-15 (night, 2)". This answers R2-Q6 (the read-only check).

### R7.1 R4-Q1 decided: the charge ships after R2

G2 ships **after** R2's "Estornado" (G3b, with R2 1-0a, 1-0b1, 1-0b2) is on `main` (option (A) of R4.4). If it is ever released earlier, it is without "Estornar a cobrança": option (B)'s 422 `grain_debt_charge_reversal_unavailable` in the inventory route (R5.7). The slice tables read: G2 depends on G1, R1 and G3b. Nothing about it remains open with the user.

### R7.2 The facts

The company's two residue products **exist** and are **not grain**: the corn residue (category `animal_feed`, sub-item `cracked_corn`, kilograms) and the soybean residue (`animal_feed`, `soybean_meal`, kilograms). Partners' negative balances exist in both (several partners each, every one with `harvest_id` NULL, as for any product outside `Grain`). Quantities stay in the user's conversation (I-1).

### R7.3 Residue is never decided by category `grain` (request 1)

"Is residue" = `products.is_residue` (R2.4) **or** the product is some grain's `residue_product_id`. A category is never used to decide it: not `grain` (which residue is not) and not `animal_feed` (other feeds exist that are not residue). "Is grain" = category `Grain`, used only where harvests or a price per saca are needed. Every place:

| Place | Rule | With the production facts |
|---|---|---|
| Charge (D3.3) | refused when not `Grain` (`grain_debt_charge_not_grain`) **or** residue (`residue_debt_grain_only`); the residue check runs first, so the message is the quirera one | the residue products are refused by both; there is no window before the configuration (the not-grain check already holds), so **R2.4's rollout gate (configure before G2) is no longer needed for the charge**; it stays for S5 (R2, R3) |
| Sócio conversion (D3.7, #128 S3) | the same two checks | refused for quirera; S1's quirera stays in sacas (AC-33) |
| Waive (D3.4) | any category | allowed for residue, with R7.4 |
| Offset / "Abater" (D3.5) | `Grain` only (`grain_debt_offset_not_grain`) | not applicable to residue (R7.4) |
| `POST /movements` / batch `Sale` to a partner (R2.4, F5) | refused when the product is residue (`residue_debt_grain_only`) | applies to both residue products once configured |
| I-K8 reads (`find_negative_partner_balances`) and `GET /grain-debts` | any category; `is_residue` from the rule above; `category` and `unit` answered | the residue negatives are listed, marked `is_residue: true`, with `harvest_id` null ("Sem safra") |
| Residue entry (D7.3) | `harvest_id` = the ticket's harvest only when the residue product is `Grain`, else `None` | always `None` |
| Residue settings (D7.1) | the crop check applies only to a `Grain` residue product | not applicable |
| `finance` | step 1 ignores every movement whose category is not `grain` (on `main`) | see R7.5 |

### R7.4 "Não cobrar" and "Abater" on residue balances without harvest (request 2; **decided R7-Q1 (a), user 2026-12-15 night, 3**, R8)

- **"Não cobrar" a quirera debt:** the owner waives one partner's residue balance, per balance, with a reason (D3.4 unchanged). The "same product and harvest" own-stock rule reads, for a product without harvests, **the company's own balance of that residue product, sem safra** (the only balance it has). It is refused while that balance is short (`insufficient_stock`, Q-6 (a)): #140 W-4 (a). The company's own residue enters by S5 (each new ticket's impurity) and by DF-7's adjustment (own = physical count + the partners' negative residue, R2-Q7), so after DF-7 the waivers of the other partners pass; the system total stays equal to the warehouse before and after a waiver (GD-12).
- **"Abater com o saldo":** not offered for residue (no harvests to move between; a partner cannot hold a positive and a negative balance of the same residue at once). The row's `actions.offset` is `false`.
- **Paying quirera in grain (Q-30 (a)):** a delivery of the residue product under the partner (an inbound ticket of that product) nets the debt; the history shows it as `delivery` ("Quitada com grão", R2.3). Nothing new.
- **Order:** R1 (settings) → S5 (R2, R3) → DF-7 → residue waivers. Before DF-7 every residue waiver is refused by the own-stock rule, which is correct, not a defect.

### R7.5 Consequence of `finance` ignoring non-grain movements

Because both residue products are `animal_feed`, `finance` (step 1) does nothing for any of their movements:
- an outbound residue ticket from the company's own stock (a quirera sale, AC-22) creates **no sale and no receivable**; the money of a quirera sale is not in the system unless typed as a manual title;
- a partner's residue withdrawal creates no withdrawal fee (consistent with "quirera is never charged in money");
- residue entries (S5) and waivers write nothing in `finance` (as intended);
- the harvest position and the receiving capacity never count quirera as corn (good).
Recording quirera **sales** to buyers in `finance` would be a `finance` change (treat an own-stock exit of a residue product as a sale), outside #127 as specified; for the PO as a possible backlog item (R7-Q2).

### R7.6 The configuration only points to existing products (request 3)

Rule (D7.1, R1): the residue settings **select existing products of the active company**; no route, job or migration of #127 **ever creates a product** (Q-11 (a)). `PUT /residue-settings` accepts only the id of a product that exists in the company, is not removed, is in kilograms, is not the grain itself and is not a grain; anything else is 404 or 422 as D7.1 says. In production the owner selects the corn residue product for corn and the soybean residue product for soybean (both exist). Test: no `INSERT INTO inventory.products` is reachable from #127's code paths (enumeration), and `PUT` with an unknown id answers 404 and creates nothing.

### R7.7 Perguntas para o usuário (pt-BR)

1. **R7-Q1. "Não cobrar" a quirera que um parceiro deve.** A quirera não tem safra. Proposta: (a) o "Não cobrar" tira do estoque de quirera da companhia (que só passa a existir depois que a limpeza começar a lançar o resíduo e depois do ajuste pela contagem física); antes disso é recusado; "Abater com o saldo de outra safra" não aparece para quirera; a entrega de quirera em nome do parceiro abate sozinha. (b) Zerar a dívida de quirera do parceiro sem tirar do estoque da companhia, como perda registrada com motivo, já agora (exige que o ajuste da contagem física deixe a quirera da companhia só na contagem, sem somar o que os parceiros devem). **Recomendação: (a)**: o estoque do sistema continua igual ao do armazém e segue a regra que você já decidiu (não cobrar só com estoque próprio).
2. **R7-Q2 (para saber; vai ao PO). Venda de quirera não gera conta a receber hoje**, porque a quirera está cadastrada como ração (não como grão) e o financeiro só trata grão. Quer que a venda de quirera pela balança passe a gerar a conta a receber do comprador? **Recomendação:** registrar como item do backlog, fora do #127.

### R7.8 Request → change

| Request | Change |
|---|---|
| R4-Q1 | R7.1; G2 after G3b |
| (1) residue never by category grain | R7.3 table; R2.4's gate relaxed for the charge |
| (2) waive/abater on residue without harvest | R7.4 proposal; R7-Q1 |
| finance consequence | R7.5; R7-Q2 |
| (3) existing products only | R7.6 rule and test |

## R8. Revision 8: R7-Q1 decided, R7-Q2 moved to the backlog (user, 2026-12-15 night, 3)

Source: `docs/delivery/decisions.md`, entry "2026-12-15 (night, 3)".

| Question | Decision | Effect |
|---|---|---|
| R7-Q1 | **(a)** as R7.4 proposes: a quirera "Não cobrar" takes from the company's own residue balance (sem safra) and is refused until S5 posts residue and DF-7 is done; "Abater" is not offered for residue; a delivery of quirera nets the debt. Option (b) (zero a partner's quirera without own stock, as a recorded loss) only on the user's explicit request, case by case; #140 W-4 stands | R7.4 is the decided rule and is built with G4a/G4b (no extra code: D3.4's checks already give it); order R1 → S5 (R2, R3) → DF-7 → residue waivers. No route or flag for (b) is built: a case-by-case (b) is an operational run under AC-32 with the user's "pode aplicar" |
| R7-Q2 | a **separate backlog item**: residue sales generate the buyer's receivable in `finance`, priority right after #127's residue part | **not in ADR 0046.** R7.5's consequence stays true until that item is built; that item gets its own spec and design |

Open with the user for #127 S1–S5: only P-1's conditional return (after the S1 conversion simulation).

## R9. Revision 9: S6 and S7, the per-ticket service charge and "Receber do cliente" (user, 2026-12-15: G-18/Q-18 (a), Q-33 (a) with a per-contract exit override)

**Sources.** Spec #127 rev 6 (`agent/po-inventory` @ `108c0a25`): AC-26 to AC-31, target model rule 6, C-3, the S6/S7 rows; `backend/crates/finance/docs/service-contracts.md` on that branch (Rules, "Automatic billing per ticket", line 13); ADR 0034 (D3 ports, D5 statements, D14 receiving capacity, D15 W1); ADR 0042 D2.R (full `reversal`, "Estornado") and R5.6 above for the reason-code widening; the code on `origin/main` (`finance` `movement/apply.rs`: `correct_link`, `revert_link`, `measure`; `app/src/jobs/`). Track **Full** (money, events, migrations). Reviews: Database Architect (R9.6), Code Reviewer, QA [Security] (R9.3 job isolation, R9.4 receipt, R9.5 refusals). Owner of every slice: the `finance` lane, after S5 (R3) and after G3b.

**User decisions folded in.** G-18 / Q-18 (a): the per-ticket charge is made at the grain's **entry**, on every inbound ticket (Prado: 26.310 sc in → R$ 78.930,00, not R$ 70.620,00 at exit), because cleaning has technical shrink and residue; an outbound ticket creates no service charge; the withdrawal fee keeps W1 (AC-29). **Q-33 (a), user 2026-12-15:** every per-ticket contract charges at entry **by default**; a contract may be set, explicitly, to charge at exit instead (the override, slice S6x). General rule unchanged: depositors' cleaning and drying are charged at withdrawal (`stock-and-pricing.md` step 4); the per-ticket charge is a separate mechanism for service clients. Append-only: a charge is never removed, it is retired as "Estornado" (ADR 0042 D2.R).

### R9.1 Where it lives

| Decision | Owner | Why |
|---|---|---|
| The per-ticket mode, its charge point, its category | `finance` (`ServiceContract`) | AC-26: the price table **is** a #84 service contract (Q-17 (a)); no new aggregate |
| The charge of one ticket | `finance` (a `ServiceStatement` of kind `per_ticket`, one ticket) | reuses what a statement already guarantees: priced items frozen at billing, the title of origin `service_statement` (generated, `title_generated` on remove), billed-once, the derived figures (billed, received, open), export, purge, flags. A second record type would duplicate all of it |
| Which tickets are charged | `finance`, from `inventory`'s `MovementRegistered` (already consumed) and `weighing`'s `find_service_tickets` (port, ADR 0034 D3, already has direction, `third_party`, `net_weight_kg`, `final_weight_grams`, `scale_code`, `second_weighing_at`, `stock_status`, `stock_movement_id`) | **no new event, no change in `weighing` or `inventory`** |
| The receipt spread over open charges | `finance` (new `Receipt`, settlements tagged with it) | settlements are `finance`'s |

### R9.2 The contract in per-ticket mode (S6a; AC-26)

New fields on `ServiceContract` (and its routes, register/get/list/update):

| Field | Type | Rule |
|---|---|---|
| `billing_mode` | `BillingMode`: `Statement` (default, today's #84 behaviour) or `PerTicket` ("Cobrança automática por ticket") | set on register, **never changed** afterwards (422 `service_contract_billing_mode_fixed`, "O modo de cobrança não muda depois do cadastro. Encerre esta tabela e cadastre outra.", proposed) |
| `charge_on` | `ChargePoint`: `Entry` (default) or `Exit` | only meaningful for `PerTicket`; `Exit` on a `Statement` contract → 422 `invalid` on `charge_on`. Set on register only, never changed (same 422 code), so one contract never charges the same grain at entry and at exit. **Exposed in the API only from S6x**; until then the field is not accepted (400 unknown field) and every per-ticket contract is `Entry` |
| `per_ticket_category_id` | `Option<Uuid>` | required for `PerTicket`, absent for `Statement` (`invalid`): an `Income` category of the company, not removed (`category_kind_mismatch` otherwise, another company's id as nonexistent), as a statement's `category_id`; the screen proposes "Receita de limpeza" / "Receita de secagem" by the lines. Changeable while open (applies to charges made after) |
| `delivery_until` | `Option<NaiveDate>` | **open-ended** for `PerTicket` (AC-26): may be `null`; still required for `Statement`. W1's window with `null` has no end (`delivery_from ≤ withdrawn_on`) |

Rules for `PerTicket` (use case, register and update):
- **One open table per client and product:** at most one `PerTicket` contract not closed and not removed per `(company, partner, product)` (409 `service_contract_per_ticket_exists`, "Este cliente já tem uma tabela de cobrança por ticket aberta para {produto}.", proposed; a partial unique index makes a race a 409 too). A `Statement` contract of the same client and product may coexist; a ticket is still linked to at most one contract (unique `ticket_id`).
- **Lines:** `PerSack` or `PerTon` only (Prado: cleaning `PerSack`). `PerSackPerMoisturePoint` → 422 `per_ticket_moisture_pricing` ("A cobrança por ticket aceita preço por saca ou por tonelada. Secagem por ponto de umidade é cobrada por medição.", proposed): a ticket with a missing or ambiguous moisture would sit unbilled with no one choosing it (R9-Q3). The lines keep #84's rule: changeable only while the contract has no `Confirmed` statement (`service_contract_billed`); a new price is a new table (close this one, register another; R9-Q2).
- **No manual statement:** `POST /service-statements/preview` and `POST /service-statements` on a `PerTicket` contract → 422 `per_ticket_contract_no_statement` ("Esta tabela cobra cada ticket sozinha; não há medição.", proposed). `POST /service-statements/{id}/reverse` on a `per_ticket` statement → 422 `per_ticket_statement_reverse` ("A cobrança de um ticket é estornada desfazendo o ticket na balança. Para não cobrar, use «Não cobrar» na conta a receber.", proposed). This keeps the existing reverse route's soft delete of the title away from per-ticket charges (append-only).
- **Links:** manual link (`POST /service-contracts/{id}/tickets`) is **allowed** on a `PerTicket` contract with #84 D3's checks plus the period; it is how tickets posted before the table existed are brought in (a data-fix run, R9-Q4) and how the office catches a ticket the automatic link skipped. Unlink: #84's rule (only unbilled links).
- Every other #84 rule holds (number, close/reopen, remove, attachments, W1, D14). D14: an open `PerTicket` contract leaves the client's balances of the product out of the receiving capacity, as any open service contract (Prado's soy is service grain).

### R9.3 The charge (S6a, S6b; AC-27, rule 6)

**Automatic link (S6a, in `apply.rs`, the `Entry` branch, before `correct_link`).** An `Entry` of category grain with `source_ticket_id` whose ticket has **no link**: `finance` reads the ticket once (`find_service_tickets`, company of the actor) and, when it is inbound, not `third_party`, its owner is a partner `P` and its product `X`, and `P` has an open `PerTicket` contract of `X` whose period covers the ticket's Brasília date (`second_weighing_at`), it inserts the link as the `System` (`measured_grams` = the entry's positive delta for `P` and `X`, `entry_movement_id` = the movement) and levels W1 exactly as link register does (cause `ticket_linked`), in the inbox transaction, with the contract's version bump (no compare; a concurrent `PATCH` gets its own 409). Audit `finance.service_ticket_link.auto_register` (System). The `Posted` check of D3 is replaced here by the entry itself (weighing marks `Posted` asynchronously). Both charge points auto-link: under `Exit` the links still feed W1's measured quantity and are never charged. Effect on W1: a per-ticket client's inbound tickets are measured with no manual link; W1's rule itself is unchanged (AC-29).

**The charge (S6b): one writer, a job.** `ChargeServiceTicketsUseCase` (finance, `System` actor, run every minute by `app/src/jobs/service_ticket_charges.rs`, per company that has an open or closed `PerTicket` contract not removed, as the existing per-company jobs; at most 200 candidates per company per run, oldest first). One writer serves the three ways a ticket becomes chargeable: a fresh entry, a manual link of an older ticket, and a charge freed after its settlements were undone (R9.5); it reads `weighing` outside any settlement use case, and a failed run is simply retried next minute.
- **Candidates, `Entry` contracts:** links of the contract with `statement_id IS NULL`, `measured_grams > 0`, `entry_movement_id IS NOT NULL`. **`Exit` contracts:** S6x (R9.3.1).
- For each, after one batched `find_service_tickets`: the ticket must be `Posted` with `stock_movement_id` = the link's `entry_movement_id` (else skipped this run: a revert or repost is in flight); the basis weight by the contract's `billing_basis` (`NetBeforeDiscounts` for Prado: `net_weight_kg × 1000`), > 0.
- **Transaction per ticket:** lock the link `FOR UPDATE` and re-check `statement_id IS NULL` and `entry_movement_id` (else skip); bump the contract's version; insert the statement (`kind = per_ticket`, `issued_on` = today in Brasília, `category_id` = the contract's `per_ticket_category_id`, `charged_ticket_id`, `charged_movement_id` = the entry, one item per line priced and rounded exactly as D5 (`i128`, half up per ticket and line), `total`); set the link's `statement_id`; insert the receivable: client, origin `ServiceStatement(id)`, the category, described **"{Serviço} de {produto} · ticket {código} em {dd/mm/aaaa}"** (Serviço = "Limpeza", "Secagem" or "Limpeza e secagem" by the lines; the date is the ticket's weighing date; AC-27 "Limpeza de Soja · ticket 1234 em 05/11/2026"), one installment due by the contract's terms counted from `issued_on` (`Term` days or date, `OnDelivery` on `issued_on`); audit `finance.service_ticket_charge.create` (System, subject the client). A duplicate is impossible: the link's `statement_id` and the unique live `charged_ticket_id` (R9.6).
- **Why `issued_on` is the charge date, not the ticket's:** a ticket linked later (an older ticket, a repost) never creates a receivable born overdue or dated in a closed month (#129/ADR 0045); the ticket's date stays in the description and in the item (`second_weighing_at`).
- **An outbound ticket of an `Entry` contract creates no charge** (rule 6; nothing in the `Exit` branch for it); its withdrawal follows W1 (AC-29).
- **Prado's figure (AC-27):** Σ over the inbound tickets of `round_half_up(net_grams × 300 / 60_000)`; on the user's totals 26.310 sc × R$ 3,00 = R$ 78.930,00 (per-ticket rounding may differ by cents from the product of the totals; the test uses synthetic tickets).

#### R9.3.1 The exit override (S6x; Q-33 (a) "unless the contract says otherwise")

- `charge_on = Exit`, set explicitly on register (S6x accepts the field; the column exists from S6a with both values, so S6x needs **no migration**).
- **Candidates:** the client's withdrawals (`finance.withdrawals`) with a `ticket_id`, of the contract's product, `Pending` or `Priced`, `withdrawn_on` inside the period, created after the contract, and no live `per_ticket` statement for that ticket. The ticket must be outbound and `Posted` with `stock_movement_id` = the withdrawal's `movement_id`. The charge is the same function (statement `per_ticket`, `charged_movement_id` = the exit movement; no link).
- **Unchanged:** W1 still waives the withdrawal fee up to the measured inbound quantity; the inbound tickets are still auto-linked (measured) and never charged.
- Retirement: as R9.5, triggered by the reversal of the exit movement.

### R9.4 "Receber do cliente" (S7; AC-30, AC-31)

`POST /receipts/preview` and `POST /receipts`, body `{ partner_id, account_id, amount, received_on }`; the register adds `expected_plan: [{ title_id, installment_number, amount }]`. Owner or `settlement:create` (AC-30's proposal, R9-Q5); `GrainMerchant` router (service routes).
- **What it pays:** the open installments of the partner's receivables of origin `service_statement` (per-ticket and statement), of the active company, not removed, not retired (`reversed_by_offset_id IS NULL`). Order: `due_on`, then the ticket's `second_weighing_at` (per-ticket items; a statement's `issued_on`), then title `created_at`, `id`, `installment_number` (AC-30 "oldest due date first, then oldest ticket"). The plan takes each in turn up to `amount`; the last one may be partial.
- **Checks:** `amount` > 0 and within the money cap; `received_on` not in the future and not before the account's opening; the account is the company's and live (404); the partner exists (404); no open installment → 422 `receipt_nothing_open` ("Este cliente não tem cobranças em aberto.", proposed); `amount` above the total open → 422 `receipt_exceeds_open` ("O valor passa do total em aberto ({total})."); a closed month follows ADR 0045 as settlement register does.
- **Preview** answers the plan (per installment: title, description, due, open before, paid, open after), `total_open`, `remaining_open`; it writes nothing.
- **Register, one transaction:** lock the plan's titles `FOR UPDATE` in `id` order (ADR 0042 D2.11), recompute the plan from the locked rows; different from `expected_plan` → 409 `receipt_changed` ("As cobranças mudaram desde a prévia. Confira e tente de novo."); insert the `Receipt` (`finance.receipts`), one `Payment` settlement per installment of the plan (interest 0, discount 0, `settled_on` = `received_on`, `receipt_id`), each with its transaction as every settlement (`In`, origin `Settlement`, description "Recebimento de {cliente}"), the titles saved with their versions; audit `finance.receipt.register` (receipt, settlements, titles).
- **Reverse (AC-31):** `POST /receipts/{id}/reverse` (owner or `settlement:delete`): every settlement of the receipt is removed with the existing estorno-da-baixa mechanics (settlement and its transaction), in one transaction under the titles' locks, then the receipt's `reversed_at`, `reversed_by` (guarded `WHERE reversed_at IS NULL`; 0 rows → 422 `receipt_reversed`), then R9.5's hook; audit `finance.receipt.reverse`. The receipt row stays (history).
- **One receipt, one undo:** `DELETE /settlements/{id}` and `PATCH /settlements/{id}` on a settlement with `receipt_id` → 422 `settlement_in_receipt` ("Esta baixa faz parte de um recebimento. Estorne o recebimento inteiro.", proposed), `error.receipt_id`. Only new rows have `receipt_id`, so no existing settlement changes behaviour.
- `GET /receipts/{id}` and `GET /receipts?partner_id=` (owner or `title:read`).
- **Known limitation:** the account shows one entry per settled installment (grouped by `receipt_id` on screen), not one entry of the whole amount; one entry per receipt needs ADR 0043's transaction uses (1-B) and is left to it.

### R9.5 Undo: the ticket is reverted, never a removed receivable (S6c; AC-28 under the append-only rule)

AC-28's "its unsettled receivable is removed" is superseded by the user's append-only rule (EST-03, this brief): **the receivable is retired, never removed.** For the PO to align AC-28 and the finance doc's Rules line (C-3; not a question).

- **Trigger:** a `Reversal` whose `reverses_id` is a live `per_ticket` statement's `charged_movement_id` (in `apply.rs`'s reversal branch, beside `revert_link`; a redelivered event changes nothing).
- **In `finance`'s event transaction, under the title lock** (`FOR UPDATE`, as R5.2): no live settlement except `reversal` → a **full `reversal`** (ADR 0042 D2.R, `Title::reverse`): one `finance.offsets` row `purpose = 'reversal'`, `reason_code = 'service_ticket_reverted'`, `reason` "Ticket desfeito depois da cobrança" (proposed), `created_by` NULL (event), `settled_on` by D2.R 2; the title stays, "Estornado"; the statement `Reversed` (`reversed_at`); the link's `statement_id` cleared. The repost's entry remeasures the link (existing) and the job charges it again (AC-28 "the repost creates a new charge").
- **With a live settlement:** nothing about money changes; the statement keeps `Confirmed` and its link; `service_statements.charged_movement_reversed_at` is set (the only stored mark), so the ticket shows **"Ticket alterado depois da cobrança"** (AC-28, #84 AC-17's flag, now also for per-ticket charges). The repost is **not** charged while the old charge stands (R9-Q1 (a)): one ticket, one live charge.
- **The hook (shared with R5.3):** every use case that removes a settlement (estorno da baixa, the receipt's reverse, "Estornar o Não cobrar", any other undo) calls `finance`'s internal `after_settlements_removed(title_ids)` in its transaction. For a title whose `per_ticket` statement has `charged_movement_reversed_at` set and no live settlement except `reversal` left, it retires the title (`service_ticket_reverted`, `created_by` = the member), sets the statement `Reversed`, clears the link; the job then charges the reposted ticket at its new weight. One function for R5.3 and this; whichever slice lands first (G3b or S6c) builds it.
- **Fail closed:** no path deletes a per-ticket title: title `remove` refuses it (`title_generated`), the statement reverse refuses it (R9.2), the old soft-delete branch is never reached. ST-9 asserts it on the database after every scenario (as GD-14).
- **Text for ADR 0042's owner (D2.R 1, D2.R 3, D9.R):** full reversal allowed on "a receivable of a `per_ticket` service statement whose charged movement was reversed (#127 S6, ADR 0046 R9.5)"; reason code `service_ticket_reverted` | "Ticket desfeito depois da cobrança"; `created_by` NULL for the event, the member for the hook.

### R9.6 Migrations (finance; all additive; the DBA reviews)

| # | Migration | Content | Slice |
|---|---|---|---|
| M-F2 | `add_service_contract_billing_mode` | `service_contracts`: `billing_mode TEXT NOT NULL DEFAULT 'statement'`, `charge_on TEXT NOT NULL DEFAULT 'entry'`, `per_ticket_category_id UUID NULL REFERENCES finance.categories (id)`; `ALTER COLUMN delivery_until DROP NOT NULL`; CHECKs `NOT VALID`: `service_contracts_billing_mode_check` (`IN ('statement','per_ticket')`), `service_contracts_charge_on_check` (`IN ('entry','exit')`), `service_contracts_charge_on_mode_check` (`billing_mode = 'per_ticket' OR charge_on = 'entry'`), `service_contracts_per_ticket_category_check` (`(billing_mode = 'per_ticket') = (per_ticket_category_id IS NOT NULL)`), `service_contracts_until_required_check` (`delivery_until IS NOT NULL OR billing_mode = 'per_ticket'`). `service_statements`: `kind TEXT NOT NULL DEFAULT 'statement'`, `charged_ticket_id UUID NULL`, `charged_movement_id UUID NULL`, `charged_movement_reversed_at TIMESTAMPTZ NULL`; CHECKs `NOT VALID`: `service_statements_kind_check` (`IN ('statement','per_ticket')`), `service_statements_per_ticket_shape` (`(kind = 'per_ticket') = (charged_ticket_id IS NOT NULL AND charged_movement_id IS NOT NULL)`), `service_statements_reversed_mark_shape` (`charged_movement_reversed_at IS NULL OR kind = 'per_ticket'`). A `DO` block proves no existing row fails any of them before the change | S6a |
| M-F3 | `validate_service_billing_mode` | `VALIDATE` the CHECKs of M-F2; partial unique index `service_contracts_one_open_per_ticket_key (company_id, partner_id, product_id) WHERE billing_mode = 'per_ticket' AND closed_at IS NULL AND deleted_at IS NULL` (covers no existing row: all are `statement`); partial unique index `service_statements_live_ticket_charge_key (company_id, charged_ticket_id) WHERE kind = 'per_ticket' AND status = 'confirmed'`; index `service_ticket_links (company_id, service_contract_id) WHERE statement_id IS NULL` for the job (small tables, in the transaction; the DBA may ask for `CONCURRENTLY`) | S6a |
| M-F4 | `add_offsets_reason_code_service_ticket` (+ validate in the next) | `offsets_reason_code_check` gains `service_ticket_reverted`, by content through `finance.assert_offsets_checks_known()`, exactly as R5.6 (accepted set: every combination of the base list ± `commission_reversed` ± `grain_debt_charge_reversed` ± `service_ticket_reverted`; proof `count(*) WHERE (<new>) IS NOT TRUE` = 0; `NOT VALID` then `VALIDATE`; down refuses while a row has the code). Versioned after R2 1-0a and after G3b's widening; tests in both orders | S6c |
| M-F5 | `add_receipts` | table `finance.receipts` (`id` PK, `company_id`, `partner_id`, `account_id`, `amount BIGINT > 0`, `received_on DATE`, `created_by UUID`, `created_at`, `reversed_at`, `reversed_by`; `UNIQUE (company_id, id)`; CHECK `(reversed_at IS NULL) = (reversed_by IS NULL)`; FK `account_id` → `finance.accounts`; index `(company_id, partner_id, created_at DESC)`); `settlements.receipt_id UUID NULL`, FK `(company_id, receipt_id)` → `receipts (company_id, id)` `NOT VALID` | S7a |
| M-F6 | `validate_settlement_receipt` + `settlements_receipt_idx` | `VALIDATE` the FK (every existing row is NULL); `CREATE INDEX CONCURRENTLY IF NOT EXISTS settlements_receipt_idx ON finance.settlements (receipt_id) WHERE receipt_id IS NOT NULL` in a no-transaction migration of its own | S7a |

**Additive check.** No existing row changes: every new column is nullable or has a default that every existing row satisfies (`statement`, `entry`, `NULL`); every CHECK is proven over the existing rows by a `DO` block and holds for them by construction; the unique indexes cover no existing row (their predicates select only new values); M-F4 widens by content. **One item for the user's explicit OK (R9-Q6):** `delivery_until` loses `NOT NULL`, and the new CHECK `service_contracts_until_required_check` puts the same requirement back on every contract except per-ticket ones. The net effect is a widening and no data changes, but `production-data.md` lists "adding a `CHECK` over existing rows" among the changes that need the user's approval, so it is asked rather than assumed. If refused: `delivery_until` stays `NOT NULL` and the office types an end date on the table (and a new table when it passes).

Export: `financeiro/recebimentos.csv` (receipt, client, account, amount, date, settlements, reversal); `contratos-servico.csv` gains "Modo de cobrança" and "Cobrar na"; the statements export gains "Tipo" (`Medição` / `Por ticket`) and the ticket. Purge: the company purge deletes `receipts` after the settlements; a partner purge changes nothing here (no free text).

### R9.7 Audit, assistant, isolation

| Action | Actor | Notes |
|---|---|---|
| `finance.service_ticket_link.auto_register` | System | link, measured, entry; subject the client |
| `finance.service_ticket_charge.create` | System | statement, items, title; subject the client |
| `finance.service_ticket_charge.retire` | System (event) or the member (hook) | offset, title, `reason_code`, `settled_on` |
| `finance.service_ticket_charge.flag` | System | `charged_movement_reversed_at` set (settled case) |
| `finance.receipt.register` / `.reverse` | member | receipt, settlements, titles |
| `finance.service_contract.register` / `.update` | member | as today, with the new fields |

Assistant classes: `finance_receipt_preview` `read` (needs the member's `settlement:create`); `finance_receipt_register`, `finance_receipt_reverse` `closed` (money); `finance_receipt_get`/`_list` `read`; service contract operations keep their classes with the new fields. Integration keys: 403 on receipts.

Isolation: the job runs per company with that company's `System` actor and reads `find_service_tickets` with that `company_id`; the auto-link matches only the actor's company's contracts; a receipt takes only the active company's titles of that partner and the company's account; every id of another company answers 404 (tests ST-10, RC-7).

### R9.8 Invariants and tests

| Id | Statement |
|---|---|
| ST-1 | An inbound ticket of a client with an open `Entry` per-ticket table of the product: one automatic link, one `per_ticket` statement, one receivable "Limpeza de {produto} · ticket {código} em {dd/mm/aaaa}" = `round_half_up(basis × price / 60_000)`, due by the terms from the charge date; W1 measured rises by the final weight |
| ST-2 | An outbound ticket of that client: no charge, no statement; its withdrawal waived by W1 up to the measured quantity (AC-29) |
| ST-3 | Prado example (synthetic tickets summing 26.310 sc at R$ 3,00): the sum of the charges equals the sum of the per-ticket rounded values; nothing is charged on the exits |
| ST-4 | No table, a closed table (for new entries), another product, another partner, a `third_party` ticket, a ticket outside the period: no automatic link, no charge |
| ST-5 | A ticket is charged at most once: concurrent job runs, a redelivered event, a manual link of an already charged ticket → one live charge (unique index) |
| ST-6 | Reverted with no settlement: title retired as `reversal` (`service_ticket_reverted`), "Estornado", statement `Reversed`; the repost is charged again at the new weight; the title count never falls |
| ST-7 | Reverted with a settlement: nothing about money changes, the flag shows, the repost is not charged; undoing the settlement (estorno, receipt reverse, "Estornar o Não cobrar") retires it and the job charges the repost |
| ST-8 | Refusals: second open per-ticket table (409), moisture pricing (422), manual statement on a per-ticket contract (422), statement reverse of a per-ticket statement (422), change of `billing_mode`/`charge_on` (422), `charge_on` before S6x (400) |
| ST-9 | Fail closed: after every scenario above, every per-ticket title exists with `deleted_at IS NULL` (database assertion) |
| ST-10 | Isolation: company B's table never links or charges company A's ticket; the job of A reads only A |
| ST-11 | (S6x) `Exit` table: each outbound ticket charged once; inbound linked for W1, never charged; the exit's reversal retires the charge |
| ST-12 | `delivery_until` null: W1 window open-ended; a `Statement` contract without `delivery_until` refused (use case and CHECK) |
| RC-1 | AC-30 example: R$ 300 (01/11), R$ 450 (08/11), R$ 600 (15/11), receipt R$ 900 → 300 and 450 settled, 150 on the third, 450 open; one receipt, three settlements, one transaction each |
| RC-2 | Ties on the due date are ordered by the ticket's weighing time, then the title |
| RC-3 | Above the total open → 422 `receipt_exceeds_open`, nothing written; nothing open → 422 |
| RC-4 | A settlement, a `Não cobrar` or a retirement between preview and register → 409 `receipt_changed`, nothing written (concurrency test, many runs) |
| RC-5 | Reverse: every settlement and its transaction removed together, the receipt kept with `reversed_at`; a second reverse 422; single-settlement delete/patch of a receipt's settlement 422 `settlement_in_receipt` |
| RC-6 | Retired titles, other origins, other partners are never in the plan |
| RC-7 | Isolation: another company's partner, account or title → 404, nothing written |

### R9.9 Slices (each ≤ 1 day; the `finance` lane, one owner at a time)

| # | Slice | Owner | Size | Depends on |
|---|---|---|---|---|
| S6a | M-F2, M-F3; `BillingMode`, `ChargePoint` (API: entry only), `per_ticket_category_id`, nullable `delivery_until` (and W1's open-ended window); register/update rules and refusals of R9.2; the automatic link in `apply.rs` with W1 leveling | backend-dev `Owns: finance` | 1 d | S5 done (R3), G3b on `main`, the user's OK on R9-Q6 (else S6a builds without the nullable `delivery_until`) |
| S6b | `ChargeServiceTicketsUseCase` and its charge function, the title description, audit; reads: statement `kind` and ticket in get/list, filter `kind`, contract `get` shows per-ticket figures and flagged tickets; export columns | finance | 1 d | S6a |
| S6c | Retirement on the charged movement's reversal (R9.5), the settled-case mark, the shared hook `after_settlements_removed` (if G3b did not build it), M-F4 | finance, top tier (money, concurrency) | 1 d | S6b; R2 1-0a, 1-0b1, 1-0b2 on `main` |
| S6x | **The exit override:** `charge_on` accepted on register (`Exit`, explicit), the exit candidates from withdrawals, retirement on the exit's reversal, ST-11 | finance | ½ d | S6c; may wait until a client needs it (no migration) |
| S7a | M-F5, M-F6; receipt preview and register | finance, top tier (money) | 1 d | S6b (works over statement titles too, so it could precede S6; kept after for one lane) |
| S7b | Receipt reverse, `settlement_in_receipt` refusals, hook call, reads, export | finance | ½ d | S7a, S6c |
| INT-9 | `app`: the job wiring (`app/src/jobs/service_ticket_charges.rs`, `jobs/mod.rs`); `openapi.json`; `assistant-operations.txt` (R9.7); `schema.ts` | backend-dev then frontend-dev **Integration** | ½ d + ½ d | per batch |

**Release:** S6a + S6b + S6c ship together (a per-ticket charge must never exist without its retirement path; nothing is removed in the meantime), after R2's release (as G2, R7.1). S7a/S7b may ship with them or after. **Not built until answered:** R9-Q1 (the settled case: S6c builds (a) as designed only after the answer), R9-Q6 (the nullable end date). Designer: Prado's table in per-ticket mode, the charge on the inbound ticket and on the contract, the flag, and "Receber do cliente" with its preview (spec's designer line). Gates: backend-qa + Code Reviewer per slice; QA [Security] on S6a (job/auto-link isolation), S6c and S7a/S7b (money, receipts); Database Architect on M-F2..M-F6.

### R9.10 Perguntas para o usuário (pt-BR)

1. **R9-Q1. Ticket desfeito depois que a cobrança dele já foi paga (ou recebeu «Não cobrar»).** (a) A cobrança paga fica como está e o ticket aparece como «Ticket alterado depois da cobrança»; o ticket relançado **não** é cobrado de novo enquanto essa cobrança existir. Quando o escritório estorna o pagamento, a cobrança antiga vira «Estornado» e o sistema cobra o ticket relançado sozinho, já com o peso novo. (b) O ticket relançado é cobrado de novo na hora, e o cliente fica com duas cobranças do mesmo ticket até o escritório acertar. **Recomendação: (a)**: nunca cobra o mesmo ticket duas vezes.
2. **R9-Q2. Mudança de preço da tabela por ticket (ex.: Prado passa de R$ 3,00 para R$ 3,50).** (a) Encerrar a tabela atual e cadastrar uma nova com o preço novo; os tickets já cobrados ficam com o preço antigo. (b) Editar o preço na própria tabela, valendo para os tickets cobrados dali em diante. **Recomendação: (a)**: já funciona assim hoje para os contratos de serviço e deixa claro no histórico qual preço valeu em cada período.
3. **R9-Q3. A cobrança automática por ticket aceita só preço por saca ou por tonelada**, sem a secagem por ponto de umidade (que continua sendo cobrada por medição)? Um ticket sem leitura de umidade ficaria sem cobrança e sem ninguém para escolhê-lo. **Recomendação: sim**, por enquanto; a secagem por ticket entra quando um cliente precisar.
4. **R9-Q4. Os tickets de entrada do Prado anteriores à tabela (desde 22/10/2026) devem ser cobrados por ela?** Se sim, eles são ligados à tabela numa correção de dados, com prévia (lista de tickets e valores) e o seu «pode aplicar», e cada cobrança vence pelo prazo da tabela a partir do dia em que for lançada. Antes disso, uma consulta só de leitura verifica se algum deles já foi cobrado numa medição. **Recomendação: sim, com prévia**: é o que dá os R$ 78.930,00 da entrada.
5. **R9-Q5. Quem pode usar «Receber do cliente»:** o dono ou quem tem a permissão de dar baixa (`settlement:create`), e o estorno do recebimento com a permissão de estornar baixa? **Recomendação: sim**, as mesmas permissões das baixas de hoje.
6. **R9-Q6. Ajuste no banco para a tabela do Prado ficar sem data de fim:** a data de fim do contrato de serviço deixa de ser obrigatória só para as tabelas de cobrança por ticket; para os outros contratos continua obrigatória, garantida por uma regra nova no banco. Nenhum dado muda, mas a regra de dados de produção pede o seu OK para regras novas sobre registros existentes. **Recomendação: aprovar.** Se não aprovar, a tabela do Prado terá uma data de fim digitada e será renovada quando ela passar.

Not questions (for the PO): AC-28's "removed" reads "retired as «Estornado»" (append-only, R9.5); AC-27 and the finance Rules line: "every per-ticket contract charges at entry unless the contract is set to charge at exit" (Q-33 (a)), and Q-33 leaves Pending; the description date is the ticket's, the due date counts from the charge date (R9.3); a closed per-ticket table stops new links but still charges tickets linked while open.

### R9.11 Decision → change

| Item | Change |
|---|---|
| G-18 / Q-18 (a) | R9.3 entry charge; outbound never charged; W1 unchanged |
| Q-33 (a) + override | R9.2 `charge_on` default `entry`; R9.3.1 exit; slice S6x; column in M-F2 (no later migration) |
| Append-only | R9.5 retirement as `reversal`, never a removal; R9.2 refusals; ST-9 |
| AC-26 open-ended | R9.2 nullable `delivery_until`; R9-Q6 |
| AC-30/AC-31 | R9.4 receipt; RC-1..RC-7 |

Open with the user after revision 9: R9-Q1 to R9-Q6, and P-1's conditional return (R6).

## R10. Revision 10: review round 1 of R9 (on `c84ce15c`; wins over R9 where they differ)

Reviews: Database Architect, QA [Security], Code Reviewer, all approved with changes. Reviewers re-check only this section and the fragment's "Rev 10" notes. **Spec reference (CR L1):** #127 rev 7, `agent/po-inventory` @ `2a188ecf` (AC-27a added: exit only when the contract says so). R9's references to rev 6 / `108c0a25` read as rev 7.

### R10.1 Whether `charge_on` can change: Q-25 (estoque), pending with the user, two variants (S6x only)

R9.2 says `charge_on` is fixed at register. The PO proposes (AC-27a's proposal) that it can change only while the contract has **no `per_ticket` statement, live or reversed**. Not decided here; both are written, and only **S6x** differs.
- **Variant F (fixed, R9.2):** `charge_on` set on register only; a `PATCH` with a different value → 422 `service_contract_charge_on_fixed` ("A forma de cobrança (entrada ou saída) não muda depois do cadastro. Encerre esta tabela e cadastre outra.", proposed).
- **Variant P (the PO's):** S6x adds a `PATCH` branch: `charge_on` accepted while `NOT EXISTS (SELECT 1 FROM finance.service_statements WHERE company_id = $co AND service_contract_id = $id AND kind = 'per_ticket')` (any status); otherwise 422 `service_contract_charge_on_fixed` ("A forma de cobrança só muda enquanto a tabela não cobrou nenhum ticket.", proposed). Race: the `PATCH` is the contract's version CAS, and every charge bumps the contract's version in its transaction (R9.3), so a charge committed between the read and the `PATCH` makes the `PATCH` 409 `conflict`; a `PATCH` committed first makes the job read the new `charge_on` on its next run. Test ST-13: concurrent charge vs `PATCH` → exactly one of (charge at the old point, 409) or (`PATCH` applied, no charge at the old point).
- `billing_mode` stays fixed in both (PO note, R10.6). No migration differs.

### R10.2 Security

| Item | Change |
|---|---|
| **M-1** receipt sent twice | `expected_plan` entries carry `title_version` and `open_before` as the preview read them; the register recomputes under the locks and answers 409 `receipt_changed` when any title's version or open amount differs. The first commit settles the titles (version bumped), so the same body sent again is always 409. No schema change. RC-8: the same register body twice → one receipt, then 409, nothing else written |
| **M-2** auto-link only for a single owner | The automatic link (R9.3) runs only when the entry, in the actor's company, has **exactly one** positive line, owner `P`, product `X`, equal to the ticket's `final_weight_grams` from the port. A split entry, several owners, or an owner other than the ticket's `Producer` partner is never auto-linked: the office links it by hand with #84 D3's owner check. ST-4 gains: split entry; destination other than `P`; entry quantity ≠ the ticket's final weight → no link, no charge |
| **L-1** names in transactions | Each settlement's transaction keeps the existing rule ("the description stays the title's"): the title's description ("Limpeza de Soja · ticket 1001 em 01/11/2026"), which carries no partner name. R9.4's "Recebimento de {cliente}" is withdrawn; the client's name is shown at read time only (`finance` `integration.md`) |
| **L-2** audit | `finance.receipt.register` / `.reverse`: `subject_ids` = the partner; `personal_fields` covers the copied title and transaction descriptions; the System records of the charge (`finance.service_ticket_charge.create`/`.retire`) list the copied description in `personal_fields`; `financeiro/recebimentos.csv` writes every text cell through the export's guarded cell (formula-injection guard) |
| **L-3** receipt reads | `GET /receipts`, `GET /receipts/{id}`: owner or (`settlement:read` **and** `title:read`); RC-9: a member with only one of them → 403. Preview: owner or `settlement:create` (it lists titles; `title:read` also required, 403 otherwise) |
| **L-4** one receipt, one undo, in the domain | `Settlement` refuses `update` and `remove` when `receipt_id` is set (`settlement_in_receipt`), so every path inherits it: the routes, ADR 0022's correction, the assistant previews, the barter and #140 paths. The only way through is `Receipt::reverse`, which calls an internal `remove_for_receipt` taking the receipt; RC-5 covers both the refusal on each path and the receipt reverse |
| **I-1** | Every statement of the charge, retirement and receipt transactions (`UPDATE`, `INSERT … SELECT`, locks) carries `company_id = $co` in its `WHERE`; the repository test runs each with another company's id and asserts 0 rows |
| **I-2** | `finance_receipt_preview` is a `read`-class POST: INT-9 adds it to the allow-list of read-class POSTs, as #140 A12.4 did; an assistant connection may preview, never register or reverse (`closed`) |

### R10.3 Database

| Item | Change |
|---|---|
| **F1** M-F4 and the shared guard | M-F4 **does not replace** `finance.assert_offsets_checks_known()`. Preferred (text for R2 1-0a's owner, ADR 0043/0042 D9.R): 1-0a's guard checks `offsets_reason_code_check` by **parsing its values** and accepting any subset of a known superset that already contains `commission_reversed`, `grain_debt_charge_reversed`, `service_ticket_reverted`, `withholding_left_month`, `contract_changed`; then M-F4 (and G3b's widening) only replace the CHECK by content, through the guard, with no function change. **Fallback** if 1-0a ships without it: M-F4 compares the CHECK's text with every known predecessor (each combination of the codes above, as R5.6 lists them) and refuses anything else; a permutation test applies E2a, N1e, S4-M, G3b and M-F4 in every order, up and down |
| **F2** downs | M-F2 down refuses (`DO` block, raises) while any contract has `billing_mode = 'per_ticket'` or `delivery_until IS NULL`, or any statement has `kind = 'per_ticket'` or a `charged_*` column set; then drops the CHECKs and columns and restores `NOT NULL`. M-F5 down refuses while any `receipts` row exists or any `settlements.receipt_id` is set. M-F6 is split: `validate_settlement_receipt` (transactional) and `add_settlements_receipt_idx` (no-transaction, one statement; down `DROP INDEX CONCURRENTLY IF EXISTS` in its own no-transaction migration) |
| **F3** readers of `delivery_until` (NULL-safe) | On `main`: `service_contract_repository.rs` row mapping (`:38`, `:108`, `:229`) → `Option<NaiveDate>`; W1 eligibility (`service_contract_repository.rs:869`) and its commit-time re-check (`unit_of_work.rs:1798`): `AND (c.delivery_until IS NULL OR $d <= c.delivery_until + $n::integer)`; writes (`service_contract_repository.rs:366/403`, `unit_of_work.rs:850/884`) bind the `Option`; the entity's period check (`service_contract.rs:178`) and diff (`:328`); register/update requests (`register.rs:54`, `update.rs:39/96`, keeping "absent = unchanged" distinct from an explicit `null` for per-ticket); `mod.rs:90/96` (the waiver checks left from before release B: skipped when `null`); `suggestions.rs:96` (`until` optional); `export/service.rs:75/111/136` (empty cell); the auto-link's period (R9.3) and S6x's withdrawal candidates. Each gets a test with `NULL`. **Deploy note:** once the first per-ticket contract with no end date exists, the previous build cannot read it (non-optional mapping): roll forward only |
| **L1** FKs | `receipts (account_id, company_id)` → `finance.accounts (id, company_id)` (`accounts_id_company_key` exists); `receipts.created_by UUID NOT NULL`. `finance.categories` has no `(id, company_id)` key, so `per_ticket_category_id` keeps a simple FK plus the use case's company check (as `service_statements.category_id`) and a test |
| **L2** | Moot after CR L3: no new index on `service_ticket_links` |
| **L3** unique keys | `service_contracts_one_open_per_ticket_key` also answers a #84 **reopen** of a second per-ticket table: 409 `service_contract_per_ticket_exists` (test). A unique violation of `service_statements_live_ticket_charge_key` in the job is a **skip** (logged, no error, no retry storm), test |
| **L4** purge | `PURGE_ORDER`: `receipts` after `settlements` and before `accounts`; test with a company holding a receipt |
| **L5** | Receipts pay only `service_statement` receivables (generated titles, which the single-title purge already refuses). If receipts ever pay manual titles, the single-title purge must refuse a title with receipt settlements (noted, not built) |
| **L6** order | M-F4 is versioned after R2 1-0a, after G3b's `grain_debt_charge_reversed` widening and after the `commission_reversed` widening |

### R10.4 Code review

| Item | Change |
|---|---|
| **M1** slices | S6a splits into **S6a1** (M-F2, M-F3, fields, rules, refusals, the nullable `delivery_until` with F3's readers) and **S6a2** (the automatic link, M-2, M4, ST-4, ST-10); S6b's reads and exports move into a half-day **S6b2**; **S7b** is 1 day (R10.5) |
| **M2** | S7a depends on R2 1-0a and 1-0b1/1-0b2 on `main` (its plan filters retired titles by `reversed_by_offset_id`), and in the lane it comes after S6c |
| **M3** | M-F3 adds `service_statements_charged_movement_idx (company_id, charged_movement_id) WHERE kind = 'per_ticket'` (the retirement's lookup by reversed movement) |
| **M4** auto-link cost | The `Entry` branch first checks, in `finance`, for an open per-ticket contract of `(owner, product)` covering the movement's Brasília date (`service_contracts_open_client_idx`), and calls `find_service_tickets` only on a hit. Test: no such contract → no port call (the fake counts calls) |
| **L1** | Spec rev 7 @ `2a188ecf`; AC-27a maps to S6x and ST-11 |
| **L2** | Note for the PO and the designer: the screen's "Estornar" on a settlement that belongs to a receipt calls the receipt reverse (AC-31), with the dialog saying all its settlements are undone |
| **L3** | The job uses the existing `service_ticket_links_unbilled_idx` (`(service_contract_id, created_at, id) WHERE statement_id IS NULL`); R9.6's new links index is withdrawn |
| **L4** | Note for ADR 0045's owner: one bank-statement line of a receipt matches N transactions (one per settlement, same `receipt_id`); the bank matching must group by `receipt_id` |
| **L5** | The receipt reverse follows ADR 0045's closed-month rule for removing settlements (refused, or the first open month, as that ADR decides for estorno da baixa) |
| **L6** | Test: a retired per-ticket title counts as "Estornado" (not open, not received) in the #84 derived figures (billed, received, open) and in the statements export |
| **L7** | Note for the PO: the automatic link raises W1's measured quantity for per-ticket clients (their inbound tickets now count with no manual link); W1's rule is unchanged |
| **F1** | `billing_mode` fixed after register and "one open per-ticket table per client and product" are rules the PO confirms (R10.6) |

### R10.5 Slices (replace R9.9's rows)

| # | Slice | Size | Depends on |
|---|---|---|---|
| S6a1 | M-F2, M-F3 (with M3's index); `BillingMode`, `ChargePoint` (API: entry only), `per_ticket_category_id`, nullable `delivery_until` with every reader of R10.3 F3; register/update rules and refusals (R9.2, L3 reopen) | 1 d | S5 done, G3b on `main`, the user's OK on R9-Q6 (else built without the nullable end date) |
| S6a2 | Automatic link (M-2 single owner, M4 contract-first), W1 leveling, ST-4, ST-10 | 1 d | S6a1 |
| S6b | `ChargeServiceTicketsUseCase`, charge function, title description, audit (L-2), live-key skip (L3) | 1 d | S6a2 |
| S6b2 | Reads (statement `kind`, ticket, flags, per-ticket figures), exports, L6 test | ½ d | S6b |
| S6c | Retirement, settled-case mark, hook `after_settlements_removed`, M-F4 (F1, L6 order) | 1 d, top tier | S6b; R2 1-0a, 1-0b1, 1-0b2 on `main`; R9-Q1 |
| S6x | Exit override; Variant F or P per Q-25 (estoque) | ½ d (+ the PATCH branch and ST-13 under P) | S6c; Q-25 (estoque) |
| S7a | M-F5, M-F6 (split, F2), receipt preview and register (M-1, L-1, I-1), `Settlement` domain refusal (L-4) | 1 d, top tier | S6c; R2 1-0a, 1-0b1, 1-0b2 on `main` |
| S7b | Receipt reverse, reads (L-3), export (L-2), hook call, ADR 0045 rule (L5), RC-5, RC-8, RC-9 | 1 d | S7a |
| INT-9 | as R9.9, plus the read-class POST allow-list (I-2) and `PURGE_ORDER` (L4) | ½ d + ½ d | per batch |

Release unchanged: S6a1..S6c ship together after R2; S7 with them or after.

### R10.6 Notes for the PO (not user questions; texts proposed)

- `billing_mode` fixed after register: "O modo de cobrança não muda depois do cadastro. Encerre esta tabela e cadastre outra."
- One open per-ticket table per client and product: "Este cliente já tem uma tabela de cobrança por ticket aberta para {produto}." (also on reopen).
- AC-28: retired as "Estornado", never removed (R9.5). AC-27/AC-27a and the finance Rules line: entry by default, exit only when the contract says so; Q-25 (estoque) decides whether that choice can change.
- Auto-link raises W1's measured quantity (CR L7); split or multi-owner entries are linked by hand (Sec M-2).
- The screen's "Estornar" on a receipt settlement reverses the whole receipt (CR L2).

### R10.7 Open with the user

Q-25 (estoque) (`charge_on` changeable or fixed, R10.1), R9-Q1 to R9-Q6 (R9.10), P-1's conditional return (R6).

## R11. Revision 11: the user's answers (Lauro, 2026-12-15 night) and K-14 (wins over R9 and R10)

Source: the user's answers relayed by the Maestro, 2026-12-15 night (to be logged in `docs/delivery/decisions.md`). Every "pending", "waits for" and "not built until answered" in R9.9, R9.10, R10.1, R10.5 and R10.7 that names one of these questions is resolved here. Only **R11.4 (K-14)** is new design and goes to review (Database Architect, QA [Security]); the rest is the decided text of designs already reviewed.

### R11.1 Decisions

| Question | Decision | Effect |
|---|---|---|
| R9-Q1 | (a) a paid charge stays; the ticket is flagged "Ticket alterado depois da cobrança"; it is charged again only after the payment is reversed | R9.5 as written is the rule; S6c no longer waits |
| R9-Q2 | (a) to change a price, close the table and register a new one | R9.2's line rule (`service_contract_billed`) stands; nothing new is built |
| R9-Q3 | yes: per-ticket prices are per saca or per tonne only | R9.2's `per_ticket_moisture_pricing` refusal stands |
| R9-Q4 | yes, with the user's two conditions | R11.3 (read-only check and backfill) |
| R9-Q5 | yes: receipt register (and preview) with `settlement:create`, reverse with `settlement:delete`; reads as R10.2 L-3 | R9.4 / R10.2 stand; the PO drops "proposal" from AC-30 |
| R9-Q6 | **approved** | R11.2 records the approval; S6a1 builds the nullable `delivery_until` |
| Q-25 (estoque) | **Variant F**: `charge_on` fixed at register | R10.1's Variant F is the rule; **Variant P and ST-13 are withdrawn**; S6x is ½ day with no `PATCH` branch; a `PATCH` with a different `charge_on` → 422 `service_contract_charge_on_fixed` ("A forma de cobrança (entrada ou saída) não muda depois do cadastro. Encerre esta tabela e cadastre outra.", proposed) |
| PO rules (R10.6) | confirmed by the user: `billing_mode` fixed after register; one open per-ticket table per client and product (also on reopen) | R9.2 / R10.3 L3 stand; texts as R10.6 (proposed, the PO and designer finalize) |
| K-14 | yes: on a partner's data-deletion request, the reason of a grain or quirera "Deixar de cobrar" also becomes "Removido a pedido do titular" | R11.4 |

### R11.2 Approval recorded (R9-Q6, `production-data.md`)

**Approved by the user (Lauro) on 2026-12-15 night**, as `backend/docs/production-data.md` requires for adding a `CHECK` over existing rows: migration M-F2 drops `NOT NULL` on `finance.service_contracts.delivery_until` and adds `service_contracts_until_required_check CHECK (delivery_until IS NOT NULL OR billing_mode = 'per_ticket')` (`NOT VALID` in M-F2, `VALIDATE` in M-F3). The migration's `DO` block proves first that no existing row breaks it (every existing contract has `delivery_until` set and `billing_mode = 'statement'`) and raises otherwise. No data changes. The S6a1 task brief states this approval; the fallback of R9.6 (typed end date) is withdrawn.

### R11.3 Backfill of Prado's earlier inbound tickets (R9-Q4, the user's conditions)

**Conditions (user):** (1) the preview shows the date of the **first ticket that would be charged**; (2) the backfill charges only tickets **on or after the start date of the agreement with Prado**. 22/10/2026 is only the date of Prado's first inbound soybean ticket in production, not known to be the agreement's start: so `agreement_start` is an **input** of the preview, typed from what the user says, shown beside the first charged ticket's date, and **confirmed by the user at "pode aplicar"**. Nothing assumes 22/10.

**Read-only check (prepared in the delivery task, never in a migration, code or repository; ADR 0034 D11's rules):** `SET TRANSACTION READ ONLY`; company id, partner id, product id and `agreement_start` as literals; returns ids, dates, weights, amounts and statuses only (no names, no documents); output to the user only, never in the repository, `docs/delivery/` or agent reports. It lists, for Prado's inbound soybean tickets **posted** in the stock:
- per ticket: id, scale code, weighing date (Brasília), `net_weight_kg`, `final_weight_grams`, stock status, whether linked (contract id, its `billing_mode`), whether billed by a `Confirmed` statement (statement id, title id, title status, settled or not), and the value it would get at the table's price (`round_half_up(basis × price / 60_000)` per line);
- groups: **to charge** (posted, not linked, weighing date ≥ `agreement_start`); **before the agreement** (weighing date < `agreement_start`: count and sacas, never charged); **already billed** by a medição (excluded, listed); **linked to a statement contract, unbilled** (listed; moved only on the user's per-ticket choice, unlink then link, never by default); **not posted** (reverted or awaiting: excluded, listed);
- the summary: `agreement_start`, **the first charged ticket's date** (the earliest weighing date in "to charge"), the last one, count, sacas and total value of "to charge", and the W1 effect (measured quantity before and after linking, and the pending shortfall charges the leveling would cancel or reduce).

**Steps after the user's "pode aplicar" on that preview (AC-32, through the use cases, audited):**
1. The office registers Prado's per-ticket table with `delivery_from = agreement_start` (the confirmed date), `delivery_until` empty, cleaning `PerSack`, the category. The table's own period is the boundary: R9.2's manual link refuses any ticket weighed before `delivery_from`, so condition (2) is enforced by the system, not only by the list.
2. Link the "to charge" tickets with `POST /service-contracts/{id}/tickets` (batches of at most 500, the reason "Ajuste da conciliação com a planilha de {data}" in the audit note of the run). The job (R9.3) charges each one; `issued_on` is the run date, so no receivable is born overdue (R9.3).
3. Compare the result with the preview (AC-34): count, sacas, total value, the first charged ticket's date, and W1's measured quantity. Differences are reported, not adjusted.
4. Tickets in "linked to a statement contract, unbilled" are handled only by the user's explicit choice, ticket by ticket, in the same run's list.

**Order:** after S6a1..S6c are in production (the release of R9.9) and after DF-3/DF-4 settle Prado's balances and owners (the check reads posted tickets of Prado; a ticket reposted under Prado by DF-4 appears then). The PO numbers it as a data fix (AC-32..AC-35).

### R11.4 K-14: grain-debt "Deixar de cobrar" reasons on a partner's data-deletion request (new; review)

Replaces R2.9 L-5's text ("Motivo removido com o parceiro.") and gives it a guarded path. Same properties as ADR 0048 D9.1 (`agent/arch-offset` @ `e91d86c9`), in `inventory`, **never through `finance`'s bypass** (`finance.anonymizing_partner` and `finance.authorize_partner_anonymization` are `finance`'s and never touch `inventory`'s tables).

- **What:** when `party` publishes `PartnerPurged` for a partner of company C, `inventory` keeps every `grain_debt_actions` row of that partner (kind, product, harvest, quantity, prices, reference price, movement, who and when: legal retention and stock history) and replaces `reason` and, when set, `reversal_reason` with the fixed text **"Removido a pedido do titular"** (28 characters, no control character, already trimmed: passes R3.5's shape CHECKs and the 10..200 reason CHECK of D3.2; a test asserts it). It covers grain and quirera (residue) waivers alike (both are `kind = 'waive'`); `charge` and `offset` rows have no reason (`gda_*_shape`) and are untouched.
- **Subscriber:** `AnonymizeGrainDebtReasonsOnPartnerPurged` (`inventory`, through the inbox, idempotent: inbox deduplication plus a skip-done clause). One transaction:
  1. `SELECT inventory.authorize_partner_anonymization($company_id, $partner_id)`: the **only** function that sets `inventory.anonymizing_partner` = `<company_id>:<partner_id>:<txid_current()>`, with `set_config(…, true)` (transaction-local);
  2. `SELECT id FROM inventory.grain_debt_actions WHERE company_id = $1 AND owner_id = $2 AND kind = 'waive' ORDER BY id FOR UPDATE` (reversed waivers included);
  3. `UPDATE inventory.grain_debt_actions SET reason = 'Removido a pedido do titular', reversal_reason = CASE WHEN reversal_reason IS NULL THEN NULL ELSE 'Removido a pedido do titular' END WHERE company_id = $1 AND owner_id = $2 AND kind = 'waive' AND id = ANY($locked) AND (reason <> 'Removido a pedido do titular' OR (reversal_reason IS NOT NULL AND reversal_reason <> 'Removido a pedido do titular'))`;
  4. one `ActionPerformed` **`inventory.partner_purged`**: company, the partner as subject, **counts only** (rows changed), no text.
- **The guard (database):** `inventory.guard_grain_debt_action()` on `inventory.grain_debt_actions` `BEFORE UPDATE FOR EACH ROW`. It allows exactly two kinds of `UPDATE`, and raises (`check_violation`) on anything else:
  - **the reversal:** the four reversal columns (`reversal_movement_id`, `reversed_by`, `reversed_at`, `reversal_reason`) go from NULL to set **once**, in one statement (as D3.4/R2.9's guarded update), every other column unchanged (`to_jsonb(NEW) - '{reversal_movement_id,reversed_by,reversed_at,reversal_reason}' = to_jsonb(OLD) - '{…}'`);
  - **the anonymization:** `current_setting('inventory.anonymizing_partner', true) = OLD.company_id || ':' || OLD.owner_id || ':' || txid_current()`; `NEW.reason` is exactly "Removido a pedido do titular"; `NEW.reversal_reason` is NULL when `OLD.reversal_reason` is NULL, else exactly the fixed text; every other column unchanged (`to_jsonb` minus `{reason,reversal_reason}`). A session-level `SET`, a value from another transaction, another company or another partner opens nothing.
  `DELETE` is not changed by K-14 (the company purge deletes the rows as R2.9 says; a delete guard is not part of this slice).
- **Audit copy:** the `inventory.grain_debt.waive` and `.waive_reverse` records already list `/reason` and `/reversal_reason` in `personal_fields` with the partner in `subject_ids` (D8.1), so the audit module's existing `PartnerPurged` anonymization replaces them; K-14 adds a test that after the purge no audit record of that partner holds the typed reason. The subscriber's own record has no text.
- **Grep test:** only K-14's migration mentions `inventory.anonymizing_partner`, and only the subscriber's repository calls `inventory.authorize_partner_anonymization` (a test over `backend/`).
- **Not a stock movement:** no quantity or value changes, so #129/ADR 0045's closed months are no obstacle; the movements' fixed text "Dívida de grão não cobrada" (D8.2) never held the reason.
- **Migration M-I6 `add_grain_debt_actions_guard`:** the function `inventory.authorize_partner_anonymization(p_company_id uuid, p_partner_id uuid) RETURNS void LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp` (`PERFORM set_config('inventory.anonymizing_partner', p_company_id::text || ':' || p_partner_id::text || ':' || txid_current()::text, true)`), `REVOKE EXECUTE … FROM PUBLIC`, `GRANT EXECUTE` to the application role; the guard function and its trigger. Additive: no row changes; the trigger only constrains updates the code already limits. Down: drops the trigger and both functions.
- **Tests (GD-16):** replacement of a waiver's reason and of a reversed waiver's two reasons, a NULL `reversal_reason` kept NULL; grain and quirera waivers; another partner, another company, `charge`/`offset` rows untouched; a second run changes nothing; the guard refuses: an `UPDATE` of any figure, a reason other than the exact text, the setting from a session-level `SET`, from another transaction, for another partner or company, a second reversal; the reversal of D3.4 still works under the guard; the audit has no typed reason left.
- **Slice K14** (`inventory`, ½ day): M-I6, the subscriber, its wiring (`app`'s inbox registration, a shared change for INT), `crates/inventory/docs/` (the PO's line under Grain debts). It **takes over R2.12 G4b's `PartnerPurged` subscriber** (G4b keeps the reverse and the generic-reverse refusal); if G4b was already built with the old text, K14 changes its text and adds the guard. Order: after G4b, before S5's R3 on the inventory lane or in parallel with it (different files: K14 touches `grain_debt_actions` and the subscriber only). Reviews: Database Architect and QA [Security] (this section), backend-qa and Code Reviewer on the code.

### R11.5 Slices after the answers (replace the dependencies of R10.5)

| # | Change |
|---|---|
| S6a1 | builds the nullable `delivery_until` (R9-Q6 approved, R11.2); no fallback |
| S6c | no longer waits for R9-Q1 |
| S6x | Variant F only, ½ day, no `PATCH` branch, no ST-13; depends on S6c |
| Backfill (R11.3) | operational, after the S6 release and DF-3/DF-4; the user's "pode aplicar" with `agreement_start` confirmed |
| K14 | new, ½ day, inventory lane, after G4b (R11.4); **released together with G4a and G4b** (R14), with a test that the company purge still works with the guard installed |

Invariants: ST-13 withdrawn; GD-16 added (R11.4); ST-14: a manual link of a ticket weighed before the table's `delivery_from` → `ticket_not_linkable`, nothing written (the backfill boundary).

### R11.6 Open with the user

Nothing for S6/S7. Still open: P-1's conditional return after the S1 conversion simulation (R6). The backfill (R11.3) needs the user's `agreement_start` and "pode aplicar" when it runs (operational, not a design question).

### R11.7 PO notes on spec rev 8 (`agent/po-inventory` @ `bceeb10f`)

- **Spec reference:** #127 rev 8 @ `bceeb10f`. AC mapping: **AC-26a** (table rules: per saca or per tonne, optional end date only for per-ticket, `charge_on` and `billing_mode` fixed at register, one open per-ticket table per client and product) → R9.2, R10.1 Variant F, R10.3 L3, R11.1, R11.2; slices S6a1 (S6x for `charge_on`); tests ST-8, ST-12. **AC-13a** (K-14) → R11.4; slice K14; test GD-16. **DF-9** (R9-Q4 backfill) → R11.3; operational after the S6 release; test ST-14 for the boundary.
- **C-17:** the grain and quirera waiver record is `inventory.grain_debt_actions`, so **`inventory` consumes `PartnerPurged`** (from `party`) from slice K14 on. `backend/crates/inventory/docs/integration.md` (line 60 on `main`: "`PartnerPurged` is not consumed") changes in K14: `PartnerPurged` | `party` | replaces the reasons of that partner's grain-debt waivers with "Removido a pedido do titular" (R11.4); movements and balances still keep the partner id as history. The subscriber is registered in `app`'s inbox (INT, shared change). The PO owns the doc line; K14's developer applies it if the PO hands it over.
- **C-18:** W1's window is `delivery_from ≤ withdrawn_on ≤ delivery_until + 30 days`. For a per-ticket table with no end date (R9-Q6) **the window has no end**: every withdrawal of the client and product from `delivery_from` on is eligible for the waiver while the table exists (open or closed, not removed), always limited by the measured quantity (W1's remaining). Closing the table does not end the window (#84's rule: closing never changes the window); only registering an end date before closing, or removing the table, does. Built in S6a1 by R10.3 F3's NULL-safe W1 queries (`service_contract_repository.rs:869`, `unit_of_work.rs:1798`); ST-12 asserts it. The PO adds it to `service-contracts.md`, Withdrawal fee waiver, Window.

## R12. Revision 12: review of K-14 / R11 (DBA and QA [Security] approved with changes; text only, wins over R11 where they differ)

| Item | Change |
|---|---|
| **M-1** (both) the guard's reversal branch | R11.4's reversal branch is replaced: an `UPDATE` passes as a reversal when `reversal_movement_id`, `reversed_by` and `reversed_at` go from **all NULL to all set**, once, in one statement; `reversal_reason` goes from NULL to set in that same statement **only when `OLD.kind = 'waive'`**, and otherwise stays NULL (as R3.5's `gda_reversal_reason`); every other column unchanged (`to_jsonb(NEW) - '{reversal_movement_id,reversed_by,reversed_at,reversal_reason}' = to_jsonb(OLD) - '{…}'`). So the reversals of `charge` (generic route, D3.8), `offset` (generic route) and `shareholder_charge` (#128 S3) pass, as the waiver's own route does. A second reversal (any of the three already set) raises. GD-16 adds: a charge reversed through `POST /movements/{id}/reverse`, an offset, a `shareholder_charge` (when #128 S3 exists) and a waiver all pass under the guard; a second reversal of each is refused by the guard as well as by the guarded `WHERE reversal_movement_id IS NULL` |
| **L-1** (both) purged partner, as ADR 0048 D9.1 | **Waive register** (D3.4) refuses a partner that `PartnerDirectory` reports as purged: 404 `not_found`, as for a nonexistent partner, nothing written (no preview token either). **Waiver reversal** (D3.4's route) for a purged partner still runs (the owner may need to undo it), but stores **"Removido a pedido do titular"** in `reversal_reason` and in the audit record's `after`, never the typed text (validated, then discarded); no setting is needed, since the ordinary reversal writes it. GD-16 adds both cases |
| **SEC-L2** DF-9 links only the confirmed preview | The preview's output freezes, together with `agreement_start`, the exact list of "to charge" ticket ids; the user's "pode aplicar" is on that frozen list (its count, first date and total). The run links **only** those ids, in batches; before each batch it re-checks, per ticket, that it is still posted, unlinked and unbilled (and weighed on or after `agreement_start`): tickets that no longer qualify are skipped and listed in the run's report; a ticket not in the frozen list is **never** added; anything new (a ticket posted since, a repost) goes to a second preview and its own "pode aplicar" |
| **SEC-I1** | D3.2's purge sentence (line 85) and R2.9 L-5 edited in place to point to R11.4/R12; "Motivo removido com o parceiro." withdrawn |
| **DBA-L2** `GRANT EXECUTE` | M-I6 grants `EXECUTE` on `inventory.authorize_partner_anonymization` to `current_user` at migration time (the role the application runs and migrates with, present in every environment), after `REVOKE … FROM PUBLIC`; it never names a role that might not exist. Note for ADR 0048 E8's owner: `finance.authorize_partner_anonymization` takes the same step |
| **DBA-L3** | K14 adds a line to `backend/docs/production-data.md` (beside the payroll guard): "`inventory.grain_debt_actions` refuses every `UPDATE` except a one-time reversal and the partner-purge reason replacement (`inventory.guard_grain_debt_action()`, ADR 0046 R11.4/R12). A future backfill that updates these rows meets this guard: it is a reviewed migration that changes the guard by content, never `DISABLE TRIGGER`." |
| **DBA** DF-9 check timeout | The DF-9 read-only check runs with `SET LOCAL statement_timeout = '30s'` (inside its `READ ONLY` transaction), so it never holds the database; a timeout is reported and the query is narrowed, not retried blindly |
| **SEC-I2** | The Maestro records `agreement_start` and the "pode aplicar" in `docs/delivery/decisions.md` when DF-9 runs; no change here |

Open with the user: unchanged (P-1's conditional return, R6).

## R13. Revision 13: what the integration built, and two follow-ups (2026-12-16; text only, wins over earlier sections where they differ)

| Item | Change |
|---|---|
| `MovementRegistered.origin` type | The integration (I-0) built it as **`origin: Option<String>`, the stored origin text (D2.1 values)**, `#[serde(default)]`, so an event already in the outbox without it reads as `None`. Recorded in D2.3's table and in R2.7. |
| G3, the `finance` consumer | Compares `origin` with a **shared constant**, `ORIGIN_GRAIN_DEBT = "grain_debt"` (in `shared_kernel`, beside `MovementRegistered`; `inventory` writes the same constant when it stores and publishes the origin), never a string literal. `None` or any other value is not a grain-debt action: the typed price is ignored and logged as a broken contract (R2.7). A test pins the constant to D2.1's stored value. |
| G4 follow-up: the `DebtWaived` refusal | Today `Movement` (`crates/inventory/src/enterprise/entities/movement.rs`) refuses `DebtWaived` at entity level. G4 (G4a) replaces that refusal with the real **shape check** of a `DebtWaived` transfer (D2.2: the company's own stock → a partner, same product and harvest), so the waive use case can build it, and moves the refusal "Use a tela Dívidas de grão para esta operação." to the **register use case or route** of `POST /movements` and its batch (D2.2's `invalid` on `transfer_purpose`), where it belongs: the entity checks shape, the route decides who may ask for the purpose. Tests: the waive use case builds a `DebtWaived` transfer; `POST /movements` (single and batch) with `debt_waived` still answers 422 with that text; a malformed `DebtWaived` (other product, other harvest, partner → own) is refused by the entity. |
| O1/O3 follow-up: `TicketAwaitingLinkDetected` invariant | `crates/shared_kernel/docs/events.md` says "at least one of the two `missing_*` is `Some`". With D5.3's `owner_to_confirm`, an event may carry `missing_product: None`, `missing_producer: None` and `owner_to_confirm: true`. O1 (the publisher) updates `events.md` to "at least one of the two `missing_*` is `Some`, **or** `owner_to_confirm` is `true`", and O3 (`notification`) stops refusing `(None, None)` when `owner_to_confirm` is `true`: today `notification` also refuses `(None, None)`, so without this change the `owner_to_confirm` alert would be dropped. `(None, None)` with `owner_to_confirm: false` stays a broken contract. Tests in O1 (the published payload) and O3 (the sentence sent for `(None, None, true)`, refusal kept for `(None, None, false)`). |

Open with the user: unchanged (P-1's conditional return, R6).

## R14. Revision 14: questions from the G1 build (`agent/g1` @ `09b882ce`, 2026-12-16; text only, wins over earlier sections where they differ)

| Item | Answer |
|---|---|
| **1. Scope of G1 and R1** | Confirmed: R2 wins over D9 and D14. **M-I4 (`residue_product_id`) with `products.is_residue`, and the three ports `ShareholderDirectory`, `BoardPriceDirectory`, `SaleDirectory` (with fakes), are in G1** (R2.4, R2.12, R3.3). **R1 keeps only the residue settings routes and the product-removal guard.** D9's M-I4 row, D14's G1 and R1 rows are updated in place. The dev followed the right sections. |
| **2. `UserDirectory`** | Recorded in D3.10 and in INT's adapter list: `names(company_id, user_ids)` for the history's `user_name` and `reversed.by_name`, slice G1 (port and fake), adapter in INT. The adapter is built like `audit`'s `PartyAuthActorDirectory`, but **limited to the company's users**: `party::find_member_contacts(company_id, ids)` (or the member-names query), never the unscoped `find_user_contacts`, so the history of company A can never name a user only by a lookup outside A. A user who is no longer a member gives `null` (the screen shows "Usuário removido"), as `weighing`'s `MembershipDirectory::names` does. A test in INT: a user of another company, and a removed member, are not named. |
| **3a. Integration keys and the assistant: every `actions` flag `false`** | **Right.** A key gets 403 on every grain-debt write (D8.3), and the assistant's `charge`, `offset`, `waive` and `waive_reverse` are `closed` (D8.3), so neither may do any of the three actions; the flags say what the caller may do (D3.9). It stays a hint: each write still checks on the server. |
| **3b. `reference_value` only for a grain waiver** | **Right** (D3.9: "for grain, `null` without a lousa"). A residue waiver has no lousa value: residue debts carry no price (R2.4, Q-30). `reference_price_per_sack` is still answered as read when the action was registered (`null` when there was none). |
| **3c. A summary row when `open_quantity > 0` or the company total `< 0`** | **Replaced on 2026-12-30**: only when a partner owes the product (`open_quantity > 0`), as D3.9 now says, ignoring the list filters. |
| **3d. Owners whose name is not found sort last** | **Right**: D3.9 orders by `open_quantity` desc, then owner name; an owner without a name (partner purged or not found) comes after the named ones of the same quantity, then by `owner_id`, product, harvest so the order is total and paging is stable. |
| **Noted in the code, a correction** | `list.rs` sets `offset: may_move && is_grain && !is_residue`. D3.9 says offset: "grain, caller may", and R2.4's `residue_debt_grain_only` restricts the charge, the sócio conversion and the `POST /movements` `Sale`, **not** the offset: an offset settles the debt in grain of the same product (a `Correction` between harvests), which is exactly how a residue debt may be settled (Q-30). So the flag is `offset: may_move && is_grain`, without `!is_residue`; G5's offset route must not refuse a residue debt either (when the residue product is outside `Grain`, `is_grain` is already `false` and D3.5's `grain_debt_offset_not_grain` applies). If the dev had a reason for the exclusion, it comes back to the Architect before G5. |
| **4. The export `estoque/acoes_dividas_de_grao.csv` (R2.9)** | Owned by **G2 at the latest** (G1 may build it early), the first slice that writes an action: the file (all columns of R2.9: kind, partner, product, harvest, quantity, price, reference price, reason, who, when, reversal) and `movimentos.csv`'s new origin and purpose values ship with the first write, so no release has actions the export misses. G4 and G5 add no column: their kinds (`waived`, `offset`) appear as rows. G1 writes no action, so it has nothing to export. |
| **Security L-1: reference prices** | `reference_price_per_sack` and `reference_value` in `GET /grain-debts/history` are `null` unless the caller is the owner or has `board_price:read` or `title:read`, as `finance`'s own lousa reads require; recorded in R2.8. The dev builds it in G1; a test: a member and an integration key with only `stock_balance:read` get `null`, a member with `board_price:read` gets the values. |
| **Security L-2: personal data for integration keys** | **Open with the user, R14-Q1 below.** Until the answer, G1 builds the history as it is (the read permission decides); the change for option (b), if chosen, is a few lines in the history's mapping and its test. |
| **Security L-3: release gate for the reasons** | Written into the slice table (D14 and R11.5 rows): **G4 (G4a and G4b), the first writer of waiver reasons, ships only in the same release as K14** (the `PartnerPurged` subscriber that replaces a purged partner's reasons, and the `grain_debt_actions` guard). K14 adds a test that the **company purge still works with the guard installed** (the purge's CTE deletes `grain_debt_actions` before the movements, R2.9, and the guard refuses only `UPDATE`s). The export: G2 at the latest (row 4). |

### R14-Q1 (pergunta para o usuário, pt-BR)

**Chaves de integração e os dados pessoais do histórico de dívidas de grão.** Uma chave de integração (um programa, não uma pessoa) com a permissão de ver saldos de estoque lê o histórico de dívidas de grão, que mostra o motivo de cada "Não cobrar", o motivo do estorno e o nome de quem fez cada ação. O assistente de IA só vê esses dados com o acesso "tudo" por isso; as chaves não têm essa trava.
- (a) A mesma regra do "Não cobrado" dos títulos (#140, decidida): a chave que tem a permissão de leitura vê os motivos e os nomes, como uma pessoa com a mesma permissão.
- (b) Para chaves de integração, o motivo, o motivo do estorno e os nomes vêm sempre vazios; só pessoas os veem.
- **Recomendo (b):** hoje nenhum programa precisa desses motivos, e são textos livres que podem ter dados pessoais; se um dia uma integração precisar, abre-se com uma decisão sua. (a) mantém uma regra só para títulos e dívidas, se o senhor preferir a coerência.

Open with the user: unchanged (P-1's conditional return, R6), plus R14-Q1.
