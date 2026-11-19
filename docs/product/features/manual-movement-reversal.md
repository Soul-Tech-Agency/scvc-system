# "Estornar" on manual exits, losses and adjustments

**Status:** **specified 2026-11-19** (draft for the plan; no code until the user approves the plan). S1 and S2 become **ready** once the user answers Q-1 to Q-4; S3 depends on S1; S4 (optional setting) waits for Q-5 and Q-6.
**Backlog:** proposed as backlog item **#83**, widened: #83 was opened as a stub on `build/po-negative-manual` (`features/reverse-manual-adjustment.md` (on that branch), adjustments only). This spec covers manual exits, losses and adjustments and replaces the stub when both branches are integrated (the Maestro confirms the number and the merge; see [Notes for integration](#notes-for-integration)).
**Request (canonical input):** `inbox/specs/manual-movement-reversal-request.md` (the user's task, 2026-11-19 ~13:20).
**Depends on:** #82 S1/S2 (`build/be-negative-manual`; same usecases, routes and assistant writes). This work is planned on top of #82.
**Modules:** `inventory`, `finance` (closing guard; withdrawals follow reversals as today), `farming` (read only: planting costs), `mcp`, `audit`, frontend.

**Canonical rules this spec relies on (not duplicated):**
- [transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md) (Reversing a movement)
- [movements](../../../backend/crates/inventory/docs/movements.md) (`MovementOrigin`, `reason`, `used_in_harvest_id`)
- [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) (Average cost; negative-balance policy of ADR 0013/ADR 0031)
- [finance stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) (Applying a movement, steps 4-5)
- [fields](fields.md) (#39: field applications and planting costs)
- `features/negative-manual-movements.md` (#82; on `build/po-negative-manual`, not yet on this base)

## Problem

On the farm, agrochemicals were taken out of stock with **manual exits** ("Uso na Soja 2026/27": kind `exit`, origin `manual`, `used_in_harvest_id` = the harvest). Their cost went to the whole harvest. Now each **field application** (`POST /field-applications`, #39) creates its own exit (origin `field_application`) and puts the cost on the talhão (planting). With both, each product is counted twice: the stock runs out and the harvest cost doubles.

The fix is to undo those manual exits. Today it cannot be done: `POST /movements/{id}/reverse` ("Estornar") accepts only `Purchase`/`Sale` transfers and input-purchase entries.

**Users:** the farm's owner and members with `movement:create`; the assistant (MCP) acting for them.
**Outcome:** a wrong or superseded manual exit, loss or adjustment is undone with one "Estornar", linked to the original; stock, average cost and harvest cost come back as if it had not counted, and the history stays complete.

## What exists today (verified on `build/be-negative-manual` @ bb2d6a59)

| Fact | Where |
|---|---|
| `is_reversible` is true only for a `Transfer` with purpose `Purchase`/`Sale` and an `Entry` with origin `InputPurchase`, never reversed | `backend/crates/inventory/src/enterprise/entities/movement.rs:311-323` |
| A `Reversal` is never reversed ("Um estorno não é estornado.") | `movement.rs:190-192` |
| The reversal is built **without** `reason` and **without** `used_in_harvest_id` | `movement.rs:197-206` |
| Reversing requires `movement:create`; the refusal is `movement_not_reversible`, "Este movimento não pode ser estornado." | `backend/crates/inventory/src/application/usecases/movement/reverse.rs:59-72` |
| Audit: one action `reverse` per reversal | `reverse.rs:108-112` |
| A movement is reversed at most once (unique `origin_id` among `reversal` origins) | `inventory/docs/movements.md:57,120` |
| `reversed_by_id` is derived from the reversal (the original row is not updated) | `inventory/src/infra/database/export/mod.rs:178` |
| A reversal carries the reversed lines' costs with their signs flipped (the reversal of an `Exit` puts its cost back) | `inventory/docs/stock-balances.md:41` |
| A reversal never takes a balance below zero (`insufficient_stock`); an entry into a negative balance keeps the whole cost above zero for a reversal | `stock-balances.md:23,25` |
| Harvest costs = exits and losses with this `used_in_harvest_id`, **minus their reversals** | `inventory/src/infra/http/harvest.rs:366` |
| Field applications never take the stock below zero | `stock-balances.md:23` |
| A manual `Exit` on a producer's balance is a **withdrawal** in `finance` (drying/cleaning fee receivable); a reversal of a withdrawal's movement cancels it, or marks it `Reverted` if its title has settlements | `finance/docs/stock-and-pricing.md:34-35` |
| Harvest closing status is `closed` or `reopened` | `backend/crates/finance/src/enterprise/value_objects/closing_status.rs:2-5` |
| Foliar is a sub-item of fertilizer, not a category; categories are `agrochemical` (Defensivos agrícolas) and `fertilizer` (Fertilizantes) | `inventory/docs/product-categories.md:80`, `inventory/docs/products-and-harvests.md:46,48` |

## Scope

**In:**
- "Estornar" for movements with origin `manual` and kind `exit`, `loss` or `adjustment` (increase or decrease).
- An optional reason on the reversal.
- The harvest-closing guard for these manual reversals.
- Web ("Estornar" on manual movements in the list and the detail, with a confirmation) and the assistant (`inventory_movement_reverse`).
- Audit, as every write.
- Optional slice S4: the company setting "Defensivos só saem do estoque por aplicação".

**Out (confirmed by the request unless marked):**
- Partial reversal (reverse part of the quantity): **no** (user).
- Other origins (`ticket`, `field_application`, `harvest_closing`, `purchase`, `input_purchase`, `reversal`) keep their rules; nothing is widened for them (user).
- Manual `entry` and manual `Correction` transfers: **not requested**; they stay not reversible (proposal; a manual entry can be undone with a decrease adjustment, a `Correction` with another `Correction`, as today).
- Editing or deleting the original movement or its lines: never (append-only ledger; user).
- Bulk reversal of many movements at once: not requested (proposal: out; the farm reverses its "Uso na Soja" exits one by one, or the assistant does it one per confirmation).

## Business rules

Labels: **[C]** confirmed by the user's request · **[E]** existing rule, unchanged · **[P]** proposal pending the user (see Questions).

1. **[C]** A movement with origin `manual` and kind `exit`, `loss` or `adjustment`, not yet reversed, can be reversed.
2. **[C]** The reversal is a new movement (`Reversal`, linked to the original) that mirrors every line: same product, owner, harvest, quantity and cost, opposite sign. The original and its lines never change; the original shows it was reversed and by which movement.
3. **[C]** If the original has a harvest of use (`used_in_harvest_id`), the reversal carries the same harvest, so every harvest cost report nets it out: `GET /harvests/{id}/costs`, the planting costs (where the harvest's spend shows) and the harvest closing preview.
4. **[C][E]** The stock comes back at the **original line's cost**, not at today's average (stock-balances.md:41). The product's average cost is recomputed by the existing rules: the balance's value grows by the original cost and its quantity by the original quantity. When later movements happened in between, the new average is (value now + original cost) / (quantity now + original quantity).
5. **[C]** The optional reason typed by the user is stored on the reversal, under the existing `reason` guard (length, personal data in the audit).
6. **[C]** A movement already reversed cannot be reversed again; a reversal cannot be reversed. Two simultaneous attempts on the same movement: exactly one succeeds, the other is refused, and nothing else is written.
7. **[C][P]** Refused when a harvest touched by the movement has an **active closing**: the closing of that harvest exists with status `closed` (not `reopened`). "Touched" = the `used_in_harvest_id` or the harvest of any line (grain). The message asks to reopen the closing first. (Q-3 confirms the definition.)
8. **[E]** The reversal of an exit, a loss, or a decrease adjustment **adds** stock: it is always possible on quantity. Into a negative partner balance, the existing rule for reversals applies (stock-balances.md:25).
9. **[P]** The reversal of an **increase** adjustment **takes** stock. If the balance no longer has the quantity, it is refused with `insufficient_stock` and nothing is written, as every reversal today (proposal; Q-2 asks whether a partner's balance may go below zero here on confirmation, as #82 allows for a manual decrease).
10. **[E][P]** The reversal of a manual exit on a **producer's balance** (a withdrawal in `finance`) cancels that withdrawal and its fee receivable, or marks it `Reverted` if the receivable was already settled, by the existing rule (finance stock-and-pricing.md:35). Q-4 confirms these are in scope.
11. **[C]** Permission: the same as the current "Estornar" (`movement:create`, or the owner). No new permission (proposal; Q-1 option).
12. **[C]** Every reversal is in the audit log, as the current reversals (action `reverse`), with the reason.
13. **[C][E]** Reversals of `Purchase`/`Sale` transfers and input-purchase entries behave exactly as today (same results, codes and messages).

## Error messages (pt-BR, required wording)

The codes and their HTTP statuses are the Architect's contract; the wording and the distinction between cases are required. **[P]** for the wording.

| Case | Message |
|---|---|
| Already reversed | Este movimento já foi estornado. |
| It is a reversal | Um estorno não pode ser estornado. |
| Origin or kind not reversible (ticket, field application, harvest closing, manual entry, `Correction`, …) | Este movimento não pode ser estornado. (unchanged) |
| Harvest with an active closing | A safra {nome da safra} está fechada. Reabra o fechamento da safra para estornar este movimento. |
| Increase adjustment and the balance no longer has the quantity | the existing `insufficient_stock` message, unchanged |
| S4: setting on, manual exit of a defensivo/fertilizante with a harvest of use | Com a configuração "Defensivos só saem do estoque por aplicação" ligada, registre o uso deste produto pela aplicação no talhão. |

Assumption: for purchase/sale/input-purchase reversals the code stays `movement_not_reversible`; whether their "already reversed" case also gets the clearer text is the Architect's call, provided rule 13 holds (same codes).

## Acceptance criteria

### S1: backend reversal of manual exits, losses and adjustments

- **AC-1 (the user's test 1)** Given a manual exit of 10 L of Score Flexi with cost R$ 2.740,17 and `used_in_harvest_id` = harvest X (company's own stock), when the user reverses it, then:
  - the Score Flexi balance grows by 10 L and its value by R$ 2.740,17;
  - `GET /harvests/X/costs` shows Score Flexi's cost R$ 2.740,17 lower and its quantity 10 L lower (the total too);
  - the original movement keeps every field and line as before, and its `reversed_by_id` is the new reversal;
  - the reversal has kind `reversal`, is linked to the original, carries harvest X as its harvest of use, and its line is +10 L at R$ 2.740,17.
- **AC-2** Given a manual loss (with or without a harvest of use), when reversed, then the stock and value come back as in AC-1; with a harvest of use, the harvest cost drops by the loss's cost.
- **AC-3** Given a manual decrease adjustment, when reversed, then the balance grows by its quantity and its cost. Given a manual increase adjustment, when reversed, then the balance drops by its quantity and its cost; if the balance no longer has the quantity, it is refused (`insufficient_stock`) and nothing is written (pending Q-2).
- **AC-4** Given a movement with a reason typed in the reversal request, then the reversal stores that reason; without a body or with an empty reason, the reversal has no reason. A reason over the existing limit is refused with the existing `reason` error.
- **AC-5 (the user's test 2)** Given a movement already reversed, when reversed again, then it is refused with "Este movimento já foi estornado." and nothing is written (no movement, no balance change, no audit write action, no event).
- **AC-6** Given a reversal, when someone tries to reverse it, then it is refused with "Um estorno não pode ser estornado." and nothing is written.
- **AC-7** Given two reversal requests for the same movement at the same time, then exactly one reversal exists afterwards and the other request gets the AC-5 refusal.
- **AC-8 (the user's test 3)** Given a manual exit whose harvest of use has a closing with status `closed`, when reversed, then it is refused with the closing message naming the harvest, and nothing is written. Given the closing was `reopened`, the reversal succeeds.
- **AC-9** Given movements of origin `ticket`, `field_application`, `harvest_closing`, a manual `entry` or a manual `Correction` transfer, when reversed, then they are refused with "Este movimento não pode ser estornado." exactly as today.
- **AC-10 (the user's test 5)** Reversals of `Purchase`/`Sale` transfers and of input-purchase entries give the same results, codes and messages as before; the existing reverse tests pass unchanged.
- **AC-11** Given a manual exit of a producer's grain (a withdrawal), when reversed, then `finance` cancels that withdrawal and removes its fee receivable; if the receivable has settlements, the withdrawal becomes `Reverted` and the receivable stays (existing rule; pending Q-4).
- **AC-12** Company isolation: a movement of another company is answered as not found (404), and a reversal never touches another company's balance. Permission: without `movement:create` (and not owner) → 403; the owner always can.
- **AC-13** Audit: each reversal writes one audit record with action `reverse`, the reversal and the original's id, and the reason (as personal data, like `reason` today).
- **AC-14 (average cost)** Given Score Flexi with 30 L worth R$ 9.000,00 after the exit (average R$ 300,00/L) and an exit reversed of 10 L at R$ 2.740,17, then the balance is 40 L worth R$ 11.740,17 (average R$ 293,50/L, rounded half up as today).
- **AC-15 (the user's test 4)** Given the manual exit of AC-1 was reversed, when a field application of 10 L of Score Flexi on a planting of harvest X is registered, then it takes the stock, its cost goes to the planting (`GET /plantings/{id}/costs` shows it), and harvest X's cost for Score Flexi counts it once (not twice).

### S2: web "Estornar" on manual movements (depends on S1)

- **AC-16** In the movements list and the movement detail, a manual exit, loss or adjustment not yet reversed shows the action "Estornar" to users who may reverse; it is hidden for those who may not, for a reversed movement, for a reversal, and for the origins of AC-9.
- **AC-17** "Estornar" opens a confirmation showing the product, the owner (or "Estoque próprio"), the quantity with its unit, the cost (as the detail shows it today), the harvest of use (or the line's harvest), and an optional field "Motivo do estorno". Confirming reverses it; cancelling writes nothing.
- **AC-18** After a reversal, the original shows that it was reversed, with a link to the reversal ("Estornado por …"), and the reversal shows the movement it undid ("Estorno de …") and its reason. The balances and the harvest costs page show the new figures on the next load.
- **AC-19** Each refusal of AC-3, AC-5, AC-6, AC-8 shows its pt-BR message in the dialog; nothing changes on screen.

Detailed layout is the Product Designer's.

### S3: assistant (MCP) `inventory_movement_reverse` (depends on S1)

- **AC-20** The operation `inventory_movement_reverse` accepts the manual exits, losses and adjustments of S1, with an optional reason, with the same guards and messages.
- **AC-21** Its description says that manual exits, losses and adjustments are now reversible, besides purchase/sale transfers and input-purchase entries, and that a harvest with an active closing must be reopened first.
- **AC-22** Its preview (as the assistant's writes do today, #57) shows the same facts as AC-17 before the member confirms; the preview refuses what the write would refuse (#82 preview parity).

### S4 (optional): company setting "Defensivos só saem do estoque por aplicação" (pending Q-5, Q-6)

- **AC-23** A company setting, off by default, named "Defensivos só saem do estoque por aplicação"; the owner (or who manages the company settings today) turns it on and off.
- **AC-24** When on, a manual exit with a harvest of use, of a product in the categories decided in Q-6, is refused with the S4 message, through the web, the API and the assistant. Exits without a harvest of use, other categories, field applications, losses and adjustments are not affected.
- **AC-25** When off, nothing changes. Turning it on never changes existing movements.

## Slices and dependencies

| Slice | Content | Depends on | Status |
|---|---|---|---|
| S1 | backend reversal (AC-1 to AC-15) | #82 S1/S2 merged or rebased; Q-1 to Q-4 | specified (ready after Q-1..Q-4) |
| S2 | web (AC-16 to AC-19) | S1's contract (can start on design with the contract) | specified |
| S3 | assistant (AC-20 to AC-22) | S1 | specified |
| S4 | optional setting (AC-23 to AC-25) | Q-5, Q-6; independent of S1 | specified |

S2 and S3 run in parallel once S1's contract is fixed. S4 is independent and can be left for later without blocking the fix of the double counting.

**Operational note for the farm [P]:** reverse the manual "Uso na Soja" exits **before** registering the field applications of the same products: field applications never take the stock below zero, so while the manual exits stand, the applications of those products would be refused for lack of stock (stock-balances.md:23).

## Questions for the user

| # | Question | Options | Recommendation |
|---|---|---|---|
| Q-1 | Who may reverse a manual movement? | (a) the same as "Estornar" today: `movement:create` or the owner; (b) only the owner | **(a)**: the same permission that creates the movement; the audit records who did it |
| Q-2 | Reversing a manual **increase** adjustment takes stock. If a producer's balance doesn't have it any more: | (a) refuse, as every reversal today; the user records a decrease adjustment with confirmation (#82); (b) allow below zero on confirmation, as #82's manual decrease | **(a)**: simpler, keeps "a reversal never goes negative"; the farm's case (exits) never takes stock |
| Q-3 | "Active closing" of the harvest: | (a) a closing with status `closed` (partial or not), not `reopened`; (b) also block when any closing ever existed | **(a)**: a reopened harvest can be corrected, as the request says ("reopen the closing first") |
| Q-4 | A manual exit of a **producer's grain** is a withdrawal with a drying/cleaning fee. Reverse those too? | (a) yes: the withdrawal is cancelled with its fee receivable, or `Reverted` if already paid (existing rule); (b) only the company's own stock (inputs) | **(a)**: the request covers every manual exit, and `finance` already handles a withdrawal's reversal |
| Q-5 | The setting "Defensivos só saem do estoque por aplicação": | (a) now, as S4 in the same delivery; (b) later, as its own item after the reversal is in use | **(b)**: the reversal fixes the double counting alone; the setting adds a company-settings screen, the API and the assistant guard; it can follow without risk |
| Q-6 | Which products does the setting cover? (Foliar is a kind of Fertilizante, not its own category.) | (a) Defensivos agrícolas only; (b) Defensivos agrícolas and Fertilizantes (all, foliar included); (c) Defensivos agrícolas and only the foliar fertilizers | **(b)**: matches "agrochemical and fertilizer/foliar" and what the field application records; seeds stay out unless the user asks |

Also confirmed by the request, no question needed: cost of the reversal = the original line's cost (rule 4); no partial reversal; other origins unchanged.

## Notes for integration

- This worktree's base (a3b35297) predates backlog rows #80-#83 and the #82/#83 specs, so this branch **does not edit `backlog.md`** to avoid a conflict. At integration, the Maestro (or the designated editor) updates row #83: feature "'Estornar' on manual exits, losses and adjustments, linked to the original movement; harvest cost netted; optional setting (S4)", status "specified", modules `inventory`, `finance`, `mcp`, `audit`, frontend, depends on #82, spec `features/manual-movement-reversal.md`. The stub `reverse-manual-adjustment.md` then points here (one line).
- After the user's answers: record them here (Answered questions) and in the `inventory` docs (transfers-and-reversals.md, "Reversing a movement") as canonical rules.
