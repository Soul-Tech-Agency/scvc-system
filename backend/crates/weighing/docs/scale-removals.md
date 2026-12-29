# weighing: tickets deleted at the scale

What is built (slices B1, B2 and B3 of ADR 0008 Delta 1 and Revisions 1 to 4, `docs/adr/0008-ticket-removed-at-scale.md` at the repository root). The decisions behind it are in `docs/scales-and-import.md`, Tickets deleted at the scale. Spec: `docs/product/features/scale-app.md`, AC-58 to AC-90, and `docs/product/features/ticket-correction.md`, AC-16 to AC-30.

Not built yet: the external-ids route for the app's reconciliation (B4); the retry of an old inbound ticket refused with `insufficient_stock` once its redo is posted (ADR 0008 §R4); the drying/cleaning fee links of #98. The automatic path (B2, B3) runs only on a scale whose owner turned it on (`auto_resolve_since`); every scale starts off, so every deletion and every change goes to review until then.

A manual ticket (#132; see `docs/manual-tickets.md`, which lists how the manual scale is kept out) has no scale and stays out of everything here: no presence report, no episode, no daily cap or average, no reconciliation, and it is never the redo ticket of a ticket deleted at the scale, for now.

## The presence report

`PUT /scales/{scale_id}/tickets/{external_id}/presence` (`ReportScalePresenceUseCase`), owner or `ticket:create` (the scale automation's key). Body `{ present, observed_at, removed_at_scale_at?, backlog?, source? }`, answered `204`.

- Path, isolation, body, clock and floor checks, ordering by `observed_at` (ties ignored), the 5 episodes per ticket in 24 hours (429 `scale_removal_limit`) and one transaction per report: as ADR 0008 (the route and "What a report does"). The report never touches the ticket's data or stock. It bumps the ticket's `version` only when it opens an episode (the episode then holds the ticket, so a copy read before it, by a job, a correction, a repost or a remove, is refused as a conflict); moving the mark or closing an episode bumps nothing.
- `source` (`log`, `absence`, `reconciliation`, optional): `reconciliation` gives the episode the origin `reconciliation`; anything else `app_report`. Another value is 422 `invalid` on `source`.
- `present: false` with no episode not returned opens one: `in_review` with the review reasons below, or `open` (for the resolver) when there is none:
  - `auto_off`: the scale's automatic reversal is off (`weighing.scales.auto_resolve_since` null; see Automatic reversal);
  - `backlog` (first load, AC-76): the report arrived in the 24 hours after the scale's first accepted report (`presence_first_accepted_at`, set once by that report); or the app marked it `backlog: true`; or, with automatic mode on, it was observed, or deleted at the scale (`removed_at_scale_at`, else the ticket's second weighing), before `auto_resolve_since`.
- `present: true` closes the episode not returned, in any state: `returned`. An episode `excluded` after an automatic reversal (`reversed_by_system`), or `in_review` with `linked_after_reversal` (its stock reversed by `System`; Maestro decision 2026-12-13, reversible, AC-72: its review closes), is reposted by `System` in the same transaction, in the ticket's harvest (`returned_reposted`, `reposted_at`, history `reposted`, records `weighing.ticket.repost` and `weighing.ticket.scale_removal_reposted`); one returned while its automatic reversal is `reverting` is reposted when `TicketStockReversed` arrives (`apply_stock_result`). A reversal by a person is never reposted: the ticket stays `reverted` for a person (AC-72).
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

**A ticket held by its episode** (`open`, `in_review`, `reverting`, `excluded`) never enters the stock (AC-63): the stock job, the rollout reposts and the alerts skip it, `repost` and the plain `revert` (`POST /tickets/{id}/revert`; the reversal goes through the review's "Estornar") answer 422 `ticket_removed_at_scale`, and a correction (`PATCH /tickets/{id}`) answers the same 422 (user decision F1 (b), 2026-12-03: "Corrigir ticket" first keeps the ticket, with its reason, then corrects it). A scale resend (`POST /tickets`) is still applied as today, without asking the stock.

## Automatic reversal (B2)

**The switch.** `PUT /scales/{id}/auto-reversal` `{ enabled }`, owner only (a member or an integration key gets 403): on sets `auto_resolve_since` to the server's now and `auto_resolve_enabled_by_user_id` to the owner; off clears both; repeating the current state writes nothing. Audit `weighing.scale.auto_reversal_set` (before and after). Every scale answer carries `auto_reversal: { enabled, since, enabled_by_user_id, enabled_by_name, daily_cap, used_last_24h }` (`enabled_by_name` `null` for a former member).

**The resolver** (`ResolveScaleRemovalsUseCase`, `System`, every minute: `resolve_scale_removals(pool, links, request_id)`, scheduled by `app`). It reads, in pages of 100 by `(detected_at, episode id)` and at most 10 pages a run (so episodes that keep failing never starve newer ones), the tickets not removed whose episode is `open` with the stock not `requested` or `reversal_requested`, or `excluded` by an automatic reversal and not yet checked for links after it. Each ticket is saved alone with the ticket's `version` check and the episode's `returned_at IS NULL` guard; a conflict, or a failing link read, leaves it for the next minute (never read as "no links"). An automatic reversal is saved only after locking the scale's row (`FOR UPDATE`) and recounting its automatic reversals of the last 24 hours in the same transaction: at the cap it is refused as a conflict and the next run sends the episode to review. For an `open` episode, in this order:

1. stock in flight (`requested`, `reversal_requested`): waits (the link directory is not called);
2. the scale's switch turned off since the episode opened (`auto_resolve_since` null or later than the episode's `detected_at`), or the scale removed → `in_review`, reason `auto_off` (turning it off stops new automatic reversals, AC-75); this holds even when the switch was turned on again before the run (user rule, 2026-12-13);
3. the blocking links of the ticket (`TicketLinkDirectory`, see `docs/integration.md`) → `in_review`, reason `linked`, the links kept on the episode as a snapshot (`links`);
4. the daily cap reached → `in_review`, reason `daily_cap` (whatever the stock status: it also gates the tickets of step 6; user rule, 2026-12-13);
5. `posted` → the usual revert by `System` (`TicketStockReversalRequested`, record `weighing.ticket.revert` with `cause: "scale_removal"`), episode `reverting`, `automatic`;
6. `skipped`, `awaiting_links`, `rejected` → `excluded` (`not_in_stock`); `reverted` → `excluded` (`already_reversed`); nothing is reversed.

When `TicketStockReversed` arrives the episode is `excluded` (`reversed_by_system`); the resolver then reads the links once more: a link found moves it back to `in_review` with `linked_after_reversal` (outcome `pending`, the stock stays reversed, `reversed_at` kept); none only stamps `links_checked_at`. Records: `weighing.ticket.scale_removal_to_review`, `scale_removal_reversal_requested`, `scale_removal_excluded`, `scale_removal_links_checked` (`System`).

**Blocking links** (Delta 1 §3, R10 item 8, R14, AC-65), decided with the ticket's direction: an NF-e, a freight, a service contract, a harvest closing and a closed safra (`closed_harvest`) always block; a title blocks unless its `title_role` is `purchase_payable`; on an outgoing ticket a sale blocks only with a contract, a fixation or a title, and a withdrawal only with its fee title. A `purchase` (with its contract, fixations, Funrural) never blocks, and on an incoming ticket neither does a sale or a withdrawal: the producer's grain is one balance, so only `inventory`'s refusal below zero blocks it (user answer 8). Quality, the fee table, drying and transfers are never returned as links; an inbound ticket whose grain was consumed is caught by `inventory`'s refusal (`insufficient_stock`).

**Daily cap** (R3, AC-77): `min(20, max(3, ceil(10 % × A)))`, `A` the scale's tickets (removed ones included) per day with tickets, by `second_weighing_at` in America/Sao_Paulo, over the 30 days before now; with no ticket, 3. The used count is the automatic reversals asked by `System` (`reversal_requested` events) for the scale's tickets in the last 24 hours; a ticket closed as `not_in_stock` or `already_reversed` never counts (user rule, 2026-12-13).

**Messages** (R10 item 10, AC-67). The events are published through the outbox with the change:
- `TicketScaleRemovalToReview` each time an episode goes to `in_review` (detection, resolver, refused reversal, link after the reversal), at most once per ticket in 24 hours (`notified_at` on the episode), for the scale's responsible; with `kind: change` when a change episode goes to `in_review` (at detection, by the resolver, or when the stock refuses its reversal), under the same limit, counted with the deletions (`weighing.ticket_scale_changes.notified_at`);
- `ScaleAutoReversalCapReached` when an episode goes to review for the cap, at most once per scale in 24 hours (`weighing.scales.auto_cap_notified_at`, a conditional update in the same transaction), for the owners;
- `ScaleAutoReversalsSummarized` by the daily summary (`summarize_scale_auto_reversals(pool, request_id)`, scheduled by `app` at 07:00 America/Sao_Paulo): per scale, the count and the codes of the tickets reversed automatically (`reversed_at`) the previous calendar day, and the day before it when its own run was lost (one message per day); none when the scale had none that day; once per scale and day (`weighing.scale_auto_reversal_summaries`), record `weighing.scale.auto_reversals_summarized` (ticket ids, no names).

## Tickets changed at the scale (B3)

**Detection.** A scale resend (`POST /tickets`) that changes a field that moves the stock (see `docs/corrections.md`) while the ticket is `requested`, `posted` or `reversal_requested` still answers 409 `ticket_in_stock`, now with `Retry-After: 300`, and in the same transaction (`hold_scale_change`):
- the fields that do not move the stock (scale code, first weighing, plates, driver, carrier, grain merchant, names, a discount's measured value or percentage with the same kilograms) are applied at once as a correction (AC-21, AC-23, AC-27);
- the fields that move it open a **change episode** (`ScaleChange`, `weighing.ticket_scale_changes`) with `changes[]` (each `{ field, before, after }`) and the version's fingerprint; record `weighing.ticket.scale_change_detected` (the integration key). The same version again writes nothing; a newer one supersedes the episode not resolved (`superseded`), or only renews its fingerprint when its stock fields are the same; while the episode is `reverting` a newer version only applies its other fields and waits. After 5 episodes opened for the ticket in 24 hours, a newer version updates the waiting episode in place instead of opening another (versions going back and forth never pile up).
- The import's optional body field `changed_at_scale_at` (the log mark's time) is kept on the episode; more than 5 minutes ahead of the server's clock answers 422 `invalid` on `changed_at_scale_at` and writes nothing; a time before the ticket's second weighing is ignored (kept `null`).
- A ticket not in the stock takes the version as before; an episode of that ticket is closed as `applied` (same version) or `superseded` (another one).

**The episode.** One not resolved per ticket.

| Status | Means |
|---|---|
| `open` | waiting for the resolver |
| `in_review` | "Alteração para revisar" |
| `reverting` | the stock reversal was asked (by `System` when `automatic`, else by a person) |
| `applied` | the scale's version is on the ticket (`applied_at`) |
| `declined` | "Manter versão do sistema" |
| `superseded` | replaced by a newer version, or the ticket was excluded at the scale |

At detection a change of the producer (`producer_change`), product (`product_change`), customer (`customer_change`), direction (`direction_change`) or pesagem avulsa (`third_party_change`) goes to `in_review` at once (AC-26). Weights, discounts and the second weighing wait `open` for the resolver.

**The resolver** (`ResolveScaleChangesUseCase`, `System`, run by the same every-minute job as the removals, `resolve_scale_removals`). For an `open` episode whose stock is not in flight: a ticket held by a deletion (`open`, `reverting`, `in_review`) waits, and one `excluded` supersedes the change; a deletion `kept` (or `returned`) no longer holds the ticket, so its change is resolved as any other; a ticket out of the stock waits for the scale's retry; a `posted` ticket goes to `in_review` with:
1. `harvest_unknown`: the harvest of the posting is not recorded (`weighing.ticket_stock.posted_harvest_id`, from `TicketStockPosted.harvest_id` once `inventory` sends it, or the ticket's chosen harvest); or the new weighing date's harvest could not be told;
2. `date_other_harvest`: the new date falls in another harvest (asked at detection through `HarvestCatalog::harvest_at`, which answers the harvest an entry of that date lands on; for an outgoing ticket, whose posting `inventory` picked by balance, a date whose harvest differs from the pinned one also goes to review: the conservative reading, Maestro 2026-12-15, reversible);
3. `auto_off` (the switch off, or turned on after the change was detected) or `backlog` (the change happened at the scale, `changed_at_scale_at`, else the ticket's second weighing, before the switch was turned on);
4. `linked` (the same blocking links as a deletion, kept on the episode);
5. `month_closed` (A closed month, below);
6. `daily_cap` (the cap is shared with the deletions: removals and changes count together; a change's automatic reversal refused by the stock no longer counts, and what a person does next is never automatic, while a deletion counts every reversal `System` asked, refused or not; the episode being saved never counts against itself, and the ticket row is always locked before the scale's row, as for the deletions);

otherwise the usual revert by `System` (`cause: "scale_change"`), episode `reverting`, `automatic`. When `TicketStockReversed` arrives the stored `changes` are applied as a correction (`source` `scale_redo` when automatic, `scale` for a person's "Aplicar alteração"), the version becomes the scale's last sent version, and the ticket is sent to the stock again in its pinned harvest (record `weighing.ticket.scale_change_applied`, with `TicketStockRequested`); `TicketStockReversalRejected` sends it back to `in_review` (`insufficient_stock` or `stock_rejected`). Records: `scale_change_to_review`, `scale_change_reversal_requested`, `scale_change_superseded`.

## A closed month

Decided by the user on 2026-12-26: while the month of a ticket's weighing is closed in the financeiro, a correction or a deletion at the scale undoes nothing by itself. The episode goes to `in_review` with the reason `month_closed`, whether the automatic path is on or off and next to any other reason. For a correction both months count: the ticket's and, when the scale changed the date, the new one.

- **Correction:** stock, sale and money stay as they were, and the new values stay on the episode. "Aplicar alteração" answers 422 `period_closed` while the month is closed; after the reopening a person applies it. "Manter versão do sistema" is always allowed. A second correction replaces the pending one (`superseded`); the same one again changes nothing.
- **Deletion:** a person may keep it. "Estornar do estoque" takes the date of the posting (user, 2026-12-29), so while the month is closed the stock refuses it and the episode goes back to `in_review` with `month_closed`.
- The check is made when the episode is decided, without the month's key: when a month closes between that decision and the stock's answer, the stock refuses the undo and the episode goes back to `in_review` with `month_closed`.
- `ticket.closed_month` and `scale_change.closed_month` (`yyyy-MM`, or `null`) answer the month that is closed now.

## Deleted and redone (B3)

`weighing.ticket_scale_redos` pairs an old ticket (deleted at the scale) with its new one (`ScaleRedo`: `suggested`, `confirmed`, `rejected`; `matched_on`: `scale_code`, `tractor_plate`, `first_weighing_at`, `manual`). At most one pair not rejected per old ticket and per new ticket.
- **Automatic** (`PairScaleRedosUseCase`, `System`, in the same job): for 48 hours after a deletion is detected, the candidates are the tickets of the same scale and direction, not removed and not "Excluído na balança", received within 48 hours of the deletion (`removed_at_scale_at`, else `detected_at`), with the same producer and product aliases, not paired and never rejected for that old ticket. One candidate with the same code or tractor plate is linked (`confirmed` by the system, record `scale_redo_linked`) and fills an empty deletion reason with `redone` (record `scale_removal_reason_set` by `System`); one other candidate is suggested (`scale_redo_suggested`); several are listed live on the old ticket (`scale_redo_candidates[]`).
- **By hand**: `redo_ticket_id` on the reason, "Estornar" and "Manter" routes, only with `wrong_weight_redone` (else 422 `invalid` on `redo_ticket_id`). The new ticket must be of the same scale and not removed (404), not the same ticket nor "Excluído na balança" (422 `scale_redo_ticket_excluded`), and not paired with another old ticket (409 `scale_redo_in_use`). A pair of the old ticket with another ticket is rejected; the same pair is confirmed by the person (`scale_redo_confirmed`).
- **Undo**: `POST /scale-redos/{id}/reject` → `rejected` (`scale_redo_rejected`); a rejected pair answers 422 `scale_redo_not_open`. The pair moves no stock and no link of the old ticket (AC-79).
- A ticket with a pair is never purged (`ticket_has_scale_history`).

## Decisions (users only: owner or `ticket:update`; an integration key gets 403)

| Route | From | Does |
|---|---|---|
| `PUT /tickets/{id}/scale-removal/reason` `{ reason, note?, redo_ticket_id? }` | any state but `returned` | sets or changes the deletion reason; the same reason again writes nothing; `redo_ticket_id` pairs by hand (Deleted and redone) |
| `POST /tickets/{id}/scale-change/apply` ("Aplicar alteração") | change `in_review` | `posted` → the usual revert by the user, change `reverting` (applied and reposted when the stock answers); `reversal_requested` → `reverting`; `requested` → 422 `ticket_not_posted`; out of the stock → applied at once and sent to the stock again; a ticket "Excluído na balança" → 422 `ticket_removed_at_scale` |
| `POST /tickets/{id}/scale-change/decline` ("Manter versão do sistema") | change `in_review` | → `declined`; the version becomes the scale's last sent version, so the import answers 200, unchanged, to it |
| `POST /scale-redos/{id}/reject` | pair `suggested` or `confirmed` | → `rejected`; answers the old ticket |
| `POST /tickets/{id}/scale-removal/revert` `{ reason?, note?, redo_ticket_id? }` ("Estornar do estoque") | `in_review` | needs a reason (sent or already set). `posted` → the usual revert (`TicketStockReversalRequested`, with its `weighing.ticket.revert` record) and `reverting`; `reversal_requested` → `reverting`; `requested` → 422 `ticket_not_posted`; `skipped`, `awaiting_links`, `rejected` → `excluded` (`not_in_stock`); `reverted` → `excluded` (`already_reversed`) |
| `POST /tickets/{id}/scale-removal/keep` `{ reason?, note?, redo_ticket_id? }` ("Manter no sistema") | `in_review`, `excluded` | needs a reason; → `kept`. The stock stays as it is (an excluded ticket stays `reverted` for a person to repost) |

The stock's answer moves a `reverting` episode (`apply_stock_result`, System): `TicketStockReversed` → `excluded` (`reversed_in_review`, `reversed_at`); `TicketStockReversalRejected` → back to `in_review` (the person's decision cleared) with the reason `insufficient_stock` (grão já consumido) or `stock_rejected` (any other code, in `stock_rejection`). A plain `POST /tickets/{id}/revert` is refused while the ticket is held (Maestro, 2026-12-03).

**Deletion reason** (`DeletionReason`): `duplicate` (Pesagem duplicada), `wrong_producer` (Produtor errado), `wrong_product` (Produto errado), `wrong_weight_redone` (Peso errado, refeito em outro ticket), `truck_cancelled` (Caminhão desistiu ou cancelou), `test` (Teste), `other` (Outro, with `note`: 10 to 500 characters, trimmed, line breaks allowed), and `redone`, which only the redo pairing sets (B3). `note` only with `other`. Without a reason the ticket shows "Motivo pendente".

**Remove and purge.** `remove` is the soft remove, as today. Purge is refused for a ticket with any episode: 422 `ticket_has_scale_history`.

## Reads

- Each ticket answers `scale_removal` (the latest episode, `returned` included, or `null`); `GET /tickets/{id}` and the decisions also answer `scale_removals` (every episode, oldest first, each with `events[]` ordered by time; an event's time never goes before the previous one), which the list leaves out.
- An episode's `links[]` (ADR 0008 R14): the money values of a link's `detail` (`title_amount_cents`, `title_settled_cents`) go only to the owner and to a member with `title:read`; anyone else gets the link (`kind`, `reference`, `record_id`) without them (user decision 2026-12-13, AC-65).
- Each ticket answers `scale_change` (the latest change episode not `superseded`, or `null`: `id`, `status`, `detected_at`, `changed_at_scale_at`, `reasons[]`, `changes[]`, `links[]`, `automatic`, `reversed_at`, `applied_at`, `resolved_at`, `resolved_by`); `GET /tickets/{id}` and the decisions also answer `scale_changes` (every episode, oldest first). In `changes[]` weights are kg as text, times ISO 8601, a product or participant `{ alias_id, external_id, name }` (the name from the alias: no copy of a participant's name is stored), discounts `[{ alias_id, name, measured_value, discount_percentage, weight_kg }]`, plates text.
- `scale_redos[]`: each pair `{ id, role (old/new), status, other_ticket_id, other_scale_code, difference_kg (new final weight minus old), matched_on[], paired_at, confirmed_by {kind, user_id, name} (only when confirmed), other_removed_at (on the new ticket: the old ticket's deletion at the scale, else its detection; null on the old ticket), rejected_at, rejected_by {user_id, name} (only when rejected) }`. `GET /tickets` answers the pairs not rejected of every ticket of the page (one read per page); `GET /tickets/{id}` answers every pair, rejected ones included (the history's "Ligação desfeita"), with `scale_redo_candidates[]` (for a ticket with a deletion not returned and no pair as the old one: `ticket_id`, `scale_code`, `difference_kg`).
- Every correction answers `source` (`user`, `scale`, `scale_transport`, `scale_redo`), `changes` (`[{ field, before, after }]`, `null` for corrections written before B3) and `scale_change_id` (the change episode it applied: the automatic redo, a person's "Aplicar alteração", or the import of that version; `null` otherwise). A `scale_transport` correction never sets `corrected`.
- `GET /tickets` filters: `removed_at_scale=true` (an episode not returned), `scale_review=removal` (`in_review`), `scale_review=reason_pending` (not returned, no reason), `scale_review=change` (a change episode `in_review`), `scale_review=month_closed` (refused with `period_closed`, waiting for its month: `docs/stock.md`), `scale_kept=true` (`kept`), `scale_redo_target=true` (not held). With `scale_review` the list is ordered by the detection (of the change for `change`), oldest first.
- `GET /scale-reviews/summary` (`ticket:read`): `{ removals, changes, reasons_pending, months_closed, can_decide }`; `can_decide` is `true` for a user who can decide (owner or `ticket:update`), and the shell shows the warning only then. The menu's number is the sum of `removals`, `changes` and `months_closed`: it counts decisions, not tickets.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `scale_ticket_not_found` | 404 | Este ticket da balança não está no sistema. | a report for an `external_id` the scale never sent (or purged) |
| `clock_skew` | 422 | O relógio do computador da balança está adiantado. Acerte a data e a hora do Windows. | `observed_at` more than 5 minutes ahead |
| `scale_removal_limit` | 429 | Este ticket mudou muitas vezes na balança hoje. Tente novamente mais tarde. | a 6th episode for the ticket in 24 hours |
| `scale_removal_not_open` | 422 | Este ticket não tem alerta de exclusão na balança aberto. | a reason for a ticket without an episode not returned |
| `scale_removal_not_in_review` | 422 | Este ticket não está em revisão de exclusão. | `revert` outside `in_review`, `keep` outside `in_review` or `excluded` |
| `scale_removal_reason_required` | 422 | Informe o motivo da exclusão antes de confirmar. | `revert` or `keep` without a reason |
| `ticket_removed_at_scale` | 422 | Este ticket foi excluído na balança. Use "Manter no sistema" antes de alterá-lo. | `repost`, the plain `revert`, or a correction of a held ticket |
| `ticket_has_scale_history` | 422 | Este ticket tem histórico da balança e não pode ser apagado de vez. | purge of a ticket with a deletion or change episode or a pair |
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
| `weighing.ticket_scale_removals.links`, `links_checked_at`, `notified_at` | the snapshot of the blocking links (`[]` by default), when they were last read, when the responsible was told |
| `weighing.scales.auto_cap_notified_at` | when the owners were last told of the daily cap |
| `weighing.scale_auto_reversal_summaries` | `(scale_id, day)` of each daily summary sent, `ON DELETE CASCADE` from the scale |

| `weighing.ticket_scale_changes` | the change episodes: `status`, `fingerprint`, `event_id`, `changes` (JSONB, no participant name), `reasons[]`, `automatic`, `links`, `date_harvest_id`/`date_harvest_known`, the times, `notified_at` (the change's WhatsApp, nullable, added by its own migration), `resolved_by_user_id` (no FK); `ON DELETE CASCADE` from the ticket; partial unique `(ticket_id)` while `open`, `in_review` or `reverting` |
| `weighing.ticket_scale_redos` | the pairs: `old_ticket_id`, `new_ticket_id` (FK `ON DELETE CASCADE`), `status`, `matched_on[]`, `suggested_at`, `resolved_at`, `resolved_by_user_id` (no FK); partial unique on each ticket while not `rejected` |
| `weighing.ticket_stock.posted_harvest_id`, `posted_harvest_known` | the harvest the last posting landed on (`known` false: not reported) |
| `weighing.ticket_corrections.source`, `changes` | the correction's origin and its fields before and after (`null` for rows written before B3) |

The two deletion tables are exported with the company (`balanca/exclusoes_na_balanca_dos_tickets.csv`, `balanca/historico_das_exclusoes_na_balanca.csv`).
