# weighing: tickets deleted at the scale

What is built (slices B1 and B2 of ADR 0008 Delta 1 and Revisions 1 to 4, `docs/adr/0008-ticket-removed-at-scale.md` at the repository root). The decisions behind it are in `docs/scales-and-import.md`, Tickets deleted at the scale. Spec: `docs/product/features/scale-app.md`, AC-58 to AC-90.

Not built yet: changed tickets, transport fill-in and the redo pairing, with the `redone` reason it fills (B3); the external-ids route for the app's reconciliation (B4). The automatic path (B2) runs only on a scale whose owner turned it on (`auto_resolve_since`); every scale starts off, so every deletion goes to review until then.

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
- `TicketScaleRemovalToReview` each time an episode goes to `in_review` (detection, resolver, refused reversal, link after the reversal), at most once per ticket in 24 hours (`notified_at` on the episode), for the scale's responsible;
- `ScaleAutoReversalCapReached` when an episode goes to review for the cap, at most once per scale in 24 hours (`weighing.scales.auto_cap_notified_at`, a conditional update in the same transaction), for the owners;
- `ScaleAutoReversalsSummarized` by the daily summary (`summarize_scale_auto_reversals(pool, request_id)`, scheduled by `app` at 07:00 America/Sao_Paulo): per scale, the count and the codes of the tickets reversed automatically (`reversed_at`) the previous calendar day; none when the scale had none that day; once per scale and day (`weighing.scale_auto_reversal_summaries`), record `weighing.scale.auto_reversals_summarized` (ticket ids, no names).

## Decisions (users only: owner or `ticket:update`; an integration key gets 403)

| Route | From | Does |
|---|---|---|
| `PUT /tickets/{id}/scale-removal/reason` `{ reason, note? }` | any state but `returned` | sets or changes the deletion reason; the same reason again writes nothing |
| `POST /tickets/{id}/scale-removal/revert` `{ reason?, note? }` ("Estornar do estoque") | `in_review` | needs a reason (sent or already set). `posted` → the usual revert (`TicketStockReversalRequested`, with its `weighing.ticket.revert` record) and `reverting`; `reversal_requested` → `reverting`; `requested` → 422 `ticket_not_posted`; `skipped`, `awaiting_links`, `rejected` → `excluded` (`not_in_stock`); `reverted` → `excluded` (`already_reversed`) |
| `POST /tickets/{id}/scale-removal/keep` `{ reason?, note? }` ("Manter no sistema") | `in_review`, `excluded` | needs a reason; → `kept`. The stock stays as it is (an excluded ticket stays `reverted` for a person to repost) |

The stock's answer moves a `reverting` episode (`apply_stock_result`, System): `TicketStockReversed` → `excluded` (`reversed_in_review`, `reversed_at`); `TicketStockReversalRejected` → back to `in_review` (the person's decision cleared) with the reason `insufficient_stock` (grão já consumido) or `stock_rejected` (any other code, in `stock_rejection`). A plain `POST /tickets/{id}/revert` is refused while the ticket is held (Maestro, 2026-12-03).

**Deletion reason** (`DeletionReason`): `duplicate` (Pesagem duplicada), `wrong_producer` (Produtor errado), `wrong_product` (Produto errado), `wrong_weight_redone` (Peso errado, refeito em outro ticket), `truck_cancelled` (Caminhão desistiu ou cancelou), `test` (Teste), `other` (Outro, with `note`: 10 to 500 characters, trimmed, line breaks allowed), and `redone`, which only the redo pairing sets (B3). `note` only with `other`. Without a reason the ticket shows "Motivo pendente".

**Remove and purge.** `remove` is the soft remove, as today. Purge is refused for a ticket with any episode: 422 `ticket_has_scale_history`.

## Reads

- Each ticket answers `scale_removal` (the latest episode, `returned` included, or `null`); `GET /tickets/{id}` and the decisions also answer `scale_removals` (every episode, oldest first, each with `events[]` ordered by time; an event's time never goes before the previous one), which the list leaves out.
- An episode's `links[]` (ADR 0008 R14): the money values of a link's `detail` (`title_amount_cents`, `title_settled_cents`) go only to the owner and to a member with `title:read`; anyone else gets the link (`kind`, `reference`, `record_id`) without them (user decision 2026-12-13, AC-65).
- `GET /tickets` filters: `removed_at_scale=true` (an episode not returned), `scale_review=removal` (`in_review`), `scale_review=reason_pending` (not returned, no reason), `scale_review=change` (nothing until B3), `scale_kept=true` (`kept`), `scale_redo_target=true` (not held). With `scale_review` the list is ordered by the detection, oldest first.
- `GET /scale-reviews/summary` (`ticket:read`): `{ removals, changes, reasons_pending, can_decide }` (`changes` is 0 until B3); `can_decide` is `true` for a user who can decide (owner or `ticket:update`), and the shell shows the warning only then.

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
| `ticket_has_scale_history` | 422 | Este ticket tem histórico da balança e não pode ser apagado de vez. | purge of a ticket with an episode |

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

Both tables are exported with the company (`balanca/exclusoes_na_balanca_dos_tickets.csv`, `balanca/historico_das_exclusoes_na_balanca.csv`).
