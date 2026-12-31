# ADR 0032: Reversing manual exits, losses and adjustments

**Status:** **proposed** (2026-11-19). It is written from the plan `inbox/reports/prancheta-manual-reversal-plan.md` and the user's decisions of 2026-11-19 ~14:20 (`docs/delivery/decisions.md`, "manual movement reversal Q-1..Q-8 … with changes").
- **The contract (D6 and the OpenAPI fragment) is ready for Bigorna (S1) and Lixa (MSW and tests).**
- Gates before it is accepted: Code Review, QA Backend, and QA Security (the write path on the reverse route and the negative confirmation). Alicerce only if a migration appears; none is expected.

**Spec:** `docs/product/features/manual-movement-reversal.md` (`build/po-manual-reversal`, Bússola).
**Design:** `inbox/reports/paleta-manual-reversal-design.md`, applied by Paleta to `frontend/docs/design/screens/inventory/movement.md`.
**Base:** `build/be-negative-manual` @ bb2d6a59, which is #82 S1/S2 (ADR 0031) on `build/first-round`. This work is built **on top of #82**, because it shares `reverse.rs`, `movement.rs`, `stock_policy.rs`, `http/movement.rs`, the MCP and `openapi.json`.
**Contract fragment:** `docs/adr/0032-manual-movement-reversal.openapi.yaml`.

**Amendment 2026-12-30 (EST-10):** in D4, `Never` for the company's own stock holds only for products that aren't grain. Undoing a manual increase, or a purchase, of its own grain may leave it below zero, with a person's confirmation; an integration key and the assistant still get `insufficient_stock`. See Negative balances in [inventory stock balances](../../backend/crates/inventory/docs/stock-balances.md).

## Context

- The farm took agrochemicals out of stock with manual exits that carry `used_in_harvest_id`, and that put their cost on the harvest.
- Field applications now post their own exits (origin `field_application`) and move the cost to the planting. With both in place, every product counts twice: the stock goes negative and the harvest cost doubles.
- `POST /movements/{id}/reverse` reverses only a purchase or sale transfer, or an input-purchase entry (`inventory/src/enterprise/entities/movement.rs:311-323`). A manual movement cannot be undone except by a hand-made opposite movement.
- A second case: a manual increase adjustment was registered by mistake on a partner (#82). Reversing it leaves that partner below zero. The user wants that to be possible, with explicit confirmation.

What already exists, verified in the plan (§1 there, with file:line):
- `Movement::reversal` mirrors every line at its **known original cost** and keeps each line's `harvest_id`. It sets `reason` and `used_in_harvest_id` to `None` (`movement.rs:189-207`).
- `reversed_by_id` is derived, not stored. "Reversed once" is the unique index `movements_reversal_key (origin_id) WHERE origin = 'reversal'`.
- The harvest costs report (`used_in`) already nets a reversal through the link to its original (`movement_repository.rs:812-830`).
- The reversal event (`MovementRegistered.reverses_id`) already makes finance undo a linked withdrawal (`finance/.../movement/apply.rs:393-440`).

## D1. What becomes reversible

`Movement::is_reversible` gains exactly one case: **origin `manual` and kind `exit`, `loss` or `adjustment`**, not reversed yet.
- These keep their current answer: a manual entry, a manual transfer (`correction` included), a reversal, and the origins `ticket`, `field_application`, `harvest_closing`, `purchase` and `input_purchase`.
- The guard lives in the domain, not in HTTP.

## D2. The reversal movement

- **Lines:** as today. Each line keeps its product, owner and **line `harvest_id`**, with the quantity's sign flipped, at the **original line cost** (user Q-3b, Q-7).
  - So grain returns to the harvest it left, never "sem safra". A test asserts the line `harvest_id` of a reversal.
- **Cost:** the stock comes back at the cost that left, and the moving average blends with the current stock. This is the existing rule for every reversal.
  - Using the original cost is also what nets the harvest cost to zero, because `used_in` sums line costs.
  - When the exit emptied the balance, a rounding residue of a few cents may remain (Alicerce).
- **`used_in_harvest_id` is not copied** (user Q-7). The netting goes through the origin link. The DB (`movements_used_in_harvest_check`) and the domain allow the field only on exit and loss. The screens show the original's harvest.
- **`reason`:** `Movement::reversal(original, occurred_at, reason)` stores the optional reason on the reversal row, in the existing `inventory.movements.reason` column.
  - The rule is the existing `REASON` text rule (`enterprise/value_objects/text.rs:3,19-45`): trimmed, blank becomes `None`, at most 200 characters, and no control characters, so no line breaks.
  - A violation answers 422 `invalid` with `field: "reason"`.

## D3. Guards (usecase order; all before any write)

1. `movement:create` (unchanged, Q-1).
2. Not found or another company: 404 (unchanged).
3. **Not reversible:** 422 `movement_not_reversible`, with `error.reason` and the message below. The code is unchanged for existing clients; the web re-reads on it.

   | `error.reason` | Message |
   |---|---|
   | `already_reversed` | "Este movimento já foi estornado." |
   | `is_reversal` | "Um estorno não pode ser estornado." |
   | `not_reversible` | "Este movimento não pode ser estornado." |

4. **Harvest closing in force (manual reversals only):** 422 `harvest_closing_in_force`, "A safra {safra} está fechada. Reabra o fechamento da safra antes de estornar este movimento." The error carries **`error.harvest_id`**, the closed harvest (the first by `used_in_harvest_id`, then by line order).
   - The harvests checked are the original's `used_in_harvest_id` and every line's `harvest_id`.
   - "In force" means `reopened_at IS NULL`, **partial closings included** (Q-3).
   - Inventory checks through a new port, `HarvestClosingDirectory::in_force(company_id, &[harvest_id]) -> Vec<(harvest_id, harvest_name)>`, implemented in `app` over finance's `HarvestClosingRepository::in_force` (`finance/src/infra/database/harvest_closing_repository.rs:374`). Inventory never reads finance tables.
   - The check runs as late as possible, just before the register.
   - The purchase, sale and input-purchase reversals keep their current rules.
5. **Balances:** the reversal goes through `register` → `apply_lines` (ADR 0013 lock order, ADR 0031 D1). See D4.
6. **Concurrency:** two reversals of one movement at once. The loser hits `movements_reversal_key` inside its transaction and writes nothing. The answer stays **409 `conflict`**, unchanged for every reversal kind; the web re-reads and shows "Estornado".

## D4. Negative balances (user Q-2, changed: the same rule as #82 S1)

The user rejected "a reversal never goes negative". A **manual** reversal follows ADR 0031 D1–D3.
- **Policy:**
  - A reversal line that takes from a **partner's** balance (an owner is set) is `OnConfirmation` when the reversed movement's origin is `manual`.
  - It is `Never` for the **company's own stock** (no owner), and for every other reversal (purchase, sale, input purchase: their rules are unchanged).
  - `stock_policy::negative_policy` needs the reversed movement's origin. Bigorna picks the mechanism, for example a field on the reversal's draft or a policy argument. The policy table in `stock_policy.rs` stays the single source.
- **Without confirmation:** 422 `negative_balance_unconfirmed` with `field: lines.<n>.quantity` and `error.balance` `{ index, line, product_id, owner_id, harvest_id, unit, current, resulting }`.
  - This is exactly ADR 0031 D2/D3: `current` and `resulting` are null without `stock_balance:read`, and nothing is written.
  - The brief called this code `negative_balance_requires_confirmation`. The **existing** #82 code is `negative_balance_unconfirmed`, and it is used here so the web and the MCP reuse one handling.
- **With `confirm_negative_balance: true`:** the reversal registers. The 200 `negative_balances` lists every partner balance it left below zero (the `NegativeBalanceData` of POST /movements, with `quantity` null without `stock_balance:read`). It is empty otherwise.
  - The audit `after` carries `negative_balance_confirmed: true` (ADR 0031 D6).
  - For an exit, a loss or a decrease adjustment, the reversal **adds** stock and never asks.
- **Company stock:** 422 `insufficient_stock` with `error.balance`, flag or not. This covers, for example, the reversal of an increase adjustment of company stock whose stock was consumed.
- **A partner going below zero** (example with invented numbers): reversing the increase without the flag answers `negative_balance_unconfirmed` with `resulting` = −26.412,66 kg. With the flag, it registers and `negative_balances` shows −26.412,66 kg. Fixtures use synthetic data.
- **The web flow** is the #82 S1 pattern:
  1. "Estornar" sends no flag.
  2. On `negative_balance_unconfirmed`, the dialog shows the #82 negative-confirm step with `current → resulting`.
  3. "Estornar mesmo assim" resends with `confirm_negative_balance: true`.

  A balance that changed between the two calls is decided by the second call, atomically.

## D5. HTTP contract (fragment: `0032-manual-movement-reversal.openapi.yaml`)

- `POST /movements/{id}/reverse` accepts an **optional** JSON body `ReverseMovementBody { reason?: string | null, confirm_negative_balance?: boolean }` with `additionalProperties: false`.
  - No body, an empty body (with or without `Content-Type`) and `{}` behave exactly as today. Test all three.
  - A **non-empty** body needs `Content-Type: application/json`; otherwise the answer is 400 `bad_request`, like every JSON route (gate 049913fc, L-1).
- The 200 shape is unchanged (`RegisteredMovementBody`). The description of `negative_balances` changes from "always empty" to D4's rule.
- New in the 422s: `harvest_closing_in_force`, `error.reason` on `movement_not_reversible`, `negative_balance_unconfirmed` with `error.balance`, `insufficient_stock` with `error.balance`, and `invalid` on `reason`.
- The 409 `conflict` and the 400/401/403/404 answers are unchanged.
- **`ErrorDetail` gains one optional field, `harvest_id: uuid`** (shared_kernel; additive, omitted when null, like `balance` and `index` in ADR 0031). Only `harvest_closing_in_force` sets it; the message also names the harvest. Aligned with Paleta's design (`build/design-manual-reversal` @ 0b3a67eb).
- `openapi.json` is regenerated from `utoipa` in S1. Lixa regenerates `schema.ts` from it, never by hand.

## D6. Integration keys and the assistant

- **Integration keys** keep their access to the route (Q-1). Their `confirm_negative_balance` is **not honoured**: they get 422 `negative_balance_unconfirmed`. This is the same rule as ADR 0031 L-2, "refuse", which is still pending the user. If the user allows it there, it is allowed here in the same change.
- **The assistant (MCP):** `inventory_movement_reverse` stays `write` / `soft`, one atomic movement outside the #82 batch. The assistant's `confirm_negative_balance` is **not honoured**, as on the single `POST /movements` for the #82 flows (ADR 0031 S1 delta).
  - A reversal that needs confirmation answers the assistant with `negative_balance_unconfirmed` and the balance. The MCP text tells the user to confirm it on the movement screen.
  - Why not more: confirming through the assistant needs a validate-only reverse preview bound to the confirmation token, as `POST /movements/batch/preview` is. That is a follow-up if the user wants it.
  - **This also covers the user's production step:** reverse the wrong increase on the screen, after "pode aplicar".
- **MCP texts:**
  - The description says that manual exits, losses and adjustments are reversible, with an optional `reason`, the closing refusal and the negative-balance refusal.
  - The enricher line "Desfaz a entrada no estoque" (`mcp/src/enrichers.rs:483`) becomes "Desfaz o movimento no estoque (lança o movimento inverso)".
  - The preview shows the original's product, quantity, cost and harvest.

## D7. Audit and events

- The audit is unchanged in mechanism: `movement_action(actor, "reverse", reversal, negatives)` per reversal, in the write transaction. `after` gains `reason` (already a personal field) and `negative_balance_confirmed`.
- **`MovementRegistered`** is unchanged. A manual exit from a producer's balance is a finance withdrawal, and finance already undoes it, fee included, from `reverses_id` (Q-4). S1 adds tests only.

## D8. Field applications and harvest closing

- **Field applications:** no change. After the manual exit is reversed, the stock is back, and the application's own exit takes it and moves the cost to the planting (acceptance test 4). The order for the user is to reverse first, then record the applications.
- **The closing preview** reads grain balances through finance's `StockDirectory` (`quantity`, `grain_balances`, `is_reversed`). Those are netted by construction, so no change is needed there.
- **Race (Q-8, accepted):** the closing check (D3.4) is read before inventory's transaction, and there is no cross-module lock. A closing committed in the same instant is not seen.
  - The harvest cost report shows the reversal anyway. A grain-line difference against the snapshot is fixed by the next reopen and close.
  - This is documented in `crates/inventory/docs`.

## D9. Answers to Paleta (design C-1..C-6)

- **C-1, reason:**
  - Optional, trimmed, blank sent or omitted = `null`, at most 200 characters, counted as Unicode characters (`chars`).
  - **Line breaks are refused**: control characters answer 422 `invalid` "O motivo tem caracteres inválidos." Use a single-line `Input` with the "0/200" counter, or a textarea that blocks Enter. A single-line `Input` is recommended.
  - Omit the field when it is empty.
- **C-2, active closing:** 422 `harvest_closing_in_force` with **`error.harvest_id`** (D3.4, D5), and the message names the harvest. No `closing_id`. The design's link "Ver a posição da safra" (`/comercial/posicao-da-safra?safra={error.harvest_id}`, with `finance_report:read`) uses it.
- **C-3:** the same code, `movement_not_reversible`, with `error.reason` `already_reversed` | `is_reversal` | `not_reversible` and the messages of D3.3. Re-read the movement on every `movement_not_reversible` and on 409 `conflict`, as today.
- **C-4 (Q-2 changed):** yes, as D4.
  - The reverse call sends `confirm_negative_balance: true` only after the 422 `negative_balance_unconfirmed` step.
  - The 200 `negative_balances` lists the partner balances left below zero.
  - The dialog reuses the #82 negative-confirm component (`components/shared/negative-balance-confirm.tsx` on `fe-negative-manual`).
  - `insufficient_stock` (company stock) is shown inside the dialog with `current → resulting`, and there is no confirm option.
- **C-5:** yes. S1 updates the `utoipa` 200, 409 and 422 descriptions and the request body so `openapi.json` and `schema.ts` regenerate. The texts are those of the fragment.
- **C-6 (Q-4 = include):** the button is **not** hidden for a producer's exit.
  - The web recognises a withdrawal as a manual `exit` whose line has a non-null `owner_id`, which is a producer's grain balance. The dialog then shows Paleta's sentence 3.2.4 ("O financeiro desfaz a retirada…").
  - A loss or an adjustment with an owner is not a withdrawal, so it gets no finance sentence.

## D10. Slices

| Slice | Owner | Content | Depends on |
|---|---|---|---|
| S1 backend + MCP | Bigorna | D1–D8, tests first (spec AC-1..AC-15 plus the Q-2/Q-7 ACs; Alicerce's real-pool list in the plan §4), `crates/inventory/docs`, MCP texts, `openapi.json` | this contract; on `build/be-negative-manual` |
| S2 design | Paleta | `movement.md` / `patterns-dialogs.md`: detail only, Motivo (single line, C-1), the negative-confirm step (C-4), errors (C-2/C-3) | this ADR |
| S2 web | Lixa (one owner of the shared FE files for the wave) | the plan's D11 with this contract; MSW and test skeleton now against the fragment | S1 OpenAPI, S2 design, #82 FE merged |
| S4 setting | later (Q-5) | "Defensivos só saem do estoque por aplicação", agrochemical + fertilizer; seeds still open | the user |

**No migration** (Alicerce, `inbox/reports/alicerce-manual-reversal-data.md` §7).

## Consequences

- (+) The ledger stays append-only. A wrong manual exit, loss or adjustment is undone with one action, and the harvest cost, the stock, the finance withdrawal and the audit stay consistent.
- (+) There is one negative-balance rule across manual writes and their reversals (ADR 0031), and one error shape.
- (−) `stock_policy` needs the reversed movement's origin. This is a small change to its input, and the policy table stays the single source.
- (−) The assistant cannot confirm a negative reversal; that is done on the screen (D6).
- (−) The closing/reversal race is accepted (D8).
- **Reversibility:** additive code, with no schema change. Reverting the code leaves the existing reversal rows valid, because they are ordinary `reversal` movements.
