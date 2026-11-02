# ADR 0008: Tickets removed at the scale (the alert contract)

**Status:** approved for build (2026-10-29): QA [Security] (after M-1 to M-3, L-1 to L-4, N-1 to N-3) and Database Architect (after E1 to E5); not built · **Author:** Software Architect · **Spec:** [scale app, slice 3](../product/features/scale-app.md#ticket-removed-at-the-scale-slice-3-d6-user-decision-2026-10-29) (AC-48 to AC-57; SA-16, this ADR; SA-17, SA-18 PO proposals; SA-19 user 2026-10-29) · **Detection on the app's side:** [ADR 0006, Decision 16](0006-scale-desktop-app.md#decision-16-tickets-removed-at-the-scale-and-the-change-log-slice-3) · **Module:** `weighing` (plus a subscriber in `notification`, screens in the frontend) · **Docs it changes when built:** `backend/crates/weighing/docs/{scales-and-import,tickets,integration}.md`, `backend/crates/notification/CLAUDE.md`

## Context

The scale program deletes a ticket's row; it has no cancelled column. The user decided (2026-10-29) that the system **shows an alert** on a sent ticket that disappeared at the scale, and **removes or changes nothing by itself**. The person removes, corrects, or keeps the ticket on the system's screens. SA-19 (user, 2026-10-29): the alert applies to a sent ticket of any age. The app detects the delete (ADR 0006, Decision 16). The system needs a way to receive that fact, store it, show it, and notify the scale's responsible once.

Constraints: the scale automation authenticates with an integration key of the company that carries a fixed list of permissions, `ticket:create` today (`auth/docs/integration-keys.md`). The import `POST /tickets` is idempotent by `event_id` and must not change for this (spec, Out of scope). Alerts already go to the scale's `responsible_user_id` by WhatsApp through `notification` (`weighing/docs/stock.md`, Alerts).

## Options

- **A. A flag on `POST /tickets`.** Rejected. The app would have to send a full body for a ticket it can no longer read, and it would mix the import's content idempotency with a presence fact.
- **B. Two calls, "removed" and "back".** Works. But two instances or a retried old call can arrive out of order, and nothing then says which call is the latest.
- **C. One idempotent presence report per ticket, ordered by the time it was observed** (chosen). The app reports what it saw: present or not, and when. The system derives the alert from the sequence of reports.

## Decision

### The route

`PUT /scales/{scale_id}/tickets/{external_id}/presence`

- `external_id` is the scale's ticket id as sent in `POST /tickets`, percent-encoded in the path (L-4):
  - The app percent-encodes **every** path segment (`scale_id` and `external_id`), including `/`, `%`, `.` and spaces.
  - The server decodes the segment **once** (a `%252F` stays the text `%2F`, it is never decoded again), and matches routes on the raw segments, so an encoded `/` cannot add a segment.
  - After decoding: 1 to 200 characters, no control character and no NUL (U+0000 to U+001F, U+007F). Otherwise 422 `invalid` on `external_id`, before any lookup. (200 is the bound of `event_id`. The Backend Engineer confirms that the import accepts no longer `external_id`; if it does, both get the same bound.)
  - Tests: `..`, `%2e%2e`, `%2F`, `%252F`, `%00`, a control character, 201 characters, non-ASCII text; and routing tests that `.../tickets/a%2Fb/presence` reaches this route with `external_id` = `a/b`, and that no encoded form reaches another route.
- **Isolation, in this order:**
  1. The scale is checked first by `(company_id of the key, scale_id)`, not removed. A scale of another company, a scale that does not exist, and a removed scale all get the **same** 404 `not_found` (same body and headers, and no lookup of the ticket), so the answer never tells whether another company's scale exists.
  2. Only then is the ticket looked up by `(company_id, scale_id, external_id)`. Never by `external_id` alone, and never by `scale_id` without `company_id`.
- **Who can:** owner or `ticket:create`, the same permission the import uses. No new permission: the caller is the same automation, and a key that can already overwrite a ticket's data through the import gains nothing more by raising an alert. QA [Security] reviews this reuse. If a separate permission is wanted later, it is an additive change to the catalog.
- **Body:**
  ```json
  { "present": false, "observed_at": "2026-10-29T14:20:05-03:00", "removed_at_scale_at": "2026-10-29T14:18:40-03:00" }
  ```
  - `present` (bool, required): what the app saw at the scale.
  - `observed_at` (ISO 8601 **with** an offset, required): when the app confirmed it, by the scale PC's clock. The server checks it in this order:
    1. Without an offset, or with the year 0001 or 9999 (default or sentinel values): 422 `invalid` on `observed_at`.
    2. **Future (L-2, M-3, N-3):** more than 5 minutes after the server's `now` is 422 `clock_skew`, and nothing changes. Up to 5 minutes ahead, the server **clamps** it to its own clock, as `t = min(observed_at, now)`. Only `t` is stored or compared, so no mark ever passes the server's `now`. **`t` is truncated to microseconds** (the precision of `TIMESTAMPTZ`) before any comparison and before it is written (E2), so a value compared in Rust and the value read back from the database are always equal; `removed_at_scale_at` is truncated the same way.
    3. **Floor (M-3, N-1):** `t` earlier than the ticket's `created_at` (when the system first received it) minus 5 minutes is 422 `invalid` on `observed_at`. A ticket cannot be seen missing before it existed in the system; the 5 minutes absorb a small difference between the PC's and the server's clocks.
  - `removed_at_scale_at` (ISO 8601 **with** an offset, optional, only with `present: false`): the scale's own delete time (BJ: `TicketsLog.DataAlteracao`). Absent when the delete was detected by absence only. With `present: true`, it is 422 `invalid` on `removed_at_scale_at`. When present (L-1), it must be:
    - not the year 0001 or 9999;
    - not earlier than the floor, the ticket's `created_at` minus 5 minutes (N-1);
    - not later than `observed_at` plus 5 minutes of tolerance (both times come from the same PC clock; the tolerance covers a log row written while the delete commits). It is compared with the raw `observed_at`, before the clamp;
    - not later than the server's `now` plus 5 minutes (N-2).

    Otherwise 422 `invalid` on `removed_at_scale_at`. The app does not send a value that fails these checks; it leaves the field out (ADR 0006, Decision 16).
- **Answer:** `204` in every accepted case, including a repeat and a report that changed nothing. The app needs no body.

### What a report does

The ticket keeps one **presence mark**, `last_presence_observed_at`: the `t` of the last accepted report (M-1). It also keeps a list of **scale removals** (episodes), each with: `detected_at` (the `t` of the report that opened it), `removed_at_scale_at`, `kept_at`, `kept_by_user_id`, `returned_at` (the `t` of the report that closed it). At most one episode per ticket is **not returned**. That episode is **open** (the alert is shown) or **kept** (the person chose "Manter no sistema").

| Latest episode | `present: false` | `present: true` |
|---|---|---|
| none, or returned | **opens a new episode** (the alert); publishes `TicketRemovedAtScaleDetected` | nothing |
| open | nothing (only the mark moves forward) | `returned_at` = `t`: the alert is cleared; history "Voltou na balança em {data}" (AC-54) |
| kept, not returned | nothing: the person already decided (AC-55) | `returned_at` = `t`: so a later delete opens a new episode (AC-55, "unless it appears and disappears again") |

- **Order (M-1):** a report whose `t` is **less than or equal to** `last_presence_observed_at` is answered 204 and changes nothing (a tie is ignored too, so the first of two reports with the same time wins). **Every** accepted report sets `last_presence_observed_at = t` in the same transaction, in every row of the table, including a `present: true` with no episode and a `present: false` on an open episode. A retried old report, or a second instance that is behind, can then never undo a newer fact, even when no episode exists yet. The mark starts as `NULL`: the first report is compared only with the floor.
- The checks run in this order: path, isolation, body and floor, order, then the table above.
- **Atomicity (E1).** One report is one transaction. It holds: the read of the mark, the 24-hour episode count, the episode written (opened or closed), `scale_removal_notified_at`, the event in the outbox, and the audit record. Two reports for the same ticket must not both pass the order check. The Backend Engineer picks one of two equivalent forms:
  - `SELECT ... FROM weighing.tickets WHERE id = $1 FOR UPDATE` at the start, then the checks and the writes; or
  - a conditional `UPDATE weighing.tickets SET last_presence_observed_at = $t [, scale_removal_notified_at = ...] WHERE id = $1 AND (last_presence_observed_at IS NULL OR last_presence_observed_at < $t)`: `rows_affected = 0` means the report lost the order and is answered 204 with nothing written. The count and the episode come after it, in the same transaction.

  A unique violation (SQLSTATE `23505`) on the episode table (a concurrent opening, or the same `(ticket_id, detected_at)`) is a race, not a 500: the transaction is rolled back, the ticket is read again, and the report is evaluated once more, which answers 204 or the right error.
- **No version bump (E1).** The report does **not** increment `weighing.tickets.version`: its `UPDATE` touches only `last_presence_observed_at` and `scale_removal_notified_at`, and it writes the episode row directly, outside the aggregate's save. So a user's correction or `keep` in progress never fails with a version conflict because of a report. `keep` is a user action on the aggregate and uses the normal `version` check (Concurrency in `backend/docs/database.md`).
- **Nothing else changes** (AC-49): not the ticket's data, `corrections`, `stock_status`, its stock request, nor `last_sent_fingerprint`. `POST /tickets` is unchanged. When a ticket comes back changed, the app sends `present: true` ahead of the new version, as **send priority, not a barrier** (amended 2026-10-29): a stuck report (no route, 429, `clock_skew`) never holds the import. If the new version arrives first, `POST /tickets` applies it as usual (it does not look at the episode), and the alert stays open until the report arrives. The two are independent, and the report is ordered by `observed_at`.
- A ticket already **removed in the system** answers 409 `ticket_conflict`, like the import. No episode is opened (AC-57).

### The person's answer: "Manter no sistema"

`POST /tickets/{id}/scale-removal/keep`, no body: owner or `ticket:update`, users only (like `update`). Only for a ticket with an **open** episode; otherwise 422 `scale_removal_not_open`. It sets `kept_at` and `kept_by_user_id`. The alert is cleared, and the history shows "Mantido no sistema por {nome} em {data}". The other actions are the existing ones, with their permissions and rules (AC-51, AC-53): remove (`ticket:delete`, blocked by `ticket_in_stock`), correct (`update`), `revert`. Removing the ticket keeps its episodes as history. Purging deletes them (cascade).

### Responses and filters

- Ticket (`GET /tickets/{id}` and each row of `GET /tickets`) gains `scale_removal`. It is `null`, or the episode that is not returned: `{ "status": "open" | "kept", "detected_at", "removed_at_scale_at", "kept_at", "kept_by_user_id", "kept_by_name" }`. The frontend shows the banner (AC-52, AC-53) and the list mark only for `"open"`.
- `GET /tickets/{id}` also gains `scale_removals`: every episode, oldest first, for the history lines (detected, kept, back).
- `GET /tickets` gains the filter `removed_at_scale=true`: tickets not removed that have an open episode ("Excluído na balança", AC-50).
- Visible to `ticket:read` (AC-51). `kept_by_name` comes through the same user lookup as a correction's `user_name` (`null` for a removed or former member; L-3).

### Limits (M-2)

These numbers are proposed starting values; they are adjusted with the volume metric after the pilot (one scale, 67 deletes in its whole history).

- **Rate limit per key and route:** 60 reports per minute per integration key on this route, applied by `app` like the other limits. Above it, 429 `too_many_requests` ("Muitas tentativas. Tente novamente mais tarde.") with `Retry-After`, and nothing is written. The app sends one request at a time, so it does not reach this limit in normal use.
- **Episodes per ticket:** at most **5 episodes opened per ticket in 24 hours** (rolling, counted by the episodes' `created_at`, the server's clock, never by the PC's `detected_at`; E3). A report that would open a 6th is answered 429 `scale_removal_limit` ("Este ticket mudou muitas vezes na balança hoje. Tente novamente mais tarde."). Nothing changes, and the mark does not move. The app keeps the report pending and retries it every hour; it is accepted once the oldest of the 5 is more than 24 hours old.
- **WhatsApp per ticket:** at most **1 per ticket every 24 hours**. The ticket keeps `scale_removal_notified_at`. When an episode opens, the event is published only if that value is `NULL` or more than 24 hours old, and in the same transaction the value is set to `now`. An episode opened inside the 24 hours is still shown on the screens (banner, mark, filter); only the message is not sent again.
- **Volume metric:** the usecase logs one structured line per report, with ids only: company, scale, ticket, and the outcome (`opened`, `returned`, `kept_noop`, `ignored_order`, `clamped` (up to 5 minutes), `refused_floor`, `refused_clock_skew`, `refused_invalid`, `limited_rate`, `limited_episodes`, `notification_suppressed`). It never logs names or plates. `backend/docs` documents no metrics stack, so SRE decides how these lines become a counter and an alert threshold (for example, more than 20 episodes opened by one scale in a day).

### Notification

`TicketRemovedAtScaleDetected` is published in the same transaction that opens an episode (outbox), at most once per ticket every 24 hours (Limits). Payload: `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `ticket_id`, `scale_code`. `notification` adds a subscriber, `send_scale_removal_alert` (`System`). It uses the same recipients and channel as `TicketsAwaitingStockDetected`: the responsible if still a member, else the owners, by WhatsApp. The text is AC-52's: "O ticket {código} da balança {nome} foi excluído na balança e continua no sistema." A notification already sent is never recalled (AC-54).

### Storage

A new table `weighing.ticket_scale_removals`, a child of the Ticket aggregate. It is loaded with the ticket for the responses; it is written by the report directly (E1) and by `keep` through the aggregate's save:

| Column | Type |
|---|---|
| `id` | `UUID` PK |
| `ticket_id` | `UUID` FK → `weighing.tickets`, `ON DELETE CASCADE` |
| `detected_at`, `created_at` | `TIMESTAMPTZ NOT NULL` |
| `removed_at_scale_at`, `kept_at`, `returned_at` | `TIMESTAMPTZ NULL` |
| `kept_by_user_id` | `UUID NULL`, **no FK** (users belong to `auth`, as a correction's `user_id`); `CHECK` `ticket_scale_removals_kept_check`: set exactly when `kept_at` is set |

`weighing.tickets` gains two nullable columns: `last_presence_observed_at TIMESTAMPTZ NULL` (M-1) and `scale_removal_notified_at TIMESTAMPTZ NULL` (M-2). Both are additive and have no backfill. Neither is part of the fingerprint or of the import's data.

Constraints and indexes (E4, E5; names from the Database Architect's migration, `inbox/scale-removal-migration/`):
- `ticket_scale_removals_detected_key`, `UNIQUE (ticket_id, detected_at)`: one episode per ticket and moment; it also serves the 24-hour count. It replaces the plain index on `(ticket_id, detected_at)`.
- the partial unique index `ticket_scale_removals_open_key` on `(ticket_id) WHERE returned_at IS NULL`, so at most one episode per ticket is not returned;
- the partial index `ticket_scale_removals_unkept_idx` on `(ticket_id) WHERE returned_at IS NULL AND kept_at IS NULL`, for the list filter. The filter `removed_at_scale=true` is written as `EXISTS (SELECT 1 FROM weighing.ticket_scale_removals r WHERE r.ticket_id = t.id AND r.returned_at IS NULL AND r.kept_at IS NULL)`, never as a join, so a ticket appears once;
- `ticket_scale_removals_returned_check`, `CHECK (returned_at IS NULL OR returned_at >= detected_at)`, and `ticket_scale_removals_kept_after_detected_check`, `CHECK (kept_at IS NULL OR kept_at >= detected_at)` (E5). There is deliberately no check between `kept_at` and `returned_at`;
- **no index** on the two new columns of `weighing.tickets`: they are read only with the ticket, by its primary key.

**Migration.** One file, additive, with `SET lock_timeout = '5s'`: the new table with its constraints and indexes, and **one** `ALTER TABLE weighing.tickets` that adds both nullable columns (no default, no backfill, so no table rewrite). Its down file drops them, for local and test use; **in production a mistake is fixed forward** with a new migration (see Reversibility). The build also updates:
- `migration_tests`: up, down, up again; the `CHECK`s and the unique keys refuse what they must (a second open episode, a duplicate `(ticket_id, detected_at)`, `returned_at` or `kept_at` before `detected_at`);
- `backend/crates/weighing/docs/tickets.md` (the Tables section: the new table and the two columns);
- `data_export`: the new table is exported with the tickets of the company, and the two new columns with the ticket.

### Audit

One `ActionPerformed` per change: `weighing.ticket.scale_removal_detected`, `weighing.ticket.scale_return_detected` (both by the integration key), and `weighing.ticket.scale_removal_kept` (by the user). Each carries the episode before and after. They have no free text, so `personal_fields` is empty. `kept_by_user_id` follows the correction's actor pattern (L-3): the user is the record's actor, and the id in the episode is not a `personal_field` and not a `subject_id`. When the user stops being a member, the id stays and `kept_by_name` is answered `null`, as a correction's `user_name`. `subject_ids` lists the partners linked to the ticket's participants, as the other ticket records do. A report that changes nothing writes no record.

### Errors

| Code | Status | Message | When |
|---|---|---|---|
| `not_found` | 404 | (existing) | the scale does not exist, belongs to another company, or is removed: one identical answer for all three (Isolation) |
| `scale_ticket_not_found` | 404 | Este ticket da balança não está no sistema. | no ticket with that `external_id` in the scale (never received, or purged) |
| `ticket_conflict` | 409 | (existing) Este ticket foi removido do sistema e não pode ser recebido de novo. | the ticket was removed in the system |
| `invalid` | 422 | (existing) | a missing or bad field: `external_id` in the path, `observed_at` (no offset, sentinel year, below the floor), `removed_at_scale_at` (see the body) |
| `clock_skew` | 422 | O relógio do computador da balança está adiantado. Acerte a data e a hora do Windows. | `observed_at` more than 5 minutes after the server's `now` (N-3) |
| `too_many_requests` | 429 | (existing) Muitas tentativas. Tente novamente mais tarde. | above the rate limit per key on this route |
| `scale_removal_limit` | 429 | Este ticket mudou muitas vezes na balança hoje. Tente novamente mais tarde. | a 6th episode for the ticket in 24 hours |
| `scale_removal_not_open` | 422 | Este ticket não tem alerta de exclusão na balança aberto. | `keep` without an open episode |

### What the app does with the answers (for ADR 0006, Decision 5)

| Answer | App |
|---|---|
| 204 | `done` |
| 404 `scale_ticket_not_found`, 409 `ticket_conflict` | the app's record of the ticket is closed: it is no longer watched, and it is counted on the status screen, not as an error (AC-55, AC-57) |
| 401, 403 | the whole queue pauses, as for the import |
| 404 `not_found` | **not** a pause (amended 2026-10-30): the presence reports are held, the whole presence lane, and retried after 1 hour; the import keeps running. The router answers an unknown route with this same 404 `not_found` body (confirmed in R1), so on this route it cannot tell a missing scale from a server without the route. A scale that really is missing, of another company, or removed is detected by the import, whose route exists in every backend version: `POST /tickets` answers 404 `not_found` and pauses the queue as before |
| 422 `invalid` | `failed`, shown: a defect, never retried by itself. On `observed_at` below the floor the status screen also points at the PC's clock (ADR 0006, Decision 16) |
| 422 `clock_skew` | kept pending (not `failed`); the status screen shows the clock warning (ADR 0006, Decision 16); retried after 1 hour with a new `observed_at` read from the clock then, so it passes once the clock is fixed |
| 429 `too_many_requests`, 429 `scale_removal_limit` | kept pending; retried after `Retry-After`, or after 1 hour for `scale_removal_limit`; the same body each time |
| 5xx, timeout, no link | retried with the queue's backoff; the same body each time, which is safe because the report is idempotent and ordered by `observed_at` |
| 405 (with or without the body, e.g. `method_not_allowed`), 404 without the API's error body | the server does not have the route yet: held and retried after 1 hour, as 404 `not_found` (see Sequencing) |

## Consequences

- **Good:** one route, idempotent and order-safe (one mark per ticket, ties ignored, never past the server's clock), bounded by rate, episode and message limits, with no `event_id` needed. The import does not change. The alert's whole life (detected, kept, back, detected again) is a history the screens can show. Two app instances, or a late retry, cannot reopen an alert the person kept.
- **Costs:** a new table and three audit actions in `weighing`, one subscriber in `notification`, a banner, mark, filter and button in the frontend, and one more kind of queue item in the app.
- **Reversibility:** the route and the table are additive. In production the migration's down is not run: a problem is fixed forward with a new migration, because dropping the table would lose the episodes' history (the down file exists for local and test use). Turning the feature off means the app no longer sends reports; existing episodes remain readable history.

## Points to confirm in the build

- The answer on a lost concurrency race (a user's correction and a report on the same ticket at the same time): the Backend Engineer confirms what the existing usecases answer. The app treats it as retryable.
- ~~What the router answers for an unknown route~~ Answered in R1 (2026-10-30): 404 with the body `not_found`, and 405 with `method_not_allowed`. The answers table treats both as "no route yet" on the presence route (above), so a newer app never pauses the import because of an older backend.
- **`%2F` through the real proxy:** the routing tests run against the backend directly, but a reverse proxy or load balancer in front of it may decode `%2F`, normalize `..`, or reject encoded slashes. DevOps tests `PUT .../tickets/a%2Fb/presence` and `.../tickets/%2e%2e/presence` through the production proxy chain (staging), and checks that `external_id` arrives as `a/b` and `..` in the same route. If the proxy decodes or refuses them, its configuration is fixed (pass the raw path) before the app version that sends reports is released.

## Sequencing and owners

| # | Owner | Change | Starts after |
|---|---|---|---|
| R1 | Backend Engineer | `weighing`: entity, table and migration, `ReportScalePresenceUseCase`, `KeepTicketUseCase`, routes, responses, filter, event, audit, docs; `openapi.json` | this contract approved; migration reviewed by Database Architect |
| R2 | Backend Engineer | `notification`: the subscriber and its message | R1's event (same PR or the next) |
| R3 | Frontend Engineer | ticket banner (AC-52, AC-53), list mark and filter (AC-50), "Manter no sistema", history lines | the contract (against `openapi.json`), in parallel with R1 |
| S3-a | Desktop Application Engineer A | the presence item in the queue, the answers table above, percent-encoding of every segment, the clock warning | ADR 0006, Decision 16; a fake API until R1 |
| Review | QA [Security] | the reuse of `ticket:create`; isolation and the path tests (L-4); the limits (M-2); no personal data in the new audit records or log lines | R1 |

The backend (R1, R2) is deployed before the app version that sends reports (DevOps). The app also tolerates the reverse order, a rollback of the backend, or a proxy without the route: reports are held for an hour at a time (404 `not_found` and 405 rows of the answers table) and the import is never paused by them. The backend's route fallback does not change (a distinct code would not help against an older backend, which is the case to tolerate).

## Decisions needed

- Approve this contract (Maestro, then the user if the Maestro asks): route, permission reuse, "Manter no sistema" (SA-18) as a stored episode.
- SA-17 (two checks) now applies only to a delete detected by absence alone; with a `EXCLUSÃO` log row the delete is confirmed in one cycle (ADR 0006, Decision 16). The PO aligns AC-48.
