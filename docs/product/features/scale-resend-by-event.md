# Scale resend by event id

**Status:** specified; slice 1 ready once Q1 to Q4 are answered (recommendations in place) · **Modules:** `weighing` (import); no other module · **Company kinds:** `GrainMerchant` (as `weighing`) · **Backlog:** #45 (replaces the content rule of slice 2's resend) · Rules: [Import](../../backend/crates/weighing/docs/scales-and-import.md#import), [Correcting a ticket](../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket), [weighing, Pending](../../backend/crates/weighing/CLAUDE.md#pending-do-not-implement-until-defined); slice 2 of [stock-final-weight](stock-final-weight.md)

## Problem

Slice 2 of #45 tells a repeat from a change by the content: a resend equal to the first or the last version the scale sent, or to the ticket now, changes nothing. The user didn't approve it (2026-10-26): they want idempotency by the scale's event id, not by the content. The scale automation can send a unique `event_id` on every send (user, 2026-10-27), so the system knows a retry of the same send from a new send.

## Decisions (user, `docs/delivery/decisions.md`)

| Topic | Decision | Date |
|---|---|---|
| Idempotency | by the scale's `event_id`, not by the content | 2026-10-26 |
| The event id | the automation sends a unique `event_id` on every send | 2026-10-27 |
| A repeated event | never writes twice | 2026-10-27 |
| A new event with changed data | updates the ticket as the resend does today: "Corrigido pela balança", `ticket_in_stock` for stock fields, neutral fields always, the scale wins over a hand correction, `third_party` alike | 2026-10-25, kept 2026-10-27 |

## User stories

- As the scale automation, I want to retry a send that timed out without the ticket being written twice, so that a weak connection never duplicates a correction or an audit record.
- As a scale clerk, I want every new send of a ticket I fixed at the scale to reach the system, so that I don't fix it twice.
- As an owner, I want a ticket I corrected by hand to stay corrected when the scale only repeats what it already sent, so that the scale doesn't undo my work.

## Acceptance criteria

Rules: [Import](../../backend/crates/weighing/docs/scales-and-import.md#import). The behaviors that depend on Q1 to Q4 follow the recommendation; they change if the user answers otherwise.

- **AC-1** Given ticket 250 of scale A sent with `event_id` `"e-1"`, when the automation sends the same request again with `"e-1"`, then it answers 200 with the ticket as it is now, and nothing is written: no correction, no audit record, no stock request, no event.
- **AC-2** Given `"e-1"` created ticket 250, and a user then corrected its plate by hand, when `"e-1"` arrives again, then it answers 200 with the corrected ticket, unchanged.
- **AC-3** Given ticket 250 received with `"e-1"`, when the scale sends `"e-2"` with another discount weight and the ticket isn't in the stock, then it answers 200 with the updated ticket, marked "Corrigido pela balança" with the changed fields, as slice 2's AC-15 and AC-21 ([stock-final-weight](stock-final-weight.md)).
- **AC-4** Given ticket 250 `Posted`, when `"e-2"` changes its gross weight, then 409 `ticket_in_stock` and nothing changes; `"e-2"` isn't kept as received, so after a user reverts the ticket the same `"e-2"` updates it (slice 2's AC-17).
- **AC-5** Given `"e-2"` answered 422 `invalid` (a discount above the net weight), then nothing changes and `"e-2"` isn't kept as received; a corrected send with `"e-2"` or a new id is applied.
- **AC-6** Given two requests with `"e-3"` arrive at the same time, then only one is applied; the other answers 200 as a repeat (AC-1).
- **AC-7** (Q2) Given `"e-1"` was received for ticket 250, when a request with `"e-1"` carries other data (another weight or another `external_id`), then 409 `event_id_reused` ("Este evento da balança já foi recebido com outros dados.") and nothing changes.
- **AC-8** (Q3) Given a user corrected ticket 250 by hand after the scale's last send `"e-2"`, when the scale sends `"e-4"` with exactly the data of `"e-2"`, then it answers 200 with the corrected ticket, unchanged (the scale only repeated its last version); when `"e-4"` differs from `"e-2"`, the scale's data wins and the hand correction stays in the history (slice 2's AC-22). A send equal to the scale's first version but not its last one is applied (the operator went back at the scale).
- **AC-9** (Q1) Given a request without `event_id`, then the import works as slice 2 does today (the content rule); the same `event_id` is unique per scale, and the same id on two scales are two events.
- **AC-10** (Q4) Given `event_id` blank, with a control character, or above 200 characters, then 422 `invalid` on `event_id`.
- **AC-11** Given a removed ticket, then any send, repeated or new, answers 409 `ticket_conflict` as today; purging the ticket frees its `external_id` and its event ids.
- **AC-12** Given an integration key without `ticket:create`, then 403; another company's scale or event ids are never seen (404 `not_found` for the scale, as today).
- **AC-13** Given the release, then no ticket, correction, or fingerprint stored before changes; the event ids are new, additive storage ([production data](../../backend/docs/production-data.md)).
- **AC-14** Given the data export, then its ticket files stay as today; the event ids are not added (proposal: they are technical, like the fingerprints).

## Out of scope

- An automatic undo, update, and repost of a ticket in the stock (still a later idea).
- Changing the scale automation itself: the team gives its maintainer the new field and the answers.
- Expiring old event ids.

## Open questions

1. **A send without `event_id`.** (a) optional: without it, slice 2's content rule holds, so automations not yet updated keep working [recommended]; (b) required at release: 422 on `event_id`, every automation must be updated before the release; (c) required per scale, switched on by the owner when its automation is updated. Trade-off: (a) keeps two rules alive until every scale sends the id; (b) is one rule but stops tickets from any scale not updated.
2. **The same `event_id` with other data.** (a) 409 `event_id_reused`, nothing changes [recommended: an automation bug shows up instead of hiding a change]; (b) answer 200 as a repeat and ignore the new data.
3. **"Changed data" compared with what, on a new event.** (a) with the last version the scale sent: a new event repeating it changes nothing, so a hand correction survives a scale that resends unchanged (an operator pressing "reenviar", an automation reinstalled) [recommended]; (b) with the ticket now: any new event that differs from the ticket overwrites a hand correction; (c) slice 2 as is (first, last, or now). Trade-off: (a) and (c) protect hand corrections, (a) also lets the operator go back to the first version; (b) is the simplest but a resend undoes corrections.
4. **The `event_id`'s format.** (a) any text up to 200 characters, trimmed, no control characters, as the other scale codes [recommended]; (b) a UUID only.

## Notes for the team

- Keep, per scale, the event ids applied (201, or 200 updated or unchanged), with the ticket they reached; a refused send (409, 422) keeps nothing.
- The audit record of an update by a new event can carry its `event_id`, so a support case finds which send changed a ticket.
- The automation's maintainer must reuse the same `event_id` on every retry of one send, and make a new one only for a new send.
