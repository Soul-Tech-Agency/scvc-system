# weighing: tickets deleted at the scale

What is built (slices B1, B2 and B3 of ADR 0008 Delta 1 and Revisions 1 to 4, `docs/adr/0008-ticket-removed-at-scale.md` at the repository root). The decisions behind it are in `docs/scales-and-import.md`, Tickets deleted at the scale. Spec: `docs/product/features/scale-app.md`, AC-58 to AC-90, and `docs/product/features/ticket-correction.md`, AC-16 to AC-30.

Not built yet: the external-ids route for the app's reconciliation (B4); the retry of an old inbound ticket refused with `insufficient_stock` once its redo is posted (ADR 0008 §R4); the drying/cleaning fee links of #98. **The automatic reversal ended** (user, 2026-12-29: "não quero mais que exista"): nothing deleted or changed at the scale is reversed, applied, reposted, paired or suggested as a pair without a person, whatever a scale's stored setting says. See Automatic reversal (ended).

A manual ticket (#132; see `docs/manual-tickets.md`, which lists how the manual scale is kept out) has no scale and stays out of everything here: no presence report, no episode, no daily cap or average, no reconciliation, and it is never the redo ticket of a ticket deleted at the scale, for now.

## The presence report

`PUT /scales/{scale_id}/tickets/{external_id}/presence` (`ReportScalePresenceUseCase`), owner or `ticket:create` (the scale automation's key); a person who isn't an owner also needs `manual_ticket:manage`, as in `POST /tickets`, because "returned" lets a held ticket enter the stock and "deleted" keeps one out. Body `{ present, observed_at, removed_at_scale_at?, backlog?, source? }`, answered `204`.

- Path, isolation, body, clock and floor checks, ordering by `observed_at` (ties ignored), the 5 episodes per ticket in 24 hours (429 `scale_removal_limit`) and one transaction per report: as ADR 0008 (the route and "What a report does"). The report never touches the ticket's data or stock. It bumps the ticket's `version` only when it opens an episode (the episode then holds the ticket, so a copy read before it, by a job, a correction, a repost or a remove, is refused as a conflict); moving the mark or closing an episode bumps nothing.
- `source` (`log`, `absence`, `reconciliation`, optional): `reconciliation` gives the episode the origin `reconciliation`; anything else `app_report`. Another value is 422 `invalid` on `source`.
- `present: false` with no episode not returned opens one, always `in_review`, with the review reasons below:
  - `auto_off`: always (`Scale::review_gates` ignores the stored setting);
  - `backlog` (first load, AC-76): the report arrived in the 24 hours after the scale's first accepted report (`presence_first_accepted_at`, set once by that report); or the app marked it `backlog: true`.
- `present: true` closes the episode not returned (`returned`), except one whose stock `System` had reversed (before the automatic reversal ended) and no person has decided since: it stays in, or goes to, `in_review` with `returned` in its history and its links read again, and the ticket stays `reverted`. A person then chooses "Manter no sistema" and reposts it, or "Estornar". Reports of the same return after that only move the mark. A new `present: false` after that return is one more `detected` in the same episode's history (record `weighing.ticket.scale_removal_detected`, no new message), so the latest of `returned` and `detected` says whether the ticket is at the scale; a later return is recorded again. When the stock had refused the system's reversal, a person's later reversal is that person's: it opens no review. A reversal by a person is never reposted: the ticket stays `reverted` for a person (AC-72).
- The rate limit of 60 reports a minute per key is `app`'s (`app/docs/middleware.md`).

## The episode

`ScaleRemoval`, a child of the ticket (`weighing.ticket_scale_removals`); at most one per ticket is not `returned`.

| Status | Means | Holds the ticket |
|---|---|---|
| `open` | waiting for the resolver | yes |
| `in_review` | "Excluído na balança · para revisar" | yes |
| `reverting` | a person asked the reversal; waiting for `inventory` | yes |
| `excluded` | "Excluído na balança": reversed, or nothing to reverse | yes |
| `kept` | "Mantido no sistema" | no |
| `returned` | back at the scale | no |

`outcome`: `pending`, `reversed_in_review`, `not_in_stock`, `already_reversed`, `kept`, `returned` (and B2's `reversed_by_system`, `returned_reposted`). Each change appends to the episode's history (`weighing.ticket_scale_removal_events`): `detected`, `to_review`, `reversal_requested`, `reversed`, `excluded`, `kept`, `returned`, `reason_set`, `reason_changed`, with the actor (`user`, `system`, `integration`) and, for a reason, the reason before and after (AC-90).

**A ticket held by its episode** (`open`, `in_review`, `reverting`, `excluded`) never enters the stock (AC-63): the stock job, the rollout reposts and the alerts skip it, `repost` and the plain `revert` (`POST /tickets/{id}/revert`; the reversal goes through the review's "Estornar") answer 422 `ticket_removed_at_scale`, and a correction (`PATCH /tickets/{id}`) answers the same 422 (user decision F1 (b), 2026-12-03: "Corrigir ticket" first keeps the ticket, with its reason, then corrects it). A scale resend (`POST /tickets`) never asks the stock: one that moves the stock is held when the ticket was ever posted (see Detection), else applied.

## Automatic reversal (ended)

Built in B2 and ended by the user on 2026-12-29. The columns, records, events and templates stay and are still read; no stored row was changed. What is left:

**The switch.** `PUT /scales/{id}/auto-reversal` `{ enabled }`, owner only (a member or an integration key gets 403): `true` answers 422 `auto_reversal_ended`; `false` clears `auto_resolve_since` and `auto_resolve_enabled_by_user_id`, and writes nothing when already off. Audit `weighing.scale.auto_reversal_set`. Every scale answer still carries `auto_reversal: { enabled, since, enabled_by_user_id, enabled_by_name, daily_cap, used_last_24h }` from what is stored; `Scale::auto_reversal_covers` is always false, so the daily cap is never reached.

**The resolver** (`ResolveScaleRemovalsUseCase`, `System`, every minute: `resolve_scale_removals(pool, links, request_id)`, scheduled by `app`) only reads the links and sends to review. In pages of 100 by `(detected_at, episode id)`, at most 10 pages a run. A run starts after the last ticket the one before it tried, however that one ended (`ScaleChangesCursor`, kept in memory by the job), and from the oldest again once the end is reached or `app` restarts. Each ticket is saved alone with its `version` check; a conflict, or a failing link read, leaves it for its next turn (never read as "no links"):

| Episode | Becomes |
|---|---|
| `in_review`, links not read yet (`links_checked_at` null) | the same, with its links and the reason `linked` when there is any; record `scale_removal_links_checked`, no message |
| `open` (left by an older version), stock not in flight, in the stock or out of it | `in_review`, `auto_off`, and `linked` with the links when there is any |
| `excluded` by an automatic reversal and not read since (`reversed_by_system`; older version) | `in_review`, outcome `pending`, the stock still reversed and `reversed_at` kept; `linked_after_reversal` with the links, else `auto_off` |

**Steps under way when the version changed.** Nothing is lost or half done: an `open` one goes to review in the next minute; a `reverting` one waits for the stock's answer, then `TicketStockReversed` takes it through `excluded` to review in the next minute, and `TicketStockReversalRejected` to review at once; one `returned` while `reverting` reopens in review when the stock answers. An episode already finished (reversed by the system, links read) stays as it is.

**Links shown to the reviewer** (user, 2026-12-29, BAL-36): every record `TicketLinkDirectory` returns (see `docs/integration.md`), kept on the episode as a snapshot (`links`), with when it was read (`links_checked_at`, null while it was not: an empty `links` then means "not read yet", not "nothing linked"). **The producer's purchases are not checked**: `finance` does not tie a purchase to a ticket, so no `purchase` link is ever returned. An incoming ticket whose grain was consumed is caught by `inventory`'s refusal (`insufficient_stock`).

**Messages** (R10 item 10, AC-67). The events are published through the outbox with the change:
- `TicketScaleRemovalToReview` each time an episode goes to `in_review` (detection, resolver, refused reversal, return after an automatic reversal), at most once per ticket in 24 hours (`notified_at` on the episode), for the scale's responsible; with `kind: change` when a change episode goes to `in_review` (at detection, by the resolver, or when the stock refuses its reversal), under the same limit, counted with the deletions (`weighing.ticket_scale_changes.notified_at`);
- `ScaleAutoReversalCapReached`: no longer published (the cap is never reached);
- `ScaleAutoReversalsSummarized` by the daily job (`summarize_scale_auto_reversals`, still scheduled by `app`): only for a reversal that was under way when the version changed. `notification` records both events as handled and sends nothing.

## Tickets changed at the scale (B3)

**Every change waits for a person (user, 2026-12-29).** Replaces the automatic reversal of 2026-12-03. A deletion or a change that moves the stock waits in "Para revisar", whatever the ticket's stock status. The person sees before, after and every link, gives a reason and presses "Aceitar" or "Manter como está"; who and when are recorded. Plates, driver and carrier changed alone enter at once, without "Aceitar", even on a posted ticket (confirmed by the user, 2026-12-30). (A ticket never posted and never corrected by hand still takes the scale's version, below.)

**Detection.** A scale resend (`POST /tickets`) that changes a field that moves the stock (see `docs/corrections.md`) waits for a person when the ticket is in the stock (`requested`, `posted` or `reversal_requested`), **was ever posted**, even if reversed or kept with "Manter como está" since, when **a person corrected it by hand**, even if never posted (BAL-33: the correction is never lost by itself; the screen shows both values), or when it marks or unmarks "pesagem avulsa" (user, BAL-32 and BAL-35). What a person corrected and the scale only repeats is not a change: it doesn't wait, and the correction stays, a plate, a driver and a carrier included ("Only what the scale changed enters or waits", in `docs/scales-and-import.md`). A change that waits answers 409 `ticket_in_stock` (with its own message when the ticket is out of the stock), with `Retry-After: 300`, and in the same transaction (`hold_scale_change`):
- the fields that do not move the stock (scale code, first weighing, plates, except one a person corrected by hand on a ticket never posted, which waits in the episode with the others; driver, carrier, grain merchant, names, a discount's measured value or percentage with the same kilograms) are applied at once as a correction (AC-21, AC-23, AC-27);
- the fields that move it open a **change episode** (`ScaleChange`, `weighing.ticket_scale_changes`) with `changes[]` (each `{ field, before, after }`) and the version's fingerprint; record `weighing.ticket.scale_change_detected` (the integration key). The same version again writes nothing; a newer one supersedes the episode not resolved (`superseded`), or only renews its fingerprint when its stock fields are the same; a newer one (with an `event_id`) that brings the stock fields back to what the ticket has supersedes it too, applies its other fields (a plate or driver the undone version had filled in goes back) and answers 200, so nobody accepts a value the scale gave up; while the episode is `reverting` a newer version only applies its other fields and waits, even when it equals the ticket. After 5 episodes opened for the ticket in 24 hours, a newer version updates the waiting episode in place instead of opening another (versions going back and forth never pile up).
- The import's optional body field `changed_at_scale_at` (the log mark's time) is kept on the episode; more than 5 minutes ahead of the server's clock answers 422 `invalid` on `changed_at_scale_at` and writes nothing; a time before the ticket's second weighing is ignored (kept `null`).
- A ticket never posted (waiting for links, skipped or refused by the stock), with no correction by hand, no change waiting and no pesagem avulsa swap, takes the version as before. `weighing.ticket_stock.ever_posted` says whether it was; on a row written before that column (`NULL`), a ticket whose weight was ever sent to the stock counts as posted. On a ticket ever posted, not even a plate from the scale posts it again. While a change waits for a person, in the stock or out of it, a version that changes a field that moves the stock is held too (409 `ticket_in_stock`): the scale's retry never applies it. After "Manter como está", the refused change sent again is not news: only what else changed enters or waits.

**The episode.** One not resolved per ticket. An `open` change is normally moved within minutes. One `open` for **more than 10 minutes** (`ScaleChange::OPEN_LIMIT`) is counted in the summary and listed in "Alterações" with the ones in review, by the same rule, also when it waits for a deletion or the stock. Nobody decides it before the job reads it (422 `scale_change_not_in_review`).

| Status | Means |
|---|---|
| `open` | waiting for the resolver |
| `in_review` | "Alteração para revisar" |
| `reverting` | the stock reversal was asked (by `System` when `automatic`, else by a person) |
| `applied` | the scale's version is on the ticket (`applied_at`) |
| `declined` | "Manter como está" |
| `superseded` | replaced by a newer version, or the ticket was excluded at the scale |

At detection a change of the producer (`producer_change`), product (`product_change`), customer (`customer_change`), direction (`direction_change`) or pesagem avulsa (`third_party_change`) goes to `in_review` at once (AC-26). Weights, discounts and the second weighing wait `open` for the resolver, which only reads the links.

**The resolver** (`ResolveScaleChangesUseCase`, `System`, run by the same every-minute job as the removals, `resolve_scale_removals`), in the same pages, at most as many a run, and with a place of its own in `ScaleChangesCursor`. For an `open` episode whose stock is not in flight: a ticket held by a deletion (`open`, `reverting`, `in_review`) waits, and one `excluded` supersedes the change detected before it (a change detected after it waits); a deletion `kept` (or `returned`) no longer holds the ticket, so its change is resolved as any other. Any other, in the stock or out of it, goes to `in_review` with:
1. `harvest_unknown`: the harvest of the posting is not recorded (`weighing.ticket_stock.posted_harvest_id`, from `TicketStockPosted.harvest_id` once `inventory` sends it, or the ticket's chosen harvest); or the new weighing date's harvest could not be told;
2. `date_other_harvest`: the new date falls in another harvest (asked at detection through `HarvestCatalog::harvest_at`, which answers the harvest an entry of that date lands on; for an outgoing ticket, whose posting `inventory` took from the oldest harvest with balance (ADR 0055), a date whose harvest differs from the pinned one also goes to review, as does every new date in a harvest for a split ticket, which pins none: the conservative reading, Maestro 2026-12-15, reversible);
3. `auto_off`, always;
4. `linked`, when there is any link (the same links as a deletion, kept on the episode). A failing link read leaves the change `open` for the next minute. A change already `in_review` whose links were not read (sent to review at detection, or by an older version) gets them in the same job, whatever its stock: `linked` when there is any, record `scale_change_links_checked`, no message.
5. `month_closed` (A closed month, below).

A person's "Aceitar" asks the reversal; when `TicketStockReversed` arrives the stored `changes` are applied as a correction (`source` `scale`), the version becomes the scale's last sent version, and the ticket is sent to the stock again in its pinned harvest, or in the harvests of its last posting when it was split (record `weighing.ticket.scale_change_applied`, with `TicketStockRequested`). A reversal `System` had asked before the automatic reversal ended goes to `in_review` (`auto_off`, `reversed_at` set) when the stock answers, the ticket out of the stock and the version not applied: "Aceitar" applies and reposts it, "Manter como está" leaves it `reverted` for a person to repost. `TicketStockReversalRejected` sends it back to `in_review` (`insufficient_stock` or `stock_rejected`). Records: `scale_change_to_review`, `scale_change_reversal_requested`, `scale_change_superseded`.

## A closed month

Decided by the user on 2026-12-26: while the month of a ticket's weighing is closed in the financeiro, a correction or a deletion at the scale undoes nothing by itself. The episode goes to `in_review` with the reason `month_closed`, next to `auto_off` and any other reason. A deletion goes to `in_review` when it is detected, with `auto_off`, and gets `month_closed` when the stock refuses the "Aceitar" of a closed month (or, for an episode an earlier version left `open`, when it is resolved). For a correction both months count: the ticket's and, when the scale changed the date, the new one.

- **Correction:** stock, sale and money stay as they were, and the new values stay on the episode. "Aceitar" answers 422 `period_closed` while the month is closed; after the reopening a person applies it. "Manter como está" is always allowed. A second correction replaces the pending one (`superseded`); the same one again changes nothing.
- **Deletion:** a person may keep it. "Aceitar" takes the date of the posting (user, 2026-12-29), so while the month is closed the stock refuses it and the episode goes back to `in_review` with `month_closed`.
- The check is made when the episode is decided, without the month's key: when a month closes between that decision and the stock's answer, the stock refuses the undo and the episode goes back to `in_review` with `month_closed`.
- **Deleted and redone in a closed month:** the old ticket is in the stock and in review, and the new one waits for the month. After the reopening the new one still waits while the old one is in the stock with its deletion `open`, `in_review` or `reverting`, so the load never counts twice. The new one is the pair of the old (confirmed, or suggested before 2026-12-30) or, when the old has no pair, any ticket that **may be its redo**: same scale and direction, same producer and product aliases, received within 48 hours of the deletion (`removed_at_scale_at`, else `detected_at`), not paired and never rejected for that old ticket. This check only holds the stock back: it writes no pair and no reason. The new one enters by itself within a minute of the old one leaving the stock, being kept by a person, or being paired by hand with another ticket, or of its own pair being undone. Meanwhile it stays in the tab "Mês fechado" and names the old one (`old_ticket_in_review`, Reads), and nothing else posts it: "Relançar no estoque" answers `old_ticket_in_review` with the old ticket's code (the person reviews the old one, pairs it by hand with the right ticket, or undoes the pair, and then relaunches), "Desfazer o não lançar" of a ticket marked meanwhile, "Aceitar" and any correction of the waiting ticket (marked "pesagem avulsa" and unmarked, it would enter unchecked) answer the same, and a harvest closing leaves it out of the sobra técnica and says how many it left out. The mark "Não lançar" forgets why the stock refused the ticket, so any marked ticket that may be the redo is held on the undo. In an open month nothing changes: the new ticket is posted when it arrives, and the old one waits for its review.
- **The deleted ticket's grain was already sold:** "Aceitar" goes back to `in_review` with `insufficient_stock`, while the loads that would cover it wait for that same decision. The way out, weighed again or not: "Manter como está" and then "Desfazer lançamento" (`POST /tickets/{id}/revert`), without waiting for the other loads: when the balance doesn't cover the old ticket, the person reads what the undo does and accepts it below zero (EST-12; Undoing an entry already used in `crates/inventory/docs/tickets-and-purchases.md`). The loads that waited enter within a minute, the redone one too. Only when other loads cover what left, the deletion can still be accepted: set the reason "Peso errado (refeito em outro ticket)" with the new ticket (`redo_ticket_id`), and only that one goes on waiting; the others enter within a minute, and "Aceitar" works again. When the redone load is the only cover, "Aceitar" is refused every time: the new ticket waits for the old one to leave, and the old one can't leave without the new one's grain.
- `ticket.closed_month` and `scale_change.closed_month` (`yyyy-MM`, or `null`) answer the month that is closed now.

## Deleted and redone (B3)

`weighing.ticket_scale_redos` pairs an old ticket (deleted at the scale) with its new one (`ScaleRedo`: `suggested`, `confirmed`, `rejected`; `matched_on`: `scale_code`, `tractor_plate`, `first_weighing_at`, `manual`). At most one pair not rejected per old ticket and per new ticket.
- **Nothing by itself** (user, 2026-12-29, BAL-41): the system doesn't pair a deleted ticket with a new one, doesn't suggest the pair, lists no candidates and fills in no deletion reason. When a ticket is deleted something went wrong, and the automatic help could get in the way.
- **Pairs from before stay as they are.** A `confirmed` one, by a person or by the system, keeps the link and the reason. A `suggested` one waits for a person's "Confirmar" or "Não é este", with no deadline; until then its new ticket can't be paired with another old one (409 `scale_redo_in_use`).
- **By hand**: `redo_ticket_id` on the reason, "Estornar" and "Manter" routes, only with `wrong_weight_redone` (else 422 `invalid` on `redo_ticket_id`). The new ticket must be of the same scale and not removed (404), not the same ticket nor "Excluído na balança" (422 `scale_redo_ticket_excluded`), and not paired with another old ticket (409 `scale_redo_in_use`). A pair of the old ticket with another ticket is rejected; the same pair is confirmed by the person (`scale_redo_confirmed`), which is how a suggestion from before is accepted.
- **Undo**: `POST /scale-redos/{id}/reject` → `rejected` (`scale_redo_rejected`); a rejected pair answers 422 `scale_redo_not_open`. The pair moves no stock and no link of the old ticket (AC-79).

## Decisions (users only: owner or `ticket:update`; an integration key gets 403)

| Route | From | Does |
|---|---|---|
| `PUT /tickets/{id}/scale-removal/reason` `{ reason, note?, redo_ticket_id? }` | any state but `returned` | sets or changes the deletion reason; the same reason again writes nothing; `redo_ticket_id` pairs by hand (Deleted and redone) |
| `POST /tickets/{id}/scale-change/apply` `{ reason }` ("Aceitar") | change `in_review` | needs a reason (`decision_reason`; empty answers 422 `invalid` on `reason`). `posted` → the usual revert by the user, change `reverting` (applied and reposted when the stock answers); `reversal_requested` → `reverting`; `requested` → 422 `ticket_not_posted`; out of the stock → applied at once and sent to the stock again; a ticket "Excluído na balança" → 422 `ticket_removed_at_scale` |
| `POST /tickets/{id}/scale-change/decline` `{ reason }` ("Manter como está") | change `in_review` | needs a reason; → `declined`; the version becomes the scale's last sent version, so the import answers 200, unchanged, to it |
| `POST /scale-redos/{id}/reject` | pair `suggested` or `confirmed` | → `rejected`; answers the old ticket |
| `POST /tickets/{id}/scale-removal/revert` `{ reason?, note?, redo_ticket_id? }` ("Aceitar") | `in_review` | needs a reason (sent or already set). `posted` → the usual revert (`TicketStockReversalRequested`, with its `weighing.ticket.revert` record) and `reverting`; `reversal_requested` → `reverting`; `requested` → 422 `ticket_not_posted`; `skipped`, `awaiting_links`, `rejected` → `excluded` (`not_in_stock`); `reverted` → `excluded` (`already_reversed`) |
| `POST /tickets/{id}/scale-removal/keep` `{ reason?, note?, redo_ticket_id? }` ("Manter como está"; "Manter no sistema" on an `excluded` one) | `in_review`, `excluded` | needs a reason; → `kept`. The stock stays as it is (an excluded ticket stays `reverted` for a person to repost) |

Accepting either on a `posted` ticket linked to a nota, a contract or a bill also takes `linked_ticket:manage` (#173, off; `docs/stock.md`). "Manter como está" never does.

The stock's answer moves a `reverting` episode (`apply_stock_result`, System): `TicketStockReversed` → `excluded` (`reversed_in_review`, `reversed_at`); `TicketStockReversalRejected` → back to `in_review` (the person's decision cleared) with the reason `insufficient_stock` (grão já consumido) or `stock_rejected` (any other code, in `stock_rejection`). A plain `POST /tickets/{id}/revert` is refused while the ticket is held (Maestro, 2026-12-03).

**Deletion reason** (`DeletionReason`): `duplicate` (Pesagem duplicada), `wrong_producer` (Produtor errado), `wrong_product` (Produto errado), `wrong_weight_redone` (Peso errado, refeito em outro ticket), `truck_cancelled` (Caminhão desistiu ou cancelou), `test` (Teste), `other` (Outro, with `note`: at least 10 characters, technical ceiling of 10.000, trimmed, line breaks allowed), and `redone`, set only by the old automatic pairing (still read). `note` only with `other`. Without a reason the ticket shows "Motivo pendente".

**Remove and purge.** `remove` is the soft remove, as today. No ticket is ever purged alone (`docs/tickets.md`).

## Reads

- Each ticket answers `scale_removal` (the latest episode, `returned` included, or `null`); `GET /tickets/{id}` and the decisions also answer `scale_removals` (every episode, oldest first, each with `events[]` ordered by time; an event's time never goes before the previous one), which the list leaves out.
- `old_ticket_in_review` (`{ ticket_id, scale_code }`, in `GET /tickets/{id}`, `GET /tickets` and `GET /tickets/refused`): the old ticket this one waits for (A closed month), read each time and never stored; absent when nothing holds it. It is decided in "Para revisar", tab "Exclusões".
- An episode's `links[]` (ADR 0008 R14): the money values of a link's `detail` (`title_amount_cents`, `title_settled_cents`, `title_advance_cents`) go only to the owner and to a member with `title:read`, and `title_advance_cents` only with `contract:read` too (contract-advances AC-12); anyone else gets the link (`kind`, `reference`, `record_id`) without them (user decision 2026-12-13, AC-65).
- `scale_removal` and `scale_change` answer `links_checked_at` (null while the links were not read).
- Each ticket answers `scale_change` (the latest change episode not `superseded`, or `null`: `id`, `status`, `detected_at`, `changed_at_scale_at`, `reasons[]`, `changes[]`, `links[]`, `links_checked_at`, `automatic`, `reversed_at`, `applied_at`, `resolved_at`, `resolved_by`, `decision_reason` (null on the ones decided before it was asked)); `GET /tickets/{id}` and the decisions also answer `scale_changes` (every episode, oldest first). In `changes[]` weights are kg as text, times ISO 8601, a product or participant `{ alias_id, external_id, name }` (the name from the alias: no copy of a participant's name is stored), discounts `[{ alias_id, name, measured_value, discount_percentage, weight_kg }]`, plates text.
- `scale_redos[]`: each pair `{ id, role (old/new), status, other_ticket_id, other_scale_code, difference_kg (new final weight minus old), matched_on[], paired_at, confirmed_by {kind, user_id, name} (only when confirmed), other_removed_at (on the new ticket: the old ticket's deletion at the scale, else its detection; null on the old ticket), rejected_at, rejected_by {user_id, name} (only when rejected) }`. `GET /tickets` answers the pairs not rejected of every ticket of the page (one read per page); `GET /tickets/{id}` answers every pair, rejected ones included (the history's "Ligação desfeita").
- Every correction answers `source` (`user`, `scale`, `scale_transport`, `scale_redo`), `changes` (`[{ field, before, after }]`, `null` for corrections written before B3) and `scale_change_id` (the change episode it applied: the automatic redo, a person's "Aceitar", or the import of that version; `null` otherwise). A `scale_transport` correction never sets `corrected`.
- `GET /tickets` filters: `removed_at_scale=true` (an episode not returned), `scale_review=removal` (`in_review`), `scale_review=reason_pending` (not returned, no reason), `scale_review=change` (a change episode `in_review`, or `open` for more than 10 minutes; `changes` of the summary counts the same), `scale_review=month_closed` (refused with `period_closed`, waiting for its month: `docs/stock.md`), `awaiting_month=true` (only those refused with `period_closed`) or `false` (leaves them out), `scale_kept=true` (`kept`), `scale_redo_target=true` (not held). With `scale_review` the list is ordered by the detection (of the change for `change`), oldest first.
- `GET /scale-reviews/summary` (`ticket:read`): `{ removals, changes, reasons_pending, months_closed, awaiting_links, rejected, possible_duplicates, awaiting_approval, single_discounts, ticket_ids, can_decide }`, read in one statement, so a ticket never counts twice while it moves from one count to another; `single_discounts` counts `single_discount_waiting=true`; `ticket_ids` has one list of ids per count, so the bell can tell a new ticket from one that stayed: at most 200, the newest first (by the detection for `removals`, `changes` and `reasons_pending`, by the ticket's arrival for the others; when the ticket entered the situation is not stored). `awaiting_links` and `rejected` count the tickets not removed in each stock situation, without in `rejected` the possible duplicates nor the ones refused with `period_closed` (`stock_status=rejected&possible_duplicate=false&awaiting_month=false`; the latter are `months_closed`, and `possible_duplicates` counts the former) nor the ones whose deletion at the scale was accepted (`excluded`), which `GET /tickets/refused` leaves out too: the bell never counts a load that page doesn't show; for the bell's "Tickets" notices, which every reader of tickets sees; `can_decide` is `true` for a user who can decide (owner or `ticket:update`), and the shell shows the warning of the reviews only then. The menu's number is the sum of `removals`, `changes` and `months_closed`: it counts decisions, not tickets.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `scale_ticket_not_found` | 404 | Este ticket da balança não está no sistema. | a report for an `external_id` the scale never sent (or purged) |
| `clock_skew` | 422 | O relógio do computador da balança está adiantado. Acerte a data e a hora do Windows. | `observed_at` more than 5 minutes ahead |
| `auto_reversal_ended` | 422 | O estorno automático foi encerrado. Toda exclusão ou alteração feita na balança espera a revisão de uma pessoa. | turning the automatic reversal on |
| `scale_removal_limit` | 429 | Este ticket mudou muitas vezes na balança hoje. Tente novamente mais tarde. | a 6th episode for the ticket in 24 hours |
| `scale_removal_not_open` | 422 | Este ticket não tem alerta de exclusão na balança aberto. | a reason for a ticket without an episode not returned |
| `scale_removal_not_in_review` | 422 | Este ticket não está em revisão de exclusão. | `revert` outside `in_review`, `keep` outside `in_review` or `excluded` |
| `scale_removal_reason_required` | 422 | Informe o motivo da exclusão antes de confirmar. | `revert` or `keep` without a reason |
| `ticket_removed_at_scale` | 422 | Este ticket foi excluído na balança. Decida a exclusão antes de alterá-lo. | `repost`, the plain `revert`, or a correction of a held ticket |
| `scale_change_not_in_review` | 422 | Este ticket não tem alteração da balança para revisar. | apply or decline without a change `in_review` |
| `scale_redo_ticket_excluded` | 422 | Este ticket também foi excluído na balança e não pode ser o novo ticket. | `redo_ticket_id` is the same ticket or one "Excluído na balança" |
| `scale_redo_in_use` | 409 | Este ticket já está ligado a outro ticket excluído na balança. | `redo_ticket_id` already paired with another old ticket |
| `scale_redo_not_open` | 422 | Esta ligação já foi desfeita. | reject of a rejected pair |

A report for a ticket removed in the system answers 409 `ticket_conflict`, as the import.

## Tables

| Table | Description |
|---|---|
| `weighing.ticket_scale_removals` | the episodes: `status`, `origin`, `outcome`, `reasons[]`, `automatic`, the times (`detected_at`, `removed_at_scale_at`, `kept_at`, `resolved_at`, `reversed_at`, `returned_at`, `reposted_at`), who (`kept_by_user_id`, `resolved_by_user_id`, `reason_set_by_user_id`, no FK), the reason (`reason`, `reason_note`, `reason_set_at`), `removed_by_scale_user` (not filled yet); `ON DELETE CASCADE` from the ticket (only the company purge deletes them); partial unique `(ticket_id)` while not returned; unique `(ticket_id, detected_at)` |
| `weighing.ticket_scale_removal_events` | the episode's history: `at`, `kind`, `actor_kind`, `user_id` (only for a user), `data` (the reason codes and notes); `ON DELETE CASCADE` from the episode |
| `weighing.tickets.last_presence_observed_at` | the presence mark (the last accepted report's time) |
| `weighing.scales.auto_resolve_since`, `auto_resolve_enabled_by_user_id`, `presence_first_accepted_at` | the automatic mode (the switch) and the scale's first accepted report |
| `weighing.ticket_scale_removals.links`, `links_checked_at`, `notified_at` | the snapshot of the ticket's links (`[]` by default), when they were last read, when the responsible was told |
| `weighing.scales.auto_cap_notified_at` | when the owners were last told of the daily cap |
| `weighing.scale_auto_reversal_summaries` | `(scale_id, day)` of each daily summary sent, `ON DELETE CASCADE` from the scale |

| `weighing.ticket_scale_changes` | the change episodes: `status`, `fingerprint`, `event_id`, `changes` (JSONB, no participant name), `reasons[]`, `automatic`, `links`, `links_checked_at` (nullable, `NULL` until read), `date_harvest_id`/`date_harvest_known`, the times, `notified_at` (the change's WhatsApp, nullable, added by its own migration), `resolved_by_user_id` (no FK); `ON DELETE CASCADE` from the ticket; partial unique `(ticket_id)` while `open`, `in_review` or `reverting` |
| `weighing.ticket_scale_redos` | the pairs: `old_ticket_id`, `new_ticket_id` (FK `ON DELETE CASCADE`), `status`, `matched_on[]`, `suggested_at`, `resolved_at`, `resolved_by_user_id` (no FK); partial unique on each ticket while not `rejected` |
| `weighing.ticket_stock.posted_harvest_id`, `posted_harvest_known` | the harvest the last posting landed on (`known` false: not reported) |
| `weighing.ticket_corrections.source`, `changes` | the correction's origin and its fields before and after (`null` for rows written before B3) |

The two deletion tables are exported with the company (`balanca/exclusoes_na_balanca_dos_tickets.csv`, `balanca/historico_das_exclusoes_na_balanca.csv`).
