# Correct a scale ticket

**Status:** built (AC-1 to AC-15); "Changed at the scale" (AC-16 to AC-30) specified, all decided 2026-12-03 · **Modules:** `weighing` (and `inventory`, `finance` through the existing `revert` and `repost`) · **Company kinds:** `GrainMerchant`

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

**Status:** specified (SA-24 decided 2026-12-03 ~10:50; SA-32 decided later that day, AC-25 to AC-30; the 17 consolidated answers written; SA-42, SA-43, and scale app SA-44 open) · The user asked (2026-12-03) that a ticket changed at the scale (weight or producer) is detected as a deleted one is, through the same path ([scale app, slice 3](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03)); the design [ADR 0008 Delta 1 §4](../../adr/0008-ticket-removed-at-scale.md#4-changed-tickets-the-same-path) was approved ~10:50 with adjustment 2: a weight change with nothing linked is redone automatically, a producer change always goes to review. Rule today: [Import](../../../backend/crates/weighing/docs/scales-and-import.md#import) ("A resend with other data updates the ticket").

- As an owner, I want a weight or producer fixed at the scale to reach the system even when the integration only reads new tickets, so that the stock matches the scale.
- As an owner, I want a change to a ticket that already has a sale, a note, or a withdrawal to wait for my decision, so that nothing financial is redone behind my back.

- **AC-16** Given the reconciliation ([scale app AC-58](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03)) finds a ticket whose data at the scale differ from the scale's last version received (`last_sent_fingerprint`), then it is sent as a resend with a new `event_id` and the existing import handles it ([Import](../../../backend/crates/weighing/docs/scales-and-import.md#import)).
- **AC-17** Given that change and a ticket not in the stock (`Skipped`, `AwaitingLinks`, `Rejected`, `Reverted`), or a change only to a field that doesn't move the stock, then it is applied as today: a correction "Corrigido pela balança", the "Corrigido" mark (unchanged rule).
- **AC-18** *(SA-24 decided 2026-12-03 ~10:50, adjustment 2.)* Given that change on a ticket `Requested`, `Posted`, or `ReversalRequested` (the import still answers 409 `ticket_in_stock` to the app; the system now records the change), then:
  - a **weight** change with nothing linked ([scale app AC-65](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03)) and the gates of scale app AC-75 to AC-77 passing (the scale's automatic switch on since before it, not the first load, under the daily cap) is **redone automatically**: the stock is reversed, the scale's version applied as "Corrigido pela balança", and the ticket reposted, history "Corrigido pela balança: estoque estornado e relançado automaticamente em {data e hora}.";
  - a weight change with a link, or with a gate failing, goes to review;
  - a **producer** change **always** goes to review, linked or not;
  - discounts, product, safra, direction, times, and the customer: AC-26 (decided later on 2026-12-03);
  - driver, carrier, and plates never: AC-21.
- **AC-19** *(Changed by the user 2026-12-29: both tabs have "Aceitar" and "Manter como está", a change asks for a reason too, and the history shows who, when and why. The labels below are the old ones.)* *(One review screen, decided ~10:50; actions decided 2026-12-03 (answer 9, F1 (b)); texts approved with the designer's screens 2026-12-03.)* Given a changed ticket in review (tab "Alterações" of "Balança: para revisar"), then the item (badge "Alteração para revisar"; "Alterado na balança em {data hora} · detectado em {data hora}") shows "O que mudou", one line per field with "antes" and "depois" (e.g. "Umidade: 18% (1.020,5 kg) → 16,5% (935,2 kg)"; driver, carrier, and plates are not listed, they were already applied), and "Por que está aqui" with the reasons and the linked items. Reason texts (approved 2026-12-03, `scale-review.md`): "Tem lançamentos ligados:", "Troca de produtor.", "Troca de produto.", "Troca de cliente.", "Troca de sentido (entrada ou saída).", "O tipo da pesagem mudou (avulsa ↔ com produtor).", "Troca de safra.", "A nova data cai em outra safra.", "A safra do lançamento não está registrada.", "Estorno automático desligado nesta balança.", "Limite diário de estornos automáticos atingido.", "Taxa de secagem e limpeza já cobrada." On the ticket, the badge "Alteração para revisar" and the history (AC-28). Actions:
  - "Aplicar alteração" ("Aplicar a alteração da balança no ticket {código}?", with the changed lines, "O sistema aplica a versão da balança e relança o ticket no estoque.", AC-15's consequences and the NF-e warning; no reason): the ticket is reverted, and then the **server** applies the stored changes of the review item as "Corrigido pela balança" and reposts the ticket with its pinned safra (ADR 0008 §R11); no person reposts it.
  - "Manter versão do sistema" ("O ticket continua como está. A versão da balança deixa de ser enviada. Se a balança mudar o ticket de novo, ele volta para esta lista."; no reason): that version of the scale is no longer retried; a later different change opens a new item.
  - "Corrigir ticket": first runs "Manter versão do sistema" (no reason: a reason belongs to deletions), then opens the ticket's correction (F1 (b), as [scale app AC-66](scale-app.md#ticket-deleted-at-the-scale-slice-3-revised-user-decisions-2026-12-03)); dialog "Manter a versão do sistema do ticket {código} e corrigi-lo?", confirm "Manter e corrigir".
- **AC-20** Given a change of producer to a code not linked to a partner, then after the update the ticket waits in `AwaitingLinks` as any ticket ([Stock](../../../backend/crates/weighing/docs/stock.md#stock)) (existing rule).

### Driver and plates (user decisions 2026-12-03, second request)

The user decided: a change of driver or plate does not touch the stock; it only updates the ticket, with no reversal, repost, or review, even with an NF-e or a contract linked. The review rule for changes at the scale applies only to weight, producer, product, and safra (discounts: SA-32). Rules: [Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket) (driver and plates were already fields that don't move the stock). Where the driver comes from: [scale app, slice 4](scale-app.md#transport-data-slice-4-user-decisions-2026-12-03).

- As an office clerk, I want a driver or a plate fixed at the scale to show on the ticket at once, whatever is linked to it, so that I don't review what doesn't change the stock.

- **AC-21** *(Decided; the carrier added later on 2026-12-03.)* Given a ticket in any stock status, with or without linked items (NF-e, contract, fixation, title, withdrawal, freight), when the scale's resend changes only the driver, the carrier, or a plate (`tractor_plate`, `trailer_plates`), then the ticket is updated as "Corrigido pela balança", and nothing else happens: no reversal, no repost, no review item, no warning, not counted in the daily cap. The history follows AC-28's format: the header "Alterado na balança em {data e hora}" and one line per field "{campo}: {antes} → {depois}" (e.g. "Motorista: Motorista Exemplo → Outro Motorista Exemplo", "Placa do cavalo: ABC1D23 → ABC1D24"), with no reason line and no outcome line (approved 2026-12-03, `ticket-scale-status.md` §4). The fill-in of AC-82 reads "Transporte completado pela balança em {data hora}" (e.g. "Motorista: vazio → Motorista Exemplo").
- **AC-22** *(Decided.)* Given a person corrects the driver or a plate, then the same holds (AC-1: a reason is required, the stock doesn't change), whatever is linked.
- **AC-23** *(Decided 2026-12-03, answer 17.)* Given one resend that changes the driver or a plate **and** a field of AC-18 (e.g. the weight), then the driver and plates are applied at once, and the other field follows AC-18 (automatic or review); a review decision never undoes the transport fields already applied.
- **AC-24** Given an NF-e already issued for the ticket's sale, then a later plate change does not change the note (today the plates are not on the note; once #104 is built they go on it with their UF, as typed at the issue, so an issued note keeps the plates it had: [fiscal, Issuing a note for a sale](../../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale), N-104 (a)); a freight keeps its data (Out of scope below).

### Every change at the scale (user decisions 2026-12-03, later; `docs/delivery/decisions.md`)

The user decided that every change made at the scale reaches the ticket: product, discounts (moisture, impurity, others), weights, plate, driver, carrier. This settles SA-32.

- As an owner, I want every change made at the scale to reach the ticket, each recorded with before and after, so that the system and the scale never silently differ.

- **AC-25** *(Decided.)* Given the scale changes a ticket's product, discounts (moisture, impurity, or another), gross or tare weight, plate, driver, or carrier, then the change reaches the ticket, by the path of AC-26, whatever the ticket's age (scale app AC-58).
- **AC-26** *(Decided.)* Given such a change on a ticket in the stock (`Requested`, `Posted`, `ReversalRequested`; a ticket not in the stock follows AC-17), then:

  | Field changed | What happens |
  |---|---|
  | driver, carrier, plate | update only, in any status and with any link: no reversal, no repost, no review (AC-21) |
  | gross or tare weight; a discount (moisture, impurity, others) | nothing linked (scale app AC-65) and the gates of scale app AC-75 to AC-77 passing: the stock is reversed, the change applied, and the ticket reposted automatically; linked, or a gate failing: review |
  | producer, product, safra | always review |
  | the buyer (`Customer` participant) | always review (answer 1) |
  | entrada ↔ saída (`direction`) | always review (answer 3) |
  | pesagem avulsa ↔ com produtor (`third_party`) | always review, reason "O tipo da pesagem mudou (avulsa ↔ com produtor)." (2026-12-03) |
  | a weighing date or time | applied automatically while the ticket stays in the same safra (as the weight, with its gates); review when the new date falls in another safra or in a closed month (answer 4; "closed month" = a closed fiscal or accounting period, once such a closing exists; until then only another safra sends it to review: SA-44 (a)) |

  One resend changing several groups: each field follows its row; when one field needs review, the stock-moving fields wait together in that review item, and the transport fields are applied at once (AC-23).
- **AC-27** *(Decided 2026-12-03, SA-42 (a).)* Given only a discount's measured value (e.g. moisture 18,0 → 16,5) or percentage changes and its kilograms don't, then the stock doesn't move: the change is applied without a reversal (as the import does today), and AC-29 applies to the fee; if the fee changes and a title with it is already issued, AC-30 applies (review).
- **AC-28** *(Decided; texts approved 2026-12-03, `ticket-scale-status.md` §4.)* Given any change applied or reviewed, then the ticket's "Histórico" (which replaces the "Correções" table) shows, per field, before, after, the date and time, and the origin: header "Alterado na balança em {data hora}" (or "Corrigido por {nome} em {data hora}" with "Motivo: {motivo digitado}" for a person's correction; "Motivo: Corrigido pela balança" for a scale change applied), and one line per field "{campo}: {antes} → {depois}" (e.g. "Peso bruto: 34.300 kg → 34.180 kg", "Umidade: 18% (1.020,5 kg) → 16,5% (935,2 kg)", "Motorista: Motorista Exemplo → Outro Motorista Exemplo"); then the outcome: "Estoque estornado e relançado automaticamente.", "Enviado para revisão: {motivo}.", "Aplicado na revisão por {nome}.", or "Mantida a versão do sistema por {nome}.". Personal data (names, plates) stay out of logs and messages.
- **AC-29** *(Tie to the fee table, #98; PO proposal on how the fee is recomputed, consistent with #98's "never retroactive"; the link rule is AC-30.)* Given an entrada whose moisture or impurity (measured value or discount) changes, then its drying and cleaning fee, which #98 locks at receipt from the safra's fee table by moisture and impurity range, is recomputed from the **same table version** that was in effect at the receipt (never a newer one: #98 is never retroactive); a per-ticket override of the rate (#98, with permission and reason) stays and is not recomputed. History: "Taxa de secagem e limpeza: R$ {antes}/sc → R$ {depois}/sc." A change that moves no range keeps the rate.
- **AC-30** *(Decided 2026-12-03, SA-43 (a).)* Given the fee of that entrada was already charged in a withdrawal's title (#98 charges it at the withdrawal that consumes the receipt), issued or settled, then it counts as linked: the change goes to review with the reason "Taxa de secagem e limpeza já cobrada." and the chip "Título da taxa" (approved 2026-12-03, `scale-review.md`), and the person decides whether to adjust the title; nothing changes in the title by itself. The part of the receipt's grain not yet withdrawn takes the new rate (AC-29).

## Out of scope

- (Out of scope no more: the scale's resend updates the ticket, see stock-final-weight, slice 2.) The scale still has no correction route: it only resends.
- Creating aliases by hand: only the scale creates them.
- Changing a freight or a note already linked to the ticket: they keep their data.
- A one-click "correct and repost" for posted tickets: the frontend can chain `revert`, `update`, and `repost`, but the reversal must finish first. (For a weight change made at the scale with nothing linked, the system now chains them by itself: AC-18.)

## Open questions (2026-12-03; numbered with the scale app's)

- **SA-41. (Closed 2026-12-03, answers 1, 3, 4: customer and direction always review; date or time automatic in the same safra, review in another safra or a closed month. AC-26.)** Direction, the second weighing's time, and the customer changed at the scale (they move the stock today, [corrections](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket), and the user did not list them). (a) Like the weight; (b) always review. **Recommendation:** direction and customer (b), as they change who owns or buys; the time (a), it changes only the movement's date (and the safra by date, which then goes to review as a safra change).
- **SA-42. (Closed 2026-12-03, user: option a; a fee change with a title already issued follows SA-43. AC-27.)** A discount's measured value or percentage alone (AC-27). (a) Applied without reversal, the stock doesn't move; (b) treated as a discount change (automatic or review). **Recommendation:** (a); only the fee may change (AC-29).
- **SA-43. (Closed 2026-12-03, user: option a. AC-30.)** The fee and links (AC-29, AC-30). (a) A fee already charged in a withdrawal's title (issued, settled or not) counts as linked: the change goes to review, and the person decides whether to adjust the title; (b) only a settled title counts; an issued, unsettled one is recalculated; (c) never linked: the new rate applies only to withdrawals not yet charged. **Recommendation:** (a): a charged fee is a financial title, the same rule as the rest; and (c) for the part of the receipt not yet withdrawn, which takes the new rate.

## Decisions

- A reason is required, and corrected tickets show "Corrigido".
- `ticket:update` is enough for every field, weights included; nothing is owner only.
- A user may still correct by hand; a resend that changes the ticket updates it (stock-final-weight, slice 2).
