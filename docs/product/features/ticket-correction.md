# Correct a scale ticket

**Status:** built (AC-1 to AC-15); "Changed at the scale" (AC-16 to AC-24) specified: SA-24 decided 2026-12-03, driver and plates decided 2026-12-03; SA-22, SA-32, SA-37 open · **Modules:** `weighing` (and `inventory`, `finance` through the existing `revert` and `repost`) · **Company kinds:** `GrainMerchant`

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

**Status:** specified (SA-24 decided 2026-12-03 ~10:50; SA-22, SA-32 open) · The user asked (2026-12-03) that a ticket changed at the scale (weight or producer) is detected as a deleted one is, through the same path ([scale app, slice 3](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03)); the design [ADR 0008 Delta 1 §4](../../adr/0008-ticket-removed-at-scale.md#4-changed-tickets-the-same-path) was approved ~10:50 with adjustment 2: a weight change with nothing linked is redone automatically, a producer change always goes to review. Rule today: [Import](../../../backend/crates/weighing/docs/scales-and-import.md#import) ("A resend with other data updates the ticket").

- As an owner, I want a weight or producer fixed at the scale to reach the system even when the integration only reads new tickets, so that the stock matches the scale.
- As an owner, I want a change to a ticket that already has a sale, a note, or a withdrawal to wait for my decision, so that nothing financial is redone behind my back.

- **AC-16** Given the reconciliation ([scale app AC-58](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03)) finds a ticket whose data at the scale differ from the scale's last version received (`last_sent_fingerprint`), then it is sent as a resend with a new `event_id` and the existing import handles it ([Import](../../../backend/crates/weighing/docs/scales-and-import.md#import)).
- **AC-17** Given that change and a ticket not in the stock (`Skipped`, `AwaitingLinks`, `Rejected`, `Reverted`), or a change only to a field that doesn't move the stock, then it is applied as today: a correction "Corrigido pela balança", the "Corrigido" mark (unchanged rule).
- **AC-18** *(SA-24 decided 2026-12-03 ~10:50, adjustment 2.)* Given that change on a ticket `Requested`, `Posted`, or `ReversalRequested` (the import still answers 409 `ticket_in_stock` to the app; the system now records the change), then:
  - a **weight** change with nothing linked ([scale app AC-65](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03)) and the gates of scale app AC-75 to AC-77 passing (the scale's automatic switch on since before it, not the first load, under the daily cap) is **redone automatically**: the stock is reversed, the scale's version applied as "Corrigido pela balança", and the ticket reposted, history "Corrigido pela balança: estoque estornado e relançado automaticamente em {data e hora}.";
  - a weight change with a link, or with a gate failing, goes to review;
  - a **producer** change **always** goes to review, linked or not;
  - *(PROPOSAL PO until SA-32.)* product, safra, discounts, direction, and times go to review;
  - driver and plates never: AC-21.
- **AC-19** *(One review screen, decided ~10:50; texts and actions proposed, SA-22.)* Given a changed ticket in review (tab "Alterações" of "Balança: para revisar"), then the row shows each changed field with "antes" and "depois", the reason ("Tem lançamentos ligados", "Troca de produtor", "Estorno automático desligado nesta balança", "Limite diário de estornos automáticos atingido"), and the linked items; the ticket screen says "Este ticket foi alterado na balança em {data e hora}: {campo} de {antes} para {depois}. Ele já está no estoque; nada foi alterado no sistema. Revise em Balança: para revisar." Actions (design proposal): "Aplicar alteração" (`revert`; the scale's version is then applied, and a person reposts; AC-15's consequences shown before) and "Manter versão do sistema" (that version of the scale is no longer retried; a later different change opens a new item).
- **AC-20** Given a change of producer to a code not linked to a partner, then after the update the ticket waits in `AwaitingLinks` as any ticket ([Stock](../../../backend/crates/weighing/docs/stock.md#stock)) (existing rule).

### Driver and plates (user decisions 2026-12-03, second request)

The user decided: a change of driver or plate does not touch the stock; it only updates the ticket, with no reversal, repost, or review, even with an NF-e or a contract linked. The review rule for changes at the scale applies only to weight, producer, product, and safra (discounts: SA-32). Rules: [Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket) (driver and plates were already fields that don't move the stock). Where the driver comes from: [scale app, slice 4](scale-app.md#transport-data-slice-4-user-decisions-2026-12-03).

- As an office clerk, I want a driver or a plate fixed at the scale to show on the ticket at once, whatever is linked to it, so that I don't review what doesn't change the stock.

- **AC-21** *(Decided.)* Given a ticket in any stock status, with or without linked items (NF-e, contract, fixation, title, withdrawal, freight), when the scale's resend changes only the driver or a plate (`tractor_plate`, `trailer_plates`), then the ticket is updated as "Corrigido pela balança", and nothing else happens: no reversal, no repost, no review item, no warning, not counted in the daily cap. The history line: "Motorista alterado pela balança: {antes} → {depois}." / "Placa alterada pela balança: {antes} → {depois}."
- **AC-22** *(Decided.)* Given a person corrects the driver or a plate, then the same holds (AC-1: a reason is required, the stock doesn't change), whatever is linked.
- **AC-23** *(PROPOSAL PO, SA-37.)* Given one resend that changes the driver or a plate **and** a field of AC-18 (e.g. the weight), then the driver and plates are applied at once, and the other field follows AC-18 (automatic or review); a review decision never undoes the transport fields already applied.
- **AC-24** Given an NF-e already issued for the ticket's sale, then a later plate change does not change the note (today the plates are not on the note, [fiscal pending](../../../backend/crates/fiscal/docs/pending.md), item 4); a freight keeps its data (Out of scope below).

## Out of scope

- (Out of scope no more: the scale's resend updates the ticket, see stock-final-weight, slice 2.) The scale still has no correction route: it only resends.
- Creating aliases by hand: only the scale creates them.
- Changing a freight or a note already linked to the ticket: they keep their data.
- A one-click "correct and repost" for posted tickets: the frontend can chain `revert`, `update`, and `repost`, but the reversal must finish first. (For a weight change made at the scale with nothing linked, the system now chains them by itself: AC-18.)

## Decisions

- A reason is required, and corrected tickets show "Corrigido".
- `ticket:update` is enough for every field, weights included; nothing is owner only.
- A user may still correct by hand; a resend that changes the ticket updates it (stock-final-weight, slice 2).
