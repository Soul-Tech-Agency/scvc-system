# "Estornar" on a manual adjustment, linked to the original movement

**Status:** **idea** (stub; not specified). Opened on 2026-11-19 at the user's request. The ACs, slices and questions come when the item is picked up.
**Backlog:** #83 (number proposed; the Maestro confirms).
**Origin:** the #82 decision of 2026-11-19 ~02:15 ([negative-manual-movements](negative-manual-movements.md), Q-3; `docs/delivery/decisions.md`).
**Modules (expected):** `inventory`, frontend, `mcp` (the assistant's preview), `audit`.

## The user's words [confirmed]

> "Estornar" works on manual adjustments, linked to the original movement.

(Recorded by the Maestro in `docs/delivery/decisions.md`, 2026-11-19 ~02:15, as the change to #82 Q-3.)

## Why

- Today `POST /movements/{id}/reverse` ("Estornar") takes only `Purchase` and `Sale` transfers and input-purchase entries ([transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md)).
- A wrong adjustment is undone by hand with an adjustment the other way. Its link to the original lives only in the free text of the reason (#82 AC-10).
- The user wants the undo to be a real reversal, tied to the movement it undoes.

## Known constraints (from existing rules, to respect when specifying)

- **The ledger stays append-only.** A reversal is a new movement (`Reversal`, origin `Reversal(movement_id)`) and never edits the original.
- **A movement is reversed at most once.**
- **The balance rules of #72 and #82 apply to the reversal's lines.** Reversing an increase takes from the balance:
  - the company's own stock is never negative (**reversed 2026-12-17 for manual grain movements, see #145** ([company-negative-grain-balance](company-negative-grain-balance.md)): the company's own grain stock may, on confirmation);
  - a partner may go below zero only on confirmation, if the user wants that here (to ask).

## Open points to settle when specified (no answers yet)

- Does it cover **manual adjustments only**, or also manual `Correction` transfers, losses and manual exits?
- What does the original movement show once reversed ("Estornado por …"), and the reversal ("Estorno de …")?
- Can the assistant reverse too, through preview and confirmation?
- Is there a time or harvest limit, for example after the harvest closing?
