# weighing: tickets deleted at the scale

The scale program deletes a ticket's row. The automation reports what it sees (present or not) and the system shows an alert on the ticket; it removes or changes nothing by itself. A user can remove, correct, or keep the ticket ("Manter no sistema"). Applies to a ticket of any age. Contract: `docs/adr/0008-ticket-removed-at-scale.md`.

## Presence report

`PUT /scales/{scale_id}/tickets/{external_id}/presence`, body `{ "present", "observed_at", "removed_at_scale_at"? }`, answer `204`. Owner or `ticket:create`. `ReportScalePresenceUseCase`.

- **Path.** `external_id` is one percent-encoded segment, decoded once by the router (`%252F` stays `%2F`), and validated like the import's `external_id` (trimmed, 1 to 200 characters, no control character): otherwise 422 `invalid` on `external_id`, before any lookup. An unencoded `/` adds a segment and reaches no route (the app's 404 `not_found`).
- **Isolation, in order.** The scale by `(company_id of the key, scale_id)` and not removed: another company's, a missing, and a removed scale all answer the same 404 `not_found`. Only then the ticket by `(company_id, scale_id, external_id)`: none is 404 `scale_ticket_not_found`; one removed in the system is 409 `ticket_conflict`.
- **Body.** `present` and `observed_at` (ISO 8601 with an offset) are required (422 `invalid` otherwise). A year 0001 or 9999 is `invalid`. More than 5 minutes ahead of the server is 422 `clock_skew`; up to 5 minutes ahead is clamped to the server's clock. `t` (the clamped time, cut to microseconds) earlier than the ticket's `created_at` minus 5 minutes is 422 `invalid` on `observed_at`. `removed_at_scale_at` is only with `present: false`, and must be after that floor, at most 5 minutes after the raw `observed_at`, and at most 5 minutes after the server's now.
- **Order.** The ticket keeps `last_presence_observed_at`. A report with `t` less than or equal to it changes nothing (204). Every accepted report moves it, in the same transaction.
- **Episodes** (`weighing.ticket_scale_removals`, at most one not returned per ticket):

  | Latest episode | `present: false` | `present: true` |
  |---|---|---|
  | none, or returned | opens an episode (alert); publishes `TicketRemovedAtScaleDetected` if allowed | only the mark moves |
  | open | only the mark moves | `returned_at = t` (alert cleared) |
  | kept | only the mark moves (the person decided) | `returned_at = t` (a later delete opens a new episode) |

- **Atomicity.** One transaction: `SELECT ... FOR UPDATE` of the ticket row, the decision (`Ticket::report_presence`), the mark (`UPDATE ... WHERE last_presence_observed_at IS NULL OR < t`, `rows_affected` must be 1), the episode, `scale_removal_notified_at`, the outbox event and the audit record. A unique violation on `ticket_scale_removals_*` rolls back, rereads, and decides again (up to 3 attempts, then 409 `conflict`). A report never changes `version`, the ticket's data, `corrections`, the stock, or `last_sent_fingerprint`.
- **Limits.** At most 5 episodes opened per ticket in 24 hours, counted by the episodes' `created_at` (server clock): the 6th is 429 `scale_removal_limit`, nothing changes. The WhatsApp event is published only when `scale_removal_notified_at` is `NULL` or more than 24 hours old (the value is then set to now). 60 reports per minute per key are limited by `app` (see `app/docs/middleware.md`).
- **Audit.** `weighing.ticket.scale_removal_detected` and `weighing.ticket.scale_return_detected` (by the integration key), each with the episode before and after, no `personal_fields`, `subject_ids` the partners linked to the ticket's participants (read just before the transaction). A report that changes nothing writes no record.
- **Log.** One `tracing` line per report with ids only and `outcome`: `opened`, `notification_suppressed` (opened without a message), `returned`, `kept_noop`, `moved`, `ignored_order`, `limited_episodes`, `refused_floor`, `refused_clock_skew`, `refused_invalid`, `refused_removed`, `ticket_not_found`, `failed`; plus `clamped`. `limited_rate` is logged by `app`.

## Manter no sistema

`POST /tickets/{id}/scale-removal/keep`, no body, answers the ticket. Owner or `ticket:update`, users only (an integration key is 403). `KeepScaleRemovalUseCase` sets `kept_at` and `kept_by_user_id` on the open episode through the aggregate's `version` check (a concurrent change is 409 `conflict`; an alert that came back meanwhile is 409 too). Without an open episode: 422 `scale_removal_not_open`. Audit `weighing.ticket.scale_removal_kept`. Removing the ticket keeps its episodes as history; a purge deletes them (cascade).

## Reads

`GET /tickets` and `GET /tickets/{id}` carry `scale_removal` and `scale_removals` (see `docs/tickets.md`). `GET /tickets?removed_at_scale=true` keeps the tickets with an episode neither kept nor returned, written as an `EXISTS`, so a ticket appears once.

## Table

`weighing.ticket_scale_removals`: `id`, `ticket_id` (FK, `ON DELETE CASCADE`), `detected_at`, `removed_at_scale_at`, `kept_at`, `kept_by_user_id` (no FK; set exactly when `kept_at` is), `returned_at`, `created_at`. Constraints: `ticket_scale_removals_detected_key` (unique `(ticket_id, detected_at)`), `ticket_scale_removals_open_key` (unique `(ticket_id)` where `returned_at IS NULL`), `ticket_scale_removals_unkept_idx` (partial, for the filter), `..._kept_check`, `..._returned_check`, `..._kept_after_detected_check`. Production rolls a mistake forward: the down file is for local and test use.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `scale_ticket_not_found` | 404 | Este ticket da balança não está no sistema. | no ticket with that `external_id` in the scale |
| `clock_skew` | 422 | O relógio do computador da balança está adiantado. Acerte a data e a hora do Windows. | `observed_at` more than 5 minutes ahead of the server |
| `scale_removal_not_open` | 422 | Este ticket não tem alerta de exclusão na balança aberto. | `keep` without an open episode |
| `scale_removal_limit` | 429 | Este ticket mudou muitas vezes na balança hoje. Tente novamente mais tarde. | a 6th episode in 24 hours |

The others are the kernel's: 404 `not_found` (the scale), 409 `ticket_conflict` (the ticket was removed in the system), 409 `conflict`, 422 `invalid`, 429 `too_many_requests` (from `app`).
