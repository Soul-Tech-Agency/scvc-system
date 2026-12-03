# Correct a scale ticket

**Status:** built (AC-1 to AC-15); "Changed at the scale" (AC-16 to AC-20) specified, SA-24 open · **Modules:** `weighing` (and `inventory`, `finance` through the existing `revert` and `repost`) · **Company kinds:** `GrainMerchant`

Rules: [weighing, Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket), [TicketCorrection](../../../backend/crates/weighing/docs/corrections.md#ticketcorrection), [Import](../../../backend/crates/weighing/docs/scales-and-import.md#import), [Stock](../../../backend/crates/weighing/docs/stock.md#stock).

## Problem

The scale operator makes mistakes: picks producer code 15 instead of 87, types a tare by hand, forgets a plate. Until now a ticket was final, and a resend with other data was refused (since [stock-final-weight, slice 2](stock-final-weight.md#slice-2-the-scales-resend-updates-the-ticket) the resend updates it). The user decided: "Sim, pode corrigir um ticket depois de registrado", with a reason for every correction and a "Corrigido" mark on the ticket.

## User stories

- As a scale operator or office clerk with `ticket:update`, I want to correct a ticket's weights, times, plates, product, or participants, so that the stock and the producer's balance match what really happened.
- As an owner, I want every correction to carry a reason and the ticket to show it was corrected, so that I can check who changed a weight, when, and why.
- As an owner, I want a weight or producer correction on a ticket already in the stock to go through an explicit reversal, so that the stock is never changed silently.

## Acceptance criteria

Each points to [weighing, Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket) unless noted.

- **AC-1** Given a `Posted` ticket, when a user corrects its tractor plate with the reason "Placa digitada errada", then the ticket changes, the stock doesn't, and the ticket gets a correction with the user, the time, the reason, and the field `tractor_plate`.
- **AC-2** Given a correction without a reason, or with fewer than 3 characters, then 422 `invalid` on `reason`, and nothing changes.
- **AC-3** Given a ticket with at least one correction, then `get` returns its corrections and `list` returns `corrected: true`; the list filters by `corrected`. The screen shows the "Corrigido" mark (a task for `ux-ui-designer`).
- **AC-4** Given a `Posted` ticket, when a user corrects its gross weight, then 422 `ticket_in_stock` "Desfaça o lançamento do ticket no estoque antes de corrigir este campo.", and nothing changes.
- **AC-5** Given a `Reverted` ticket, when a user corrects its gross weight, then the ticket changes and stays `Reverted`; when the user then reposts it, the new movement has the new net weight ([Stock](../../../backend/crates/weighing/docs/stock.md#stock)).
- **AC-6** Given an `AwaitingLinks` ticket whose producer code was wrong, when a user picks the right producer alias of the same scale, already linked to a partner, and the product is linked, then the ticket becomes `Requested` in the same request.
- **AC-7** Given an alias of another scale, when a user picks it, then 404.
- **AC-8** Given a correction that breaks a rule of `register` (gross below tare, second weighing before the first, discounts above the net weight), then 422 `invalid` and nothing changes.
- **AC-9** Given a request that changes nothing, then 422 `ticket_unchanged`, and no correction is recorded.
- **AC-10** Given a corrected ticket, when the scale resends the ticket exactly as it first sent it, then it gets the corrected ticket, unchanged, without an error ([Import](../../../backend/crates/weighing/docs/scales-and-import.md#import)).
- **AC-11** (changed by [stock-final-weight, slice 2](stock-final-weight.md#slice-2-the-scales-resend-updates-the-ticket)) Given any ticket not removed, when the scale resends it with data that matches neither a version it sent nor the current ticket, then the ticket is updated with the entry "Corrigido pela balança", or 409 `ticket_in_stock` for a field that moves the stock while it is in the stock; 409 `ticket_conflict` stays for a removed ticket.
- **AC-12** Given an integration key with `ticket:update`, when it calls the correction, then 403.
- **AC-13** Given a removed ticket, then 404.
- **AC-14** Every correction records `weighing.ticket.update` with the whole ticket before and after; participants' names and plates are personal data.
- **AC-15** A ticket with a sale or a withdrawal in `finance`: after `revert`, `update`, and `repost`, `finance` cancels the old one and creates the new one from the new movement ([finance, Stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement)).

## Changed at the scale (user decisions 2026-12-03)

**Status:** specified (SA-24 open) · The user asked (2026-12-03) that a ticket changed at the scale (weight or producer) is detected as a deleted one is, through the same path when it is the same ([scale app, slice 3](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03)). Whether a change to a ticket already in the stock is applied by itself or reviewed was **not** decided: SA-24 in the scale app's open questions. Rule today: [Import](../../../backend/crates/weighing/docs/scales-and-import.md#import) ("A resend with other data updates the ticket").

- As an owner, I want a weight or producer fixed at the scale to reach the system even when the integration only reads new tickets, so that the stock matches the scale.
- As an owner, I want a change to a ticket that already has a sale, a note, or a withdrawal to wait for my decision, so that nothing financial is redone behind my back.

- **AC-16** Given the reconciliation ([scale app AC-58](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03)) finds a ticket whose data at the scale differ from the scale's last version received (`last_sent_fingerprint`), then it is sent as a resend with a new `event_id` and the existing import handles it ([Import](../../../backend/crates/weighing/docs/scales-and-import.md#import)).
- **AC-17** Given that change and a ticket not in the stock (`Skipped`, `AwaitingLinks`, `Rejected`, `Reverted`), or a change only to a field that doesn't move the stock, then it is applied as today: a correction "Corrigido pela balança", the "Corrigido" mark (unchanged rule).
- **AC-18** *(Pending SA-24.)* Given that change to a field that moves the stock (which fields: SA-24 i/ii) of a ticket `Requested`, `Posted`, or `ReversalRequested`, then today it is refused (409 `ticket_in_stock`) and the system shows nothing. Options for the user: (a) nothing linked (the list of [scale app AC-65](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03), SA-21): the system reverses, applies, and reposts by itself, history "Corrigido pela balança: estoque estornado e relançado automaticamente em {data e hora}."; linked: the review queue; (b) always the queue; (c) as today, plus a mark "Alterado na balança" on the ticket.
- **AC-19** *(Pending SA-24; texts proposed, pt-BR.)* Given a changed ticket in the queue, then the row shows the kind "Alterado na balança", each changed field with "antes" and "depois", and the linked items; the ticket screen says "Este ticket foi alterado na balança em {data e hora}: {campo} de {antes} para {depois}. Ele já está no estoque e tem lançamentos ligados; nada foi alterado no sistema." Actions (proposal): "Aplicar alteração" (`revert`, `update`, `repost`, with AC-15's consequences shown before) and "Manter como está no sistema".
- **AC-20** Given a change of producer to a code not linked to a partner, then after the update the ticket waits in `AwaitingLinks` as any ticket ([Stock](../../../backend/crates/weighing/docs/stock.md#stock)) (existing rule).

## Out of scope

- (Out of scope no more: the scale's resend updates the ticket, see stock-final-weight, slice 2.) The scale still has no correction route: it only resends.
- Creating aliases by hand: only the scale creates them.
- Changing a freight or a note already linked to the ticket: they keep their data.
- A one-click "correct and repost" for posted tickets: the frontend can chain `revert`, `update`, and `repost`, but the reversal must finish first. (For a change made at the scale, an automatic chain is option (a) of SA-24, not decided.)

## Decisions

- A reason is required, and corrected tickets show "Corrigido".
- `ticket:update` is enough for every field, weights included; nothing is owner only.
- A user may still correct by hand; a resend that changes the ticket updates it (stock-final-weight, slice 2).
