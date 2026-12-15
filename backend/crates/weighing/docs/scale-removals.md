# weighing: tickets deleted at the scale

What is built (slice B1 of ADR 0008 Delta 1 and Revision 4, `docs/adr/0008-ticket-removed-at-scale.md` at the repository root). The decisions behind it are in `docs/scales-and-import.md`, Tickets deleted at the scale. Spec: `docs/product/features/scale-app.md`, AC-58 to AC-90.

Not built yet: the automatic reversal (the resolver, its gates and daily cap), the link directory, the notifications and the daily summary (B2); changed tickets, transport fill-in and the redo pairing (B3); the external-ids route for the app's reconciliation (B4). Until B2, **every** deletion goes to review.

A manual ticket (decided 2026-12-15, not built, #132; see Manual ticket in `docs/tickets.md`) has no scale and stays out of everything here: no presence report, no episode, no daily cap or average, no reconciliation, and it is never the redo ticket of a ticket deleted at the scale, for now.

## The presence report

`PUT /scales/{scale_id}/tickets/{external_id}/presence` (`ReportScalePresenceUseCase`), owner or `ticket:create` (the scale automation's key). Body `{ present, observed_at, removed_at_scale_at?, backlog?, source? }`, answered `204`.

- Path, isolation, body, clock and floor checks, ordering by `observed_at` (ties ignored), the 5 episodes per ticket in 24 hours (429 `scale_removal_limit`) and one transaction per report: as ADR 0008 (the route and "What a report does"). The report never touches the ticket's data or stock. It bumps the ticket's `version` only when it opens an episode (the episode then holds the ticket, so a copy read before it, by a job, a correction, a repost or a remove, is refused as a conflict); moving the mark or closing an episode bumps nothing.
- `source` (`log`, `absence`, `reconciliation`, optional): `reconciliation` gives the episode the origin `reconciliation`; anything else `app_report`. Another value is 422 `invalid` on `source`.
- `present: false` with no episode not returned opens one, **always `in_review`**, with the review reasons:
  - `auto_off`: the scale's automatic reversal is off (`weighing.scales.auto_resolve_since` null; there is no route to turn it on yet);
  - `backlog` (first load, AC-76): the report arrived in the 24 hours after the scale's first accepted report (`presence_first_accepted_at`, set once by that report); or the app marked it `backlog: true`; or, with automatic mode on, it was observed, or deleted at the scale (`removed_at_scale_at`, else the ticket's second weighing), before `auto_resolve_since`.
- `present: true` closes the episode not returned, in any state: `returned`. Nothing is reposted (B2 reposts the automatic reversals).
- The rate limit of 60 reports a minute per key is `app`'s (`app/docs/middleware.md`).

## The episode

`ScaleRemoval`, a child of the ticket (`weighing.ticket_scale_removals`); at most one per ticket is not `returned`.

| Status | Means | Holds the ticket |
|---|---|---|
| `open` | waiting for the resolver (B2; not used in B1) | yes |
| `in_review` | "Excluído na balança · para revisar" | yes |
| `reverting` | a person asked the reversal; waiting for `inventory` | yes |
| `excluded` | "Excluído na balança": reversed, or nothing to reverse | yes |
| `kept` | "Mantido no sistema" | no |
| `returned` | back at the scale | no |

`outcome`: `pending`, `reversed_in_review`, `not_in_stock`, `already_reversed`, `kept`, `returned` (and B2's `reversed_by_system`, `returned_reposted`). Each change appends to the episode's history (`weighing.ticket_scale_removal_events`): `detected`, `to_review`, `reversal_requested`, `reversed`, `excluded`, `kept`, `returned`, `reason_set`, `reason_changed`, with the actor (`user`, `system`, `integration`) and, for a reason, the reason before and after (AC-90).

**A ticket held by its episode** (`open`, `in_review`, `reverting`, `excluded`) never enters the stock (AC-63): the stock job, the rollout reposts and the alerts skip it, `repost` and the plain `revert` (`POST /tickets/{id}/revert`; the reversal goes through the review's "Estornar") answer 422 `ticket_removed_at_scale`, and a correction (`PATCH /tickets/{id}`) answers the same 422 (user decision F1 (b), 2026-12-03: "Corrigir ticket" first keeps the ticket, with its reason, then corrects it). A scale resend (`POST /tickets`) is still applied as today, without asking the stock.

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
| `weighing.scales.auto_resolve_since`, `auto_resolve_enabled_by_user_id`, `presence_first_accepted_at` | the automatic mode (stored, no route yet) and the scale's first accepted report |

Both tables are exported with the company (`balanca/exclusoes_na_balanca_dos_tickets.csv`, `balanca/historico_das_exclusoes_na_balanca.csv`).
