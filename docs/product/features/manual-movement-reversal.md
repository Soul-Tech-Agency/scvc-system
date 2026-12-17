# "Estornar" on manual exits, losses and adjustments

**Status:** **ready (S1 backend with the MCP texts; S2 web, detail page only, after S1's OpenAPI and the design delta)**. The user answered Q-1 to Q-8, Q-3b, Q-FE-1 and Q-FE-2 on 2026-11-19 ~14:20, as recommended except **Q-2 (changed)** and **Q-7 (accepted with a precision)**. See [Answered questions](#answered-questions) and `docs/delivery/decisions.md`. S4 (the setting) is **postponed** (Q-5).
**Backlog:** #83 (already in the backlog; it was opened as a stub for manual adjustments, `features/reverse-manual-adjustment.md` on `build/po-negative-manual`). This spec widens it to manual exits, losses and adjustments and replaces the stub at integration.
**Request (canonical input):** `inbox/specs/manual-movement-reversal-request.md` (the user's task, 2026-11-19 ~13:20).
**Plan and contract:** `inbox/reports/prancheta-manual-reversal-plan.md` (D1-D12, slices); ADR 0032 (Prancheta, in progress) holds the codes and fields. This spec holds the outcomes and the pt-BR wording.
**Depends on:** #82 S1/S2 (`build/be-negative-manual`; same usecases, routes and assistant writes, and the negative-balance confirmation reused here).
**Modules:** `inventory`, `finance` (closing guard read through a port; withdrawals follow reversals as today), `farming` (read only: planting costs), `mcp`, `audit`, frontend.

**Canonical rules this spec relies on (not duplicated):**
- [transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md) (Reversing a movement)
- [movements](../../../backend/crates/inventory/docs/movements.md) (`MovementOrigin`, `reason`, `used_in_harvest_id`)
- [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) (Average cost; negative-balance policy of ADR 0013/ADR 0031)
- [finance stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) (Applying a movement, steps 4-5)
- [fields](fields.md) (#39: field applications and planting costs)
- `features/negative-manual-movements.md` (#82; on `build/po-negative-manual`, not yet on this base): the confirmation of a partner's negative balance (its AC-1 to AC-4, AC-11 to AC-13)

## Problem

On the farm, agrochemicals were taken out of stock with **manual exits** ("Uso na Soja 2026/27": kind `exit`, origin `manual`, `used_in_harvest_id` = the harvest). Their cost went to the whole harvest. Now each **field application** (`POST /field-applications`, #39) creates its own exit (origin `field_application`) and puts the cost on the talhão (planting). With both, every product is counted twice: the stock runs out and the harvest cost doubles.

The fix is to undo those manual exits. Today that is not possible: `POST /movements/{id}/reverse` ("Estornar") accepts only `Purchase`/`Sale` transfers and input-purchase entries. The same need exists for a wrong manual adjustment (#82: the increase `01a1f139-adae-73ba-9b5c-e42512ba9f96` on a producer's balance).

**Users:** the owner and members with `movement:create`; the assistant (MCP) acting for them; integration keys with today's access to the route.
**Outcome:** a wrong or superseded manual exit, loss or adjustment is undone with one "Estornar", linked to the original. Stock, average cost and harvest cost come back as if it had not counted, and the history stays complete.

## What exists today (verified on `build/be-negative-manual` @ bb2d6a59)

| Fact | Where |
|---|---|
| `is_reversible` is true only for a `Transfer` with purpose `Purchase`/`Sale` and an `Entry` with origin `InputPurchase`, never reversed | `backend/crates/inventory/src/enterprise/entities/movement.rs:311-323` |
| A `Reversal` is never reversed ("Um estorno não é estornado.") | `movement.rs:190-192` |
| The reversal keeps each line's product, owner, **harvest** and quantity with the sign flipped; it is built **without** `reason` and **without** `used_in_harvest_id` | `movement.rs:189-207` |
| Reversing requires `movement:create`; the refusal is `movement_not_reversible`, "Este movimento não pode ser estornado." | `backend/crates/inventory/src/application/usecases/movement/reverse.rs:59-72` |
| Audit: one action `reverse` per reversal | `reverse.rs:108-112` |
| A movement is reversed at most once (unique `origin_id` among `reversal` origins) | `inventory/docs/movements.md:57,120` |
| `reversed_by_id` is derived from the reversal; the original row is not updated | `inventory/src/infra/database/export/mod.rs:178` |
| A reversal carries the reversed lines' costs with their signs flipped (the reversal of an `Exit` puts its cost back) | `inventory/docs/stock-balances.md:41` |
| Today every reversal line uses the `Never` negative policy (`insufficient_stock`) | `stock-balances.md:23` |
| Harvest costs = exits and losses with this `used_in_harvest_id`, **minus their reversals** (through the link to the original) | `inventory/src/infra/http/harvest.rs:366`; plan D3 |
| Field applications never take the stock below zero | `stock-balances.md:23` |
| A manual `Exit` on a producer's balance is a **withdrawal** in `finance`; a reversal of its movement cancels it, or marks it `Reverted` if its title has settlements | `finance/docs/stock-and-pricing.md:34-35` |
| Harvest closing status is `closed` or `reopened` | `backend/crates/finance/src/enterprise/value_objects/closing_status.rs:2-5` |

## Scope

**In:**
- "Estornar" for movements with origin `manual` and kind `exit`, `loss` or `adjustment` (increase or decrease).
- An optional reason on the reversal.
- The harvest-closing guard for these manual reversals.
- A partner's balance may go below zero through a reversal, on explicit confirmation, as #82 S1 (Q-2).
- Web: "Estornar" on the **movement detail page** only (Q-FE-1), with a confirmation. Assistant: `inventory_movement_reverse`.
- Audit, as every write.

**Out:**
- Partial reversal (part of the quantity): no (user).
- Other origins (`ticket`, `field_application`, `harvest_closing`, `purchase`, `input_purchase`, `reversal`) keep their rules; nothing is widened for them (user).
- Manual `entry` and manual transfers (`Correction` included): not requested; they stay not reversible.
- Editing or deleting the original movement or its lines: never (append-only ledger; user).
- An "Estornar" action in the movements **list**: no (Q-FE-1; the list links to the detail).
- A "Motivo" field on the finance reversals (purchase, sale, input purchase): no for now (Q-FE-2). The backend accepts a reason on any reversal, so it can come later without a contract change.
- Bulk reversal of many movements at once: not requested.
- The setting "Defensivos só saem do estoque por aplicação": later, its own slice S4 (Q-5).

## Business rules

Labels: **[C]** confirmed (the request or the user's answers of 2026-11-19 ~14:20) · **[E]** existing rule, unchanged.

1. **[C]** A movement with origin `manual` and kind `exit`, `loss` or `adjustment`, not yet reversed, can be reversed.
2. **[C]** The reversal is a new movement (`Reversal`, linked to the original) that mirrors every line: same product, owner, **line harvest**, quantity and cost, opposite sign. The original and its lines never change; the original shows that it was reversed and by which movement. A grain line keeps its harvest on the reversal, so the grain never comes back as "sem safra" (Q-7).
3. **[C]** The harvest of use is **not copied** to the reversal (`used_in_harvest_id` stays empty on it; Q-7). Every harvest cost report still nets the reversal out, through the link to the original: `GET /harvests/{id}/costs` drops by the original's cost. The planting costs read only `farming`'s records and the closing preview reads only grain balances, so neither counts a manual input exit (plan D3). A harvest-filtered movement list shows the original with its "Estornado" mark.
4. **[C][E]** The stock comes back at the **original line's cost**, not at today's average (Q-3b; stock-balances.md:41). The balance's value grows by the original cost and its quantity by the original quantity. With later movements in between, the new average is (value now + original cost) / (quantity now + original quantity). Rounding leaves at most a few cents.
5. **[C]** The optional reason typed by the user is stored on the reversal. Same rule as a movement's reason: trimmed; empty or spaces only = no reason; at most 200 characters; personal data in the audit.
6. **[C]** A movement already reversed cannot be reversed again; a reversal cannot be reversed. Two simultaneous attempts on the same movement: exactly one succeeds, the other is refused as a conflict, and nothing else is written.
7. **[C]** Refused when a harvest touched by the movement has a **closing in force**: a closing of that harvest with status `closed` (not `reopened`), **partial closings included** (Q-3). "Touched" = the original's `used_in_harvest_id` or the harvest of any of its lines. The message names the harvest and asks to reopen the closing first. This guard applies only to the manual reversals of this spec.
8. **[C]** A closing and a reversal committed at the same instant are not detected against each other; this race is accepted and documented (Q-8). The next reopen and close recomputes the figures.
9. **[E]** The reversal of an exit, a loss or a decrease adjustment **adds** stock and is never refused for the balance. Into a negative partner balance, the existing rule for a reversal's cost applies (stock-balances.md:25).
10. **[C] (Q-2, changed by the user)** The reversal of an **increase** adjustment **takes** stock:
    - **a partner's balance** may go below zero, or further below, only with the **explicit confirmation** of #82 S1. Without it, nothing is written and the refusal carries the balance key, the current balance and the resulting balance, so the screen and the assistant can ask for the confirmation. The visibility of the numbers, the audit mark ("confirmed", by whom, through which channel) and which channels may confirm follow #82 S1 exactly as for a manual decrease adjustment;
    - **the company's own stock** is never negative: refused with "Saldo insuficiente no estoque da companhia.", with or without confirmation; nothing is written; **reversed 2026-12-17 for manual grain movements, see #145** ([company-negative-grain-balance](company-negative-grain-balance.md) AC-4): for a `Grain` product the company's stock follows the partner rule above (confirmation); this refusal holds only outside `Grain`;
    - the successful answer lists the partner balances the reversal left below zero, as `POST /movements` does.
11. **[C] (Q-4)** The reversal of a manual exit on a **producer's balance** (a withdrawal in `finance`) cancels that withdrawal and its fee receivable, or marks it `Reverted` if the receivable already has settlements (existing rule, finance stock-and-pricing.md:35). An exit of the company's own stock has no `finance` record.
12. **[C] (Q-1)** Permission: the same as the current "Estornar": `movement:create`, or the owner. Integration keys keep today's access to the route.
13. **[C]** Every reversal is in the audit log as the current reversals (action `reverse`), with the reason and, when confirmed, the negative-balance mark of rule 10.
14. **[C][E]** Reversals of `Purchase`/`Sale` transfers and input-purchase entries behave exactly as today: same results, codes and messages, no reason field on their screens.

## Error and confirmation messages (pt-BR, required wording)

The codes, sub-codes and statuses are ADR 0032's (Prancheta). The wording and the distinction between cases are binding; the final layout of the texts on screen is the Product Designer's.

| Case | Message |
|---|---|
| Already reversed | Este movimento já foi estornado. |
| It is a reversal | Um estorno não pode ser estornado. |
| Origin or kind not reversible (ticket, field application, harvest closing, manual entry, transfer, …) | Este movimento não pode ser estornado. (unchanged) |
| Harvest with a closing in force | A safra {safra} está fechada. Reabra o fechamento da safra antes de estornar este movimento. |
| Increase-adjustment reversal, partner going negative, unconfirmed | the #82 S1 confirmation: "O saldo de {parceiro} vai ficar negativo." (or "fica mais negativo" when already below zero), with "Saldo de {parceiro} em {produto}, safra {safra} (or "sem safra"): hoje {atual}; depois deste estorno, {resultante}." for those who may see balances |
| Increase-adjustment reversal, company stock without the quantity | Saldo insuficiente no estoque da companhia. (existing) |
| Reason over 200 characters | O motivo deve ter no máximo 200 caracteres. |
| Two reversals at once (the loser) | the existing conflict answer; the screen re-reads and shows the movement as "Estornado" |

## Acceptance criteria

### S1: backend reversal of manual exits, losses and adjustments (with the MCP texts)

- **AC-1 (the user's test 1)** Given a manual exit of 10 L of Score Flexi with cost R$ 2.740,17 and `used_in_harvest_id` = harvest X (company's own stock), when the user reverses it, then:
  - the Score Flexi balance grows by 10 L and its value by R$ 2.740,17;
  - `GET /harvests/X/costs` shows Score Flexi's cost R$ 2.740,17 lower and its quantity 10 L lower (and the total too);
  - the original keeps every field and line as before, and its `reversed_by_id` is the new reversal;
  - the reversal has kind `reversal`, is linked to the original, has no harvest of use of its own (Q-7), and its line is +10 L at R$ 2.740,17.
- **AC-2** Given a manual loss (with or without a harvest of use), when reversed, then the stock and value come back as in AC-1; with a harvest of use, the harvest cost drops by the loss's cost.
- **AC-3** Given a manual decrease adjustment, when reversed, then the balance grows by its quantity and its cost.
- **AC-4 (Q-7, line harvest)** Given a manual grain movement (exit, loss or adjustment) whose line is in harvest H, when reversed, then the reversal's line is in harvest H, the balance of harvest H changes, and the "sem safra" balance does not.
- **AC-5 (Q-2, partner negative)** Given a manual **increase** adjustment on a partner's balance, and that balance no longer has the quantity:
  - sent **without** the confirmation → nothing is written; the refusal carries the partner, product, harvest (or "sem safra"), the current and the resulting balance (the numbers only for the owner or a member with `stock_balance:read`, as #82 AC-3/AC-11);
  - sent **with** the confirmation → the reversal is registered; the balance goes below zero (or further below); the answer lists that balance among those left below zero; the audit marks it confirmed, by whom and through which channel (#82 AC-13).
- **AC-6 (the real case)** Given the increase adjustment `01a1f139-adae-73ba-9b5c-e42512ba9f96` of 75.926,04 kg on Marco Filho, whose balance in that product and harvest is 36.867,56 kg, when it is reversed with the confirmation, then the balance becomes **−39.058,48 kg**. Without the confirmation, the refusal shows hoje 36.867,56 kg and depois −39.058,48 kg. (The current balance is derived from the user's figure: −39.058,48 + 75.926,04; QA checks it on the data at the time.)
- **AC-7 (company stock)** Given a manual increase adjustment on the company's own stock that the balance no longer has, when reversed, with or without the confirmation, then it is refused with "Saldo insuficiente no estoque da companhia." and nothing is written. **Reversed 2026-12-17 for manual grain movements, see #145** ([company-negative-grain-balance](company-negative-grain-balance.md) AC-4): holds only for a product outside `Grain`.
- **AC-8** Given a reason in the request, then the reversal stores it trimmed; no body, an empty body, `{}`, an empty or blank reason → the reversal has no reason, and the request works as today. A reason over 200 characters is refused with "O motivo deve ter no máximo 200 caracteres." and nothing is written.
- **AC-9 (the user's test 2)** Given a movement already reversed, when reversed again, then it is refused with "Este movimento já foi estornado." and nothing is written (no movement, no balance change, no audit write record, no event).
- **AC-10** Given a reversal, when someone tries to reverse it, then it is refused with "Um estorno não pode ser estornado." and nothing is written.
- **AC-11** Given two reversal requests for the same movement at the same time, then exactly one reversal exists afterwards, the balance changed once, and the other request gets the existing conflict answer with nothing written.
- **AC-12 (the user's test 3)** Given a manual exit whose harvest of use, or a line's harvest, has a closing `closed` (full or partial), when reversed, then it is refused with the closing message naming the harvest, and nothing is written. Given that closing was `reopened`, the reversal succeeds.
- **AC-13** Given movements of origin `ticket`, `field_application`, `harvest_closing`, a manual `entry` or a manual transfer (`Correction` included), when reversed, then they are refused with "Este movimento não pode ser estornado." exactly as today.
- **AC-14 (the user's test 5)** Reversals of `Purchase`/`Sale` transfers and of input-purchase entries give the same results, codes and messages as before; the existing reverse tests pass unchanged; the closing guard of AC-12 is not applied to them.
- **AC-15 (Q-4)** Given a manual exit of a producer's grain (a withdrawal), when reversed, then `finance` cancels that withdrawal and removes its fee receivable; if the receivable has settlements, the withdrawal becomes `Reverted` and the receivable stays.
- **AC-16** Company isolation: a movement of another company is answered as not found (404), and a reversal never touches another company's balance. Permission: without `movement:create` (and not owner) → 403; the owner always can.
- **AC-17** Audit: each reversal writes one audit record with action `reverse`, naming the reversal and the original, with the reason as personal data, and the confirmation mark of AC-5 when there was one.
- **AC-18 (average cost)** Given Score Flexi with 30 L worth R$ 9.000,00 after the exit (average R$ 300,00/L), and an exit of 10 L at R$ 2.740,17 reversed, then the balance is 40 L worth R$ 11.740,17 (average R$ 293,50/L, rounded half up as today).
- **AC-19 (the user's test 4)** Given the manual exit of AC-1 was reversed, when a field application of 10 L of Score Flexi on a planting of harvest X is registered, then it takes the stock, its cost goes to the planting (`GET /plantings/{id}/costs` shows it), and harvest X's cost for Score Flexi counts it once, not twice.
- **AC-20 (assistant)** `inventory_movement_reverse` accepts the manual exits, losses and adjustments above, with an optional reason, the same guards and messages, and the confirmation of AC-5 under #82 S1's rules for the assistant. Its description says that manual exits, losses and adjustments are now reversible (besides purchase/sale transfers and input-purchase entries) and that a harvest with a closing in force must be reopened first. Its preview shows the product, the quantity, the cost and the harvest of the original, and refuses what the write would refuse (#82 preview parity).

### S2: web "Estornar" on the movement detail page (depends on S1's OpenAPI and the design delta)

- **AC-21** On the **movement detail page**, a manual exit, loss or adjustment not yet reversed shows "Estornar" to users who may reverse (others see today's reader hint). It is not shown for a reversed movement, a reversal, or the origins of AC-13. The movements list has no "Estornar" action.
- **AC-22** "Estornar" opens a confirmation summarising each line: product, owner (or "Estoque próprio"), quantity with its unit, cost, harvest (or "sem safra"); for an exit or loss with a harvest of use, the sentence "O custo sai da safra {safra}"; and an optional field "Motivo (opcional)" with a 200-character limit. Confirming reverses; cancelling writes nothing.
- **AC-23 (Q-2 on screen)** When the reversal would take a partner's balance below zero (AC-5), the dialog shows #82 S1's negative-balance confirmation step with the current and resulting balance (no numbers for members without `stock_balance:read`); "Voltar" keeps what was typed, including the reason. For the company's stock, the refusal of AC-7 is shown and no confirmation is offered (since 2026-12-17, #145: only outside `Grain`; the company's grain stock gets the same confirmation step).
- **AC-24** After a reversal, the original shows "Estornado" with a link to the reversal, and the reversal shows the movement it undid and its reason. The balances, the harvest costs, the planting costs and the closing preview show the new figures on the next view.
- **AC-25** Each refusal of AC-8 to AC-12 shows its pt-BR message; the closing refusal links to the harvest closing. Nothing changes on screen.
- **AC-26 (Q-FE-2)** The finance reversal screens (purchase, sale, input purchase) are unchanged: no "Motivo" field, same texts.

Detailed layout is the Product Designer's (`inbox/reports/paleta-manual-reversal-design.md`, then the design docs).

### S4 (postponed, Q-5): company setting "Defensivos só saem do estoque por aplicação"

Kept for later, its own slice. Decided so far: categories **Defensivos agrícolas (`agrochemical`) and Fertilizantes (`fertilizer`, foliar included)** (Q-6).

- **AC-27** A company setting, off by default, named "Defensivos só saem do estoque por aplicação"; who may turn it on and off is decided with the slice.
- **AC-28** When on, a manual exit with a harvest of use, of a product in those categories, is refused through the web, the API and the assistant with "Com a configuração "Defensivos só saem do estoque por aplicação" ligada, registre o uso deste produto pela aplicação no talhão." Exits without a harvest of use, other categories, field applications, losses and adjustments are not affected.
- **AC-29** When off, nothing changes. Turning it on never changes existing movements.

**Open for S4 (ask the user when the slice is picked up):** seeds (`Sementes`) leave the stock through the planting; should the setting also cover them? No answer yet.

## Slices and dependencies

| Slice | Content | Depends on | Status |
|---|---|---|---|
| S0 | ADR 0032 (Prancheta): contract, codes, reverse body with the reason and the negative confirmation | user answers (done) | in progress |
| S1 | backend, AC-1 to AC-20 (MCP texts folded in), no migration | #82 S1/S2 tip; ADR 0032 contract fragment | **ready** |
| S2 | web, AC-21 to AC-26 | S1's OpenAPI; the design delta (detail only, negative step, Motivo) | **ready** (starts when its inputs land) |
| S4 | setting, AC-27 to AC-29 | Q-5 later; seeds question | postponed |

## Production plan after the deploy [confirmed]

Applied only after the user's explicit **"pode aplicar"**, on a preview shown to them; the steps are the user's, not the team's. This supersedes step 1 of #82's operational follow-up (user, 2026-11-19 ~14:20).

1. **Reverse the increase adjustment `01a1f139-adae-73ba-9b5c-e42512ba9f96`** (75.926,04 kg on Marco Filho) with this feature, with the negative confirmation: Marco Filho goes to −39.058,48 kg (AC-6).
2. **Register the correction transfer** Marco Antônio → Marco Filho, 75.926,04 kg, dated 2026-09-29 (#82; Marco Antônio's balance may need #82's confirmation).
3. **The farm's manual "Uso na Soja 2026/27" exits:** reverse them first, then register the field applications of the same products. Field applications never take the stock below zero, so while those exits stand, the applications would be refused for lack of stock.

Steps 1 and 2 are two separate operations; each is one movement, whole by itself.

## Answered questions

The user answered on 2026-11-19 ~14:20 ("ok nas recomendações", with changes; `docs/delivery/decisions.md`).

| # | Question | Decision |
|---|---|---|
| Q-1 | Who may reverse | `movement:create` or the owner, as today; integration keys keep today's access (rule 12) |
| Q-2 | Increase-adjustment reversal below zero | **Changed:** as #82 S1, a partner's balance may go negative on explicit confirmation, with the resulting balance shown; company stock never (rule 10, AC-5 to AC-7, AC-23); **reversed 2026-12-17 for manual grain movements, see #145** (company grain stock: on confirmation too) |
| Q-3 | "Active closing" | A closing in force (`closed`, not `reopened`), partial ones included, on the original's harvest of use or a line's harvest (rule 7, AC-12) |
| Q-3b | Cost of the reversal line | The original line cost (rule 4, AC-18) |
| Q-4 | Producer withdrawals | Included; `finance` undoes them as today (rule 11, AC-15) |
| Q-5 | The setting | Later, its own slice S4 |
| Q-6 | Setting's categories | `agrochemical` + `fertilizer`; seeds recorded as open for S4 |
| Q-7 | Copy `used_in_harvest_id`? | **Accepted with a precision:** not copied; each line's harvest **is** kept on the reversal (rules 2-3, AC-1, AC-4) |
| Q-8 | Closing/reversal race | Accepted and documented (rule 8) |
| Q-FE-1 | List or detail | Detail page only (AC-21) |
| Q-FE-2 | "Motivo" on finance reversals | No; manual reversals only (AC-26) |

## Notes for integration

- This worktree's base (a3b35297) predates the backlog rows #80-#83, so this branch does not edit `backlog.md`. At integration, the designated editor updates row #83: "'Estornar' on manual exits, losses and adjustments, linked to the original movement; harvest cost netted; a partner may go negative on confirmation (#82 S1); setting later (S4)", status "ready (S1, S2); S4 postponed", modules `inventory`, `finance`, `mcp`, `audit`, frontend, depends on #82, spec `features/manual-movement-reversal.md`. The stub `reverse-manual-adjustment.md` then points here.
- When S1 is built, the canonical rules move to `backend/crates/inventory/docs/transfers-and-reversals.md` ("Reversing a movement") and `stock-balances.md` (a reversal line's negative policy), owned by the backend slice per ADR 0032.
