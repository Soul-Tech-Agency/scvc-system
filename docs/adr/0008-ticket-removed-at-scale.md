# ADR 0008: Tickets removed at the scale (the alert contract)

**Status:** approved for build (2026-10-29): QA [Security] (after M-1 to M-3, L-1 to L-4, N-1 to N-3) and Database Architect (after E1 to E5); not built (R1+R2, R3 on unintegrated branches); **[Delta 1](#delta-1-2026-12-03-automatic-reversal-review-queue-reconciliation-changed-tickets) proposed 2026-12-03: automatic reversal or review queue, reverses "change nothing by itself"** · **Author:** Software Architect · **Spec:** [scale app, slice 3](../product/features/scale-app.md#ticket-removed-at-the-scale-slice-3-d6-user-decision-2026-10-29) (AC-48 to AC-57; SA-16, this ADR; SA-17, SA-18 PO proposals; SA-19 user 2026-10-29) · **Detection on the app's side:** [ADR 0006, Decision 16](0006-scale-desktop-app.md#decision-16-tickets-removed-at-the-scale-and-the-change-log-slice-3) · **Module:** `weighing` (plus a subscriber in `notification`, screens in the frontend) · **Docs it changes when built:** `backend/crates/weighing/docs/{scales-and-import,tickets,integration}.md`, `backend/crates/notification/CLAUDE.md`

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
- **Who can:** owner or `ticket:create`, the same permission the import uses. No new permission: the caller is the same automation, and a key that can already overwrite a ticket's data through the import gains nothing more by raising an alert. QA [Security] reviews this reuse. If a separate permission is wanted later, it is an additive change to the catalog. *(Amended 2026-12-31: a person who isn't an owner also needs `manual_ticket:manage`, as in the import, because "returned" lets a held ticket enter the stock.)*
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
- **No version bump (E1)** (amended by §R20: opening an episode bumps version). The report does **not** increment `weighing.tickets.version`: its `UPDATE` touches only `last_presence_observed_at` and `scale_removal_notified_at`, and it writes the episode row directly, outside the aggregate's save. So a user's correction or `keep` in progress never fails with a version conflict because of a report. `keep` is a user action on the aggregate and uses the normal `version` check (Concurrency in `backend/docs/database.md`).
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
| 404 `not_found` (since 2026-12-01 also 404 `route_not_found`, amended 2026-12-10) | **not** a pause (amended 2026-10-30): the presence reports are held, the whole presence lane, and retried after 1 hour; the import keeps running. The router answers an unknown route with this same 404 `not_found` body (confirmed in R1), so on this route it cannot tell a missing scale from a server without the route. A scale that really is missing, of another company, or removed is detected by the import, whose route exists in every backend version: `POST /tickets` answers 404 `not_found` and pauses the queue as before |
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
- ~~What the router answers for an unknown route~~ Answered in R1 (2026-10-30): 404 with the body `not_found`, and 405 with `method_not_allowed` (since 2026-12-01 404 `route_not_found`, see Amendment 2026-12-10). The answers table treats both as "no route yet" on the presence route (above), so a newer app never pauses the import because of an older backend.
- **`%2F` through the real proxy:** the routing tests run against the backend directly, but a reverse proxy or load balancer in front of it may decode `%2F`, normalize `..`, or reject encoded slashes. DevOps tests `PUT .../tickets/a%2Fb/presence` and `.../tickets/%2e%2e/presence` through the production proxy chain (staging), and checks that `external_id` arrives as `a/b` and `..` in the same route. If the proxy decodes or refuses them, its configuration is fixed (pass the raw path) before the app version that sends reports is released.

## Sequencing and owners

| # | Owner | Change | Starts after |
|---|---|---|---|
| R1 | Backend Engineer | `weighing`: entity, table and migration, `ReportScalePresenceUseCase`, `KeepTicketUseCase`, routes, responses, filter, event, audit, docs; `openapi.json` | this contract approved; migration reviewed by Database Architect |
| R2 | Backend Engineer | `notification`: the subscriber and its message | R1's event (same PR or the next) |
| R3 | Frontend Engineer | ticket banner (AC-52, AC-53), list mark and filter (AC-50), "Manter no sistema", history lines | the contract (against `openapi.json`), in parallel with R1 |
| S3-a | Desktop Application Engineer A | the presence item in the queue, the answers table above, percent-encoding of every segment, the clock warning | ADR 0006, Decision 16; a fake API until R1 |
| Review | QA [Security] | the reuse of `ticket:create`; isolation and the path tests (L-4); the limits (M-2); no personal data in the new audit records or log lines | R1 |

The backend (R1, R2) is deployed before the app version that sends reports (DevOps). The app also tolerates the reverse order, a rollback of the backend, or a proxy without the route: reports are held for an hour at a time (404 `not_found` and 405 rows of the answers table) and the import is never paused by them. The backend's route fallback does not change (a distinct code would not help against an older backend, which is the case to tolerate) (it changed on 2026-12-01, see Amendment 2026-12-10).

## Decisions needed

- Approve this contract (Maestro, then the user if the Maestro asks): route, permission reuse, "Manter no sistema" (SA-18) as a stored episode.
- SA-17 (two checks) now applies only to a delete detected by absence alone; with a `EXCLUSÃO` log row the delete is confirmed in one cycle (ADR 0006, Decision 16). The PO aligns AC-48.

## Delta 1 (2026-12-03): automatic reversal, review queue, reconciliation, changed tickets

**Status:** approved as a design by the user (2026-12-03 ~10:50) with the adjustments of [Revision 1](#revision-1-2026-12-03-the-users-approval-and-four-adjustments) and the decisions of [Revision 3](#revision-3-2026-12-03-deletion-reason-every-change-updates-the-ticket-discounts-and-the-fee-table), which win where they differ; proposed by the Software Architect (2026-12-03). It **reverses** the user decision of 2026-10-29 ("alert only, change nothing by itself") at the user's request of 2026-12-03. Needs the answers to Q-S1 to Q-S8 below; then Database Architect (storage), QA [Security] (the new route, an automatic stock change by an integration key's fact), Code Reviewer. The spec is updated in parallel by the PO (`agent/po-scale`); this delta fixes only the mechanism. Past-data query: [`backend/crates/weighing/docs/queries/s1-tickets-deleted-at-scale.sql`](../../backend/crates/weighing/docs/queries/s1-tickets-deleted-at-scale.sql).

### 0. What exists today (verified in the code, 2026-12-03)

- **Production backend** (`build/first-round` @ 58ac321b): only the import `POST /tickets`. No presence route, no episode table, no alert, nothing of this ADR. R1+R2 were built on `build/scale-r1-backend` @ 4dadaea5 (2026-10-30) and R3 on `build/scale-r3-frontend` @ a00a22ae; neither was integrated (wave split of 2026-10-30; X-62 of 2026-11-27 kept the branches). Both sit on the October lineage and must be ported, not merged.
- **Scale app**: slice 3 (S3-a, S3-b) **is in the app since `scale-app-v0.1.0`** (tag published 2026-10-31). It reads, every 10 s, new tickets by `Id` cursor and `dbo.TicketsLog (Id, Operacao, DataAlteracao)` as a change feed (`EXCLUSÃO` rows of any age, read by `DataAlteracao` from the setup date); every 5 min it rescans the last 30 days by fingerprint (edits, and absence twice in a row). A confirmed delete becomes a presence report in its local queue (`presence_reports` in `balanca.db`). Against production the route answers 404/405, so the app **holds those reports and retries every hour, without pausing the import** (amendment of 2026-10-30). If v0.1.0 runs at the scale, the reports of every delete since its setup date are waiting there and arrive as soon as the route is deployed.
- **Gaps** this delta closes:
  - **G1.** A `Deleted` mark on a ticket the app has no record of is ignored (`engine.rs`, `change_mark`, `(_, None)`). So a ticket the system received before a reinstall or a lost `balanca.db`, from another integration, or deleted before the setup date, is never reported.
  - **G2.** A delete without a log row is caught only inside the 30-day window.
  - **G3.** A change at the scale reaches the system only through the import. A change of a stock field (weight, producer, product, discounts, times, direction) on a ticket in the stock answers 409 `ticket_in_stock`; the app holds it ("Desfaça o lançamento no sistema e toque em Reenviar", retried hourly) and **nothing in the system shows it**. A change older than 30 days without a log row needs "Reenviar".
  - **G4.** No automatic reversal and no review queue.

### 1. Detection

**1.1 One fact per ticket, confirmed by the app.** A delete still reaches the system only as the presence report of this ADR (idempotent, ordered by `observed_at`, rate-limited, audited). The app confirms it before sending: an `EXCLUSÃO` row plus `read_one` absent (one cycle), or absence twice (Decision 16). The system never infers a delete from a list.

**1.2 Daily reconciliation (app 0.2.0, closes G1 and G2).** A new, read-only route lists what the system holds for the scale:

`GET /scales/{scale_id}/tickets/external-ids?after={external_id}&limit={1..1000}` → `{ "data": [ { "external_id", "scale_status": "present" | "removed_at_scale" | "in_review" } ], "next": "<external_id>" | null }`, ordered by `external_id`, tickets not removed in the system. Owner or `ticket:create` (the same automation; QA [Security] reviews), with the isolation order of the presence route (scale by `(company_id, scale_id)` first, one identical 404). No names, plates, weights or dates.

Once a day (the first idle cycle after 02:00 in the setup zone, plus at start and on a "Conferir agora" button), the app pages through that list and compares it with one query on the scale, `SELECT Id FROM dbo.Tickets` (a granted column), and with its own skip rules:
- an id the system has and the app has no record of is **adopted** into the app's `tickets` table as accepted (fixes G1 for every later log mark);
- an id the system has that is not at the scale: `read_one` confirms it absent; with an `EXCLUSÃO` row in the log it is reported at once (`removed_at_scale_at` from the log), otherwise it is reported when the next reconciliation (or the 30-day rescan) finds it absent again (two checks, as AC-48);
- an id the system shows as `removed_at_scale` or `in_review` that is at the scale is reported `present: true`.

**Bulk guard (app).** If one reconciliation would report more than max(10, 5 % of the system's tickets of the scale) as absent, it reports **none**, and the status screen shows "Conferência suspensa: {n} tickets do sistema não estão no banco da balança. Confira se o aplicativo está ligado ao banco certo." The counts go to "Copiar diagnóstico". This protects against a wrong database, an emptied or restored one. The server has its own cap (§2, gates).

Why the app compares, not the server: there is no "here is my whole list" endpoint that could remove hundreds of tickets in one call; each delete stays an individual, confirmed, audited fact.

**1.3 Edits (closes G3's age gap).** The 30-day rescan stays every 5 minutes. A full rescan from the setup date runs once a day with the reconciliation (about 1,100 tickets in 14 months at the pilot scale; a page of 200 per query). The fingerprint covers every import field, weights, producer code, product code and discounts included. The optional "discount-only edit writes a log row" test (ADR 0006, fact 11) is no longer needed.

### 2. The removal episode as a state machine (system)

R1's episode (`weighing.ticket_scale_removals`) gains a `status`. At most one episode per ticket is not `returned` (unchanged rule).

| From | Event | To | Who |
|---|---|---|---|
| none / `returned` | report `present: false` | `open` | integration key (R1) |
| `open` | resolver: stock in flight (`requested`, `reversal_requested`) | `open` (waits) | System |
| `open` | resolver: gates pass, no blocking link, stock `posted` | `reverting` (publishes `TicketStockReversalRequested`, ticket `ReversalRequested`) | System |
| `open` | resolver: gates pass, no blocking link, stock `skipped`, `awaiting_links`, `rejected` or `reverted` | `excluded` | System |
| `open` | resolver: a blocking link, or a gate fails | `in_review` (reasons stored) | System |
| `reverting` | `TicketStockReversed` | `excluded` (then the links are read again: a link that appeared meanwhile moves it to `in_review` with `linked_after_reversal`; the stock stays reverted) | System |
| `reverting` | `TicketStockReversalRejected` | `in_review` (reason = the code; `insufficient_stock` is shown as "grão já consumido: vendido, comprado ou retirado") | System |
| `in_review` | "Estornar e marcar como excluído na balança" | `reverting` or `excluded`, as the resolver would, without the link check | user, `ticket:update` |
| `in_review`, `excluded` | "Manter no sistema" | `kept` (an `excluded` ticket goes back to `Reverted` in the stock; the person reposts it) | user, `ticket:update` |
| any not returned | report `present: true` | `returned` (see §6) | integration key |

- **`excluded`** = the ticket shows "Excluído na balança". It is **not** removed (`deleted_at` stays null): a removed ticket answers `ticket_conflict` forever, and this one may come back. `weighing.tickets.scale_removed_at` is set while it lasts. Every job (`RequestTicketStock`, alerts, `repost_due`) skips it as it skips removed tickets; `repost` and `PATCH` answer 422 `ticket_removed_at_scale` ("Este ticket foi excluído na balança. Use \"Manter no sistema\" antes de alterá-lo.").
- **The resolver** is `ResolveScaleRemovalsUseCase` (`System`), run every minute by `app`. Each episode in its own transaction. *(Amended 2026-12-13, as built in B2.)* The due episodes are read without a lock, in keyset pages; each ticket is saved through the aggregate: the ticket's `version` check and the episode's `returned_at IS NULL` guard refuse a stale copy as a conflict, so two instances never move one episode twice (the loser retries next minute). An automatic reversal also locks the scale's row and recounts the last 24 hours in its transaction, so two instances never pass the daily cap together.
- **Gates for the automatic path** (all of them; otherwise `in_review` with the gate as reason):
  1. the scale's `auto_resolve_since` is set (new nullable column, set by the owner on the scale; null = off, the default);
  2. the episode's `detected_at` is on or after `auto_resolve_since`, so reports held since October and older deletes are never reversed automatically (Q-S1; replaced by the three time gates of Revision 1, §R1);
  3. fewer than N automatic reversals of the scale in the last 24 hours (Q-S6, default 10); beyond it, `in_review` with `daily_cap` and one message to the owners.

### 3. "Linked": who owns which link

Only `weighing` decides; it reads the other modules through a port, never their tables.

| Link | Owner | Blocks |
|---|---|---|
| NF-e issued (`processing` or `authorized`) for the ticket's sale | `fiscal` | yes |
| Sale of the ticket (outbound, company's stock) with a contract, a fixation, or a title | `finance` | yes; a `Pending` sale without contract or title does not (Q-S8): `finance` cancels it on the reversal |
| Withdrawal of the ticket (outbound, a producer's grain) with a fee title | `finance` | yes; without a title, no (Q-S8) |
| Freight of the ticket | `finance` | yes |
| Service contract link or statement item of the ticket (drying, cleaning) | `finance` | yes |
| Harvest closing that took the ticket | `finance` | yes |
| Inbound grain already consumed (withdrawals, purchases, fixations, Funrural, transfers took the owner's balance below the ticket's weight) | `inventory` | yes: the reversal of an entry is never allowed below zero (`negative_policy` = `Never`), so `inventory` refuses it atomically with `insufficient_stock` and the episode goes to `in_review`. No pre-check is needed and no race is possible |
| The producer's purchases, contracts, fixations or Funrural in the same product and safra that did **not** consume this grain | `finance` | no by default: a producer's grain is one balance, never split by ticket (Q-S2) |

**Port.** `weighing` declares `TicketLinkDirectory { async fn links(&self, company_id: Uuid, ticket_id: Uuid) -> Result<Vec<TicketLink>, PortError> }`, with `TicketLink { kind, reference: Option<String> }` (`kind` one of `nfe`, `sale`, `withdrawal`, `freight`, `service_contract`, `harvest_closing`; `reference` a contract, NF-e or statement number, never a name). `app` implements it (`adapters/finance_ticket_link_directory.rs`) from two new public queries: `finance::ticket_commercial_links(company_id, ticket_id)` and `fiscal::active_issued_invoices_for_sales(company_id, sale_ids)`. A port error leaves the episode `open` for the next minute; it is never read as "no links".

**Race.** A link created between the port read and the reversal: `finance` already keeps a title with settlements and marks its sale or withdrawal `Reverted` for the user (Applying a movement, step 5), and the post-reversal read of §2 sends the episode to `in_review` with `linked_after_reversal`. Residual: an NF-e authorized in that window of seconds; it is then in the review queue with the stock reversed. Accepted by design, unless QA [Security] asks for more.

### 4. Changed tickets: the same path

- **Detection** stays the app's fingerprint and the import (`POST /tickets`, new `event_id`), plus the daily full rescan (§1.3).
- A scale resend that today answers 409 `ticket_in_stock` **also opens a change episode** in its own transaction: `weighing.ticket_scale_changes` (`ticket_id`, `event_id`, `fingerprint`, `fields TEXT[]`, `detected_at`, `status`, `reasons TEXT[]`, `resolved_at`, `resolved_by_user_id`). The answer stays 409 `ticket_in_stock` (the app's contract does not change), now with `Retry-After: 300`; app 0.2.0 honours it, v0.1.0 retries hourly. One not-resolved change episode per ticket: a newer fingerprint supersedes the older one (`superseded`).
- The resolver treats it as a removal: gates and links. Clean → `reverting` (the existing `revert`, `System`) → on `TicketStockReversed` → `awaiting_resend`; the app's next retry is applied by the import as "Corrigido pela balança" (the ticket is `Reverted`, so it is accepted), and in the same transaction the import, finding an `awaiting_resend` episode with that fingerprint, reposts the ticket (`System`) → `applied` (Q-S4).
- Linked → `in_review` in the "Alterações" tab with the changed field names. The person either reverts the ticket (the app's retry then applies the version, and the person reposts) or presses "Manter versão do sistema" → `declined`: the import then answers 200, unchanged, for that exact fingerprint, so the app marks it done and stops retrying (stored in the episode; a later different change opens a new episode).
- A change that moves no stock, or a ticket not in the stock, is applied as today. A removal episode wins: a ticket `excluded` supersedes its open change episode.

### 5. Idempotency and ordering

- Presence reports keep R1's order mark (`last_presence_observed_at`, ties ignored).
- The resolver's moves are conditional on the current status; `inventory`'s reversal is idempotent (an already reversed movement answers `TicketStockReversed`); `weighing.inbox` de-duplicates the answers.
- `present: true` before the reversal is published: `returned`, nothing reversed. `present: true` while `reverting`: `returned`; when `TicketStockReversed` arrives the ticket becomes `Reverted` and, the reversal having been automatic, is reposted (`System`, Q-S3).
- An import of a ticket `excluded` that arrives before its `present: true` (send priority, not a barrier): applied as today; the ticket stays excluded until the report.

### 6. A ticket that reappears

`present: true` closes the episode as `returned` in every state. `open`, `in_review`: nothing else changes. `excluded` after an **automatic** reversal: `scale_removed_at` is cleared and the ticket is reposted automatically (Q-S3, recommended (a)); after a reversal by a person: cleared, stays `Reverted`, the banner says "Voltou na balança em {data}. Relance no estoque se estiver certo."

### 7. Audit

One `ActionPerformed` per transition, no free text, `personal_fields` empty, `subject_ids` as the other ticket records: `weighing.ticket.scale_removal_detected` and `scale_return_detected` (integration key, R1); `scale_removal_reversal_requested`, `scale_removal_excluded`, `scale_removal_to_review` (with the reason codes and link kinds), `scale_change_detected`, `scale_change_to_review`, `scale_change_applied` (System); `scale_removal_kept`, `scale_removal_reverted_by_user`, `scale_change_declined` (user). The stock reversal itself keeps its own records in `weighing` and `inventory`.

### 8. Notification and the on-screen warning

- WhatsApp moves from detection to resolution (still one per ticket per 24 hours, R1's limit, same recipients): automatic → "O ticket {código} da balança {nome} foi excluído na balança. O lançamento no estoque foi estornado automaticamente."; review → "O ticket {código} da balança {nome} foi excluído na balança e precisa de revisão em Exclusões para revisar." (texts: the PO). The daily-cap gate sends one message to the owners.
- `GET /scale-reviews/summary` → `{ "removals": n, "changes": n }` for `ticket:read`. The frontend shell shows, while n > 0, "Há {n} exclusões da balança para revisar." linking to the queue (`GET /tickets?scale_review=removal|change`).

### 9. Storage (all additive)

- R1's migration as designed (the table and the two nullable columns), with, since the table is new: `status TEXT NOT NULL CHECK (status IN ('open','reverting','in_review','excluded','kept','returned'))`, `reasons TEXT[] NOT NULL DEFAULT '{}'`, `automatic BOOLEAN NOT NULL DEFAULT false`, `resolved_at TIMESTAMPTZ NULL`, `resolved_by_user_id UUID NULL` (no FK); a partial index on `(status)` for `open`, `reverting`, `in_review`.
- `weighing.tickets.scale_removed_at TIMESTAMPTZ NULL`; `weighing.scales.auto_resolve_since TIMESTAMPTZ NULL`.
- New `weighing.ticket_scale_changes` (`ON DELETE CASCADE` from the ticket; partial unique on `(ticket_id)` where not resolved).
- Notification templates (insert only). `data_export` exports the two new tables.
- **Nothing is dropped or narrowed.** No backfill, no rewrite. The behaviour change that touches production data (automatic stock reversals) is off until the owner sets `auto_resolve_since` on a scale, and never applies to episodes detected before it.

### 10. Sequencing

| # | Owner | Change | After |
|---|---|---|---|
| R1' | backend-dev | port R1+R2 (4dadaea5) onto `main`, then this delta: statuses, resolver, port and adapter, change episodes, gates, summary route, external-ids route, errors, audit; `openapi.json` | Q-S1 to Q-S8 answered; DBA on the migration |
| R3' | frontend-dev | port R3 (a00a22ae), queue with two tabs, shell warning, actions | the contract, in parallel |
| S4 | desktop | app 0.2.0: reconciliation, adoption, bulk guard, daily full rescan, `Retry-After` | the external-ids contract |
| Gate | QA [Security] | the new route, the automatic reversal by a key's fact, the gates and caps | R1' |
| Go-live | user | runs S-1 (§11), decides the past tickets, then sets `auto_resolve_since` per scale | deploy |

Deploying R1' with every scale's `auto_resolve_since` null turns the held reports into review items only (Q-S1 (a)).

### 11. Past data: the read-only comparison (S-1)

The scale's data is on the scale PC and production is in Postgres, so the comparison is done with two exports from the scale and one read-only query on production, run by the user:
1. On the scale PC the user exports the ids that still exist (`Tickets.Id`) and the `TicketsLog` `EXCLUSÃO` rows (id and time), as listed in "What to collect" below.
2. On production, `s1-tickets-deleted-at-scale.sql` (psql, `BEGIN READ ONLY ... ROLLBACK`, SELECT only, no temporary tables) takes them as psql variables with the scale's `scale_id` and the export time, and lists every ticket of the scale, not removed, received before the export, whose `external_id` is not among the live ids: code, producer, product, safra, weights, stock status, whether the log has its delete and when, every link of §3 (sale, contract, fixation, title and settled amount, NF-e, withdrawal, freight, service contract, harvest closing), the owner's balance now and after the reversals, the producer's later purchases (with contract, with Funrural), and `would_auto` (what this delta would do). A first result checks the inputs; an empty id list lists nothing.
3. Nothing is reversed: the user decides each ticket from that list (Q-S1).

**What to collect on the scale computer** (only ids, times and counts; no names, plates or weights):
- **A. The app.** Is "SCVC Balança" installed and running? From its window: the version, the date "A partir de que data", "Última leitura", the count under "Excluídos na balança"; then "Copiar diagnóstico" (no personal data) pasted into a text file. If it is not installed, what reads the scale today.
- **B. The scale program's version.** `gerenciadorpesagem.exe` → right click → Propriedades → Detalhes → "Versão do produto" (or its "Sobre" screen).
- **C. SQL Server.** In SSMS, on the scale's database: `SELECT @@VERSION;`.
- **D. Live ids** → `bj-ticket-ids.txt`. In SSMS, Query → Results to → Results to File (Ctrl+Shift+F), then run `SET NOCOUNT ON; SELECT Id FROM dbo.Tickets ORDER BY Id;`. Or in a command prompt: `sqlcmd -S .\<INSTANCIA> -d <BANCO> -E -h -1 -W -Q "SET NOCOUNT ON; SELECT Id FROM dbo.Tickets ORDER BY Id" -o C:\temp\bj-ticket-ids.txt`. Note the date and time of the export.
- **E. Deletion log** → `bj-deleted.txt`: `SET NOCOUNT ON; SELECT CAST(Id AS varchar(20)) + ';' + CONVERT(varchar(23), DataAlteracao, 126) FROM dbo.TicketsLog WHERE Operacao = N'EXCLUSÃO' ORDER BY DataAlteracao, Id;` (same way as D).
- **F. Counts**, copied as text: `SELECT COUNT(*) AS tickets, MIN(Id) AS menor_id, MAX(Id) AS maior_id FROM dbo.Tickets;` and `SELECT Operacao, COUNT(*) AS linhas, COUNT(DISTINCT Id) AS ids, MIN(DataAlteracao) AS primeira, MAX(DataAlteracao) AS ultima FROM dbo.TicketsLog GROUP BY Operacao;` (shows whether the log was ever purged).
- **G. Optional, for performance only:** the `TicketsLog` table script without data (SSMS → right click the table → Script Table as → CREATE To → New Query Window), for its keys and indexes (fact 11).
- **H. In the system:** the scale's id (Balanças screen, or the app's Configuração).

### 12. Questions for the user

- **Q-S1. Past deletions** (the reports held since v0.1.0, and the S-1 list). (a) All go to "Exclusões para revisar"; the automatic rule applies only to deletions detected after you turn it on for the scale (**recommended**: nothing old is reversed without your OK). (b) Apply the automatic rule to them too.
- **Q-S2. "Linked" for an inbound ticket.** The producer's grain is one balance, not split by ticket. (a) The ticket is linked when reversing it would take the producer's balance below zero (the grain was already sold, bought, fixed or withdrawn); a purchase that left enough balance does not block (**recommended**). (b) Any purchase, contract, fixation or Funrural of that producer in the same product and safra after the ticket blocks it (stricter; more items to review).
- **Q-S3. A ticket reversed automatically that reappears at the scale.** (a) It goes back to the stock automatically, with the history (**recommended**: what the system undid alone, it redoes alone). (b) It stays reversed; a person reposts it.
- **Q-S4. A ticket changed at the scale (weight, producer, product) already in the stock, with nothing linked.** (a) The system reverts, applies the scale's version and posts it again, recorded as "Corrigido pela balança" (**recommended**). (b) It always goes to the review queue.
- **Q-S5. The queue.** (a) One screen "Balança: para revisar" with two tabs, "Exclusões" and "Alterações" (**recommended**). (b) Only "Exclusões para revisar"; changes in a separate list.
- **Q-S6. Safety limit.** (a) At most 10 automatic reversals per scale per day; beyond it, review and a message to the owners (**recommended**: protects the stock if the scale's database is replaced or emptied). (b) No limit.
- **Q-S7. Messages for automatic reversals.** (a) One WhatsApp per ticket, as for the review items, saying the stock was reversed (**recommended**: an automatic stock change is always told). (b) Only the review items get a message; automatic ones stay in the ticket's history.
- **Q-S8. An outbound ticket whose sale or withdrawal has no price, contract or title yet.** (a) Not a link: the reversal cancels that sale or withdrawal (**recommended**). (b) Any sale or withdrawal record sends it to review.

### Revision 1 (2026-12-03): the user's approval and four adjustments

**Status:** the user approved Delta 1 as a design (2026-12-03 ~10:50, America/Sao_Paulo) with the four adjustments below; they replace the parts of Delta 1 they name. Q-S1 is decided ((a), made stricter by §R1); Q-S4 is replaced by §R2; Q-S6 by §R3. Q-S2, Q-S3, Q-S5, Q-S7 and Q-S8 stay open, plus Q-S9 to Q-S14 below. A second past-data query: [`s2-scale-tickets-per-day.sql`](../../backend/crates/weighing/docs/queries/s2-scale-tickets-per-day.sql).

#### R1. The first load of notices always goes to review

The user's rule: the notices the app v0.1.0 has held since 2026-10-31, delivered the day the route goes live, all go to review, even with automatic reversal on.

**Does the bulk guard cover it? No.** The bulk guard (§1.2) runs only inside app 0.2.0's daily reconciliation. The held notices are individual presence reports that v0.1.0 sends one at a time, outside any reconciliation, so the guard never sees them. The server's daily cap (§R3) would still reverse the first N of them. Neither is the mechanism.

**The mechanism: three server-side time gates, each one on its own enough to send an episode to `in_review` with the reason `backlog`.** They replace gate 2 of §2.
1. **Observed before automatic mode.** The report's `t` (its `observed_at`, clamped) is earlier than the scale's `auto_resolve_since`. Verified in the app (`engine.rs` `send_presence`, `store.rs` `refresh_observed`): a report held because the route is missing (404/405, `NoRoute`) keeps the `observed_at` it was created with; only a `clock_skew` answer re-reads the clock, and the route answers none while it does not exist. So every held report carries a time before go-live, and therefore before any `auto_resolve_since` the owner can set (the column exists only after the deploy).
2. **The first day of the route.** The scale gains `presence_first_accepted_at` (set once, by the first accepted report of the scale). Every episode whose report is accepted in the 24 hours after it goes to review, whatever its times. This covers the case where a PC clock was wrong when the notices were created.
3. **A delete that happened before automatic mode.** `removed_at_scale_at` (from the log) earlier than `auto_resolve_since`; or, for a report without it (absence only), a ticket whose `second_weighing_at` is earlier than `auto_resolve_since`: nobody knows when it was deleted, so it is reviewed.

App 0.2.0 also marks the reports of its **first** reconciliation after install with `"backlog": true` (optional body field, additive; the server sends them to review). Turning automatic mode on is always a forward action: `auto_resolve_since` is set to the server's `now` when the owner turns it on, never to a past date.

#### R2. Changed tickets: which fields are redone automatically

The user's rule: a **weight** change with nothing linked is redone automatically (revert, apply, repost); a **producer** change always goes to review, linked or not. Proposal for the other fields that move the stock (`docs/corrections.md`); a change episode with any field in the review column goes to review as a whole:

| Field changed at the scale | With nothing linked | Status |
|---|---|---|
| `gross_weight_kg`, `tare_weight_kg` | automatic | user, 2026-12-03 |
| `Producer` participant | review, always | user, 2026-12-03 |
| `product` | review, always (another product's balance; same weight as the producer rule) | proposed, Q-S9 |
| `discounts` (weight, percentage or code) | automatic: they change only the final weight | proposed, Q-S10 |
| `second_weighing_at` (and the first) | automatic, safra pinned (below) | proposed, Q-S11 |
| `Customer` participant (outbound buyer) | review, always (the sale's counterparty in `finance`) | proposed, Q-S9 |
| `direction`, `third_party` | review, always (entry becomes exit, or the ticket leaves the stock) | proposed, Q-S9 |
| any other field: names, plates, driver, carrier, measured value | applied as today, no stock event, no review, even with an NF-e or contract linked; on a version that also changes a stock field, they are applied at once and only the stock fields wait (ADR 0006, Decision 17, item 4) | user, 2026-12-03 (driver and plate) |

**Safra is pinned.** Safra is not a scale field: it is the ticket's `harvest_id` or the harvest `inventory` picked. An automatic repost must not move the grain to another safra silently, so it reposts with the harvest of the reversed movement. `TicketStockPosted` gains `harvest_id: Option<Uuid>` (serde default, additive), kept in `weighing.ticket_stock.posted_harvest_id` (nullable, additive). A ticket posted before this change has no recorded harvest: its change goes to review with the reason `harvest_unknown`. A person who changes the safra does it with `revert` and `repost` as today.

#### R3. The daily cap, from the scale's volume

**Formula.** `cap = min(20, max(3, ceil(0.10 × A)))`, where `A` = the scale's average tickets per day **with tickets** over the last 30 days. It counts the scale's tickets in the system by `second_weighing_at` in America/Sao_Paulo, removed ones included. The resolver computes it when it needs it (one indexed count per run). The cap counts automatic reversals of the scale (removals and changes) in a rolling 24 hours. Beyond it the episode goes to `in_review` with the reason `daily_cap`, and one message goes to the owners. Nothing is lost: it only waits for a person.

**Why these numbers.** The fact of 2026-10-29 is 67 deletes among 1,109 ticket ids in about 14 months: about 6 % of tickets, about 0.16 deletes a day. 10 % of a day's average leaves room for a normal busy day. The floor of 3 lets a quiet day correct a few tickets. The ceiling of 20 bounds the damage if the scale's database is swapped. The cap is a setting per scale (`weighing.scales.auto_daily_cap`, nullable = the formula) once the user approves.

**Provisional value: 3 per day.** 1,109 ids over about 425 days is about 2.6 tickets per calendar day. If they fall on about 20 days a month, that is about 4 per day with tickets, and ceil(0.4) is below the floor. The value is to be confirmed with:
- **export F** from the scale: the total tickets, the min and max `Id`, and `TicketsLog` counts by `Operacao` with the first and last dates. These give the delete rate and the period, and show whether the log was purged;
- **S-2 on production** (`s2-scale-tickets-per-day.sql`, read only): the days with tickets, the average, p90 and maximum per day, and the cap the formula gives today. The 30-day average falls outside the harvest; the user may prefer the peak (Q-S12).

#### R4. A ticket deleted and redone at the scale

Delta 1 did not pair them; this revision adds it. *(Amended by the user 2026-12-29, BAL-41: the system neither pairs nor suggests anymore, and `scale_redo_candidates[]` (§R15) left the API. The pairing by hand of §R6 and the pairs already stored stay.)*

- **What the scale tells.** A redo is an `EXCLUSÃO` row for the old `Id` and a new `Id` with its own `ATUALIZAÇÃO` rows. The log does not link them. Whether the new ticket keeps the old `Codigo` (the number given to the producer) is unknown: export I below answers it.
- **Recognition (server, no new app data).** When a removal episode opens, and again for 48 hours after it, `weighing` looks for a candidate. The candidate is a ticket of the same scale and direction, not removed, received in the 48 hours around `removed_at_scale_at` (or `detected_at`), with the same `Producer` alias and product alias. Each extra match is recorded as a reason in `matched_on`: the same `scale_code`, the same `tractor_plate`, a `first_weighing_at` within 24 hours.
  - **Strong match:** exactly one candidate, with the same `scale_code` or the same plate. The pair is linked automatically (`confirmed`, by `System`).
  - **Weak match:** exactly one candidate without either. The pair is suggested (`suggested`) and shown in the review queue for a person to confirm or reject.
  - **Several candidates:** none is linked, and the candidates are listed on the old ticket for the person to choose.
  - **Why a strong match may link alone:** linking moves no stock. It is history, and it shows the net change.
- **Stock.** Each ticket follows its own path: the old one through §2 (reversed or reviewed), the new one through the normal import. The pair shows the **net change** (new final weight minus old, and producer, product or safra differences) on both tickets and in the queue. One improvement: while a pair exists, an old inbound ticket whose reversal `inventory` refused with `insufficient_stock` is retried once after the new ticket is `Posted`. The new grain often covers the old, so the refusal was not a real "consumed". If the retry also fails, it goes to review.
- **Links are not moved.** A freight, service contract or sale on the old ticket is not moved to the new one automatically. The review item lists them, and the person re-attaches them in their modules (Q-S13).
- **Storage (additive).** New table `weighing.ticket_scale_redos`:
  - `id`, `old_ticket_id`, `new_ticket_id` (both with FK `ON DELETE CASCADE`);
  - `status` (`suggested`, `confirmed`, `rejected`), `matched_on TEXT[]`, `suggested_at`, `resolved_at`, `resolved_by_user_id` (no FK);
  - a partial unique index on `old_ticket_id` and one on `new_ticket_id`, both where `status <> 'rejected'`.
- **Audit.** `weighing.ticket.scale_redo_suggested` and `scale_redo_linked` (System), `scale_redo_confirmed` and `scale_redo_rejected` (user). Each carries both ticket ids and `matched_on`, with no free text and no `personal_fields`.
- **Export I (scale PC, counts only, for the user):** `SELECT COUNT(*) AS refeitos_com_mesmo_codigo FROM dbo.TicketsLog l JOIN dbo.Tickets t ON t.Codigo = l.Codigo WHERE l.Operacao = N'EXCLUSÃO';`. Run it as the admin in SSMS: the app's login is not granted the snapshot columns. It assumes the snapshot's column is named `Codigo`, like in `Tickets`. A high share of the 67 deletes means the same `Codigo` is a strong signal. Also ask the operator how a wrong ticket is corrected (edited or deleted and redone).

#### New questions for the user

- **Q-S9. Product, buyer, direction or "avulsa" changed at the scale.** (a) Always review, like the producer (**recommended**: they change whose or which grain, or whether it is in the stock). (b) Automatic when nothing is linked, like the weight.
- **Q-S10. Discounts changed at the scale.** (a) Automatic when nothing is linked, like the weight: they change only the final weight (**recommended**). (b) Always review.
- **Q-S11. Weighing date or time changed at the scale.** (a) Automatic when nothing is linked, the safra kept as it was (**recommended**). (b) Always review.
- **Q-S12. The daily cap.** (a) `min(20, max(3, ceil(10 % of the average tickets per day with tickets in the last 30 days)))`, provisionally 3, confirmed with export F and S-2 (**recommended**). (b) The same formula on the busiest day of the last 90 days (higher during the harvest). (c) A fixed number chosen by you.
- **Q-S13. Links of a ticket deleted and redone** (freight, service contract, sale). (a) Listed in the review for a person to move (**recommended**: moving a contract link or a freight by guess is a commercial decision). (b) Moved to the new ticket automatically when the pair is a strong match.
- **Q-S14. Pairing a deleted ticket with its redo.** (a) Automatic for a strong match (one candidate, same code or same plate), suggested for a person to confirm otherwise (**recommended**: the link changes no stock). (b) Always suggested.

### Revision 2 (2026-12-03): facts from the scale computer

**Status:** facts collected by the user at the scale (export at about 10:50, America/Sao_Paulo; exports C, D, E and F of §11). They confirm the design, correct §R4 and recompute §R3. A, B and H (the app's state, the program's version, the scale's id for S-1 and S-2) come later.

**Facts.**
- SQL Server 2022 Express 16.0.1000.6 (RTM).
- `dbo.Tickets`: 1,126 tickets, `Id` from 3 to 31201.
- `dbo.TicketsLog`: `ATUALIZAÇÃO` has 8,640 rows over 1,204 ids. `EXCLUSÃO` has 78 rows over 78 ids, from 2025-08-11 to 2026-12-03 10:47.
- 1,126 live + 78 deleted = 1,204: every ticket ever created has a log row, and the log has not been purged since the first ticket.
- Checked against the two files (D, E): no deleted id is live. The union of live and deleted ids has no gap except three of exactly 9,999 ids (207–10205, 10252–20250, 20902–30900). These are SQL Server identity-cache jumps after restarts (a `bigint` identity pre-allocates 10,000 values). **No ticket vanished without a log row.**
- Deletes per month are low except a cluster in July 2026: 25 on 2026-07-29 and 6 on 2026-07-27. No other day has more than 3.

**What the identity jumps mean.**
- **Absence checks** (ADR 0006, Decision 16, and §1.2) work per id the app or the system knows, never on ranges or "missing numbers". A jump has no ticket and no log row, so it is never reported. The S-1 query compares the system's ids with the live list, not with a range, so jumps cannot appear in it either. No change is needed; reading an `Id` gap as a delete is ruled out by design.
- **`Id`s are never reused.** The identity only grows: the jumps prove it moves forward even across restarts, and the 78 deleted ids are all distinct from the live ones. The rule "external_id unique per scale, also among removed tickets" (import) is therefore safe. A deleted-and-redone ticket always has a **new** `Id`, as §R4 assumed. The `Id` cannot pair them.
- **`scale_code` in §R4 means `Codigo`**, the number given to the producer, not the `Id`. Whether a redo keeps the old `Codigo` is still unknown. Export I answers exactly that, so it is still useful, but it is **optional**: without it, the strong match of §R4 uses the plate only, and the same `Codigo` only adds a reason in `matched_on`. A cheaper first check on production, read-only, tells whether `Codigo` is just the `Id`. If it is, a redo never keeps the code, and export I is moot:
  `SELECT count(*) AS tickets, count(*) FILTER (WHERE scale_code = external_id) AS code_equals_id FROM weighing.tickets WHERE scale_id = '<scale_id>';`
- **The log is reliable at this scale**, so the delete path through `EXCLUSÃO` rows (one cycle) is the normal one. The absence path stays as the safety net (a future program version, a purge).

**§R3 recomputed.** There are 1,204 tickets over about 479 days (2025-08-11 to 2026-12-03): about 2.5 a calendar day, about 3.4 a working day (22 a month). The delete rate is 78 / 1,204 = 6.5 %, about 0.16 deletes a day. The formula gives `max(3, ceil(0.10 × 3.4))` = **3 per day**, unchanged. Against the real history, a cap of 3 would have reversed automatically every delete of every day except 2026-07-27 (6) and 2026-07-29 (25); on those two days the rest would have gone to review. That is the intended behaviour: a day with 25 deletes is a cleanup, and a cleanup must be looked at. S-2 on production still confirms the season's peak (Q-S12).

**Export I** stays optional (see above). No other export from the scale is needed for this ADR.

### Revision 3 (2026-12-03): deletion reason, every change updates the ticket, discounts and the fee table

**Status:** proposed (Software Architect, 2026-12-03), from the user's decisions of 2026-12-03 (`docs/delivery/decisions.md` on `main`, "scale deletions and changes, complement"). Where they differ, they win over §2, §4 and Revision 1 §R2.

#### R5. Questions answered from the code and the facts

- **Does `dbo.TicketsLog` hold the scale user who deleted? Not known; most likely not.**
  - The 2026-10-29 survey established only `Id`, `Operacao` and `DataAlteracao`, plus "a full snapshot of the ticket". The snapshot's other columns in the fixture are assumed (`desktop/scale-app/tests/fixtures/bj/schema.sql:46-54`, "ASSUMED snapshot columns").
  - The foreign keys of `dbo.Tickets` (user, 2026-12-03) give only `UsuarioCadastroId` and `UsuarioEncerramentoId` → `Users`. A snapshot of `Tickets` would carry those: the user who **created** and the one who **closed** the ticket, not who deleted it.
  - The table `dbo.Logs` exists and may record actions with a user.
  - Query 1 below settles it.
- **Does the app read the discount and product tables, and does its fingerprint cover them? Partly.**
  - **Read:**
    - `DescontoGraoTickets (TicketId, DescontoGraoId, Porcentagem)` (`source-bj/src/schema.rs:46-48`, `read_columns` `schema.rs:99-102`, grant `sql/readonly-grants.sql`);
    - `ProdutoTicket (TicketsId, ProdutosId)` (`schema.rs:22-24`, `96-97`).
  - **Not read:**
    - `DescontoTickets` (no constant, no grant);
    - `DescontoGraoTickets.Indice`, possibly the measured moisture or impurity (SA-15, open);
    - `DescontoGraoProdutos`, `Descontos`, `DescontosGrao` (configuration tables).
  - **Fingerprint:** it is the SHA-256 of the whole import body (`crates/core/src/body.rs:206-207`), which includes the product (`body.rs:109-119`) and the discounts (`body.rs:142-162`). So a change of product or of a grain discount's percentage **is** detected. A change only to `Indice` or to `DescontoTickets` is **not**.
  - Discounts are mapped only on inbound tickets; outbound has none (`mapping.rs`, `Direction::Outbound => Vec::new()`), as the business rule says.
- **Does `TicketsLog` record changes in those tables? Not known.**
  - It is a snapshot of `Tickets`, and child tables are separate rows. Whether a save that touches only `DescontoGraoTickets` or `ProdutoTicket` writes an `ATUALIZAÇÃO` row was never tested (ADR 0006, fact 11).
  - 8,640 update rows over 1,204 tickets (about 7 per ticket) suggest the program writes one per save of the ticket screen. That is not proof.
  - **Detection does not depend on it.** The fingerprint rescans catch a child-table change by content: every 5 minutes over the last 30 days, and daily over all tickets (Delta 1 §1.3). The log only makes it faster. The latency without a log row is at most 5 minutes within 30 days, and at most a day for older tickets.

#### R6. Deletion reason (decided: required)

- **Values** (code → pt-BR text; the PO owns the texts):
  - `duplicate` → "Pesagem duplicada"
  - `wrong_producer` → "Produtor errado"
  - `wrong_product` → "Produto errado"
  - `wrong_weight_redone` → "Peso errado (refeito em outro ticket)"
  - `truck_cancelled` → "Caminhão desistiu ou cancelou"
  - `test` → "Teste"
  - `redone` → "Refeito no ticket {código}" (set only by the automatic pairing, §R10)
  - `other` → "Outro", with a required text of 1 to 500 characters
- **Independent of the state.** The reason is a property of the episode, separate from `status`. It can be set, and changed, in `open`, `reverting`, `in_review`, `excluded` and `kept`.
  - It never decides or changes a reversal or a review. `wrong_producer` does not send a ticket to review by itself; the rules of §2 and R2 do.
  - A ticket "Excluído na balança" is any ticket with an episode not `returned`. Without a reason it shows "Motivo pendente".
  - A `returned` episode needs no reason; a reason it had stays as history.
- **Who.** Owner or `ticket:update`, users only. An integration key gets 403. The assistant (MCP) can set it like any write of the member, with the preview.
  - Route: `PUT /tickets/{id}/scale-removal/reason`, body `{ reason, note?, redo_ticket_id? }`.
  - A change later is allowed (Q-R1): the same route, audited before and after.
- **"Refeito em outro ticket": a manual link.** With `wrong_weight_redone`, `redo_ticket_id` is optional: a ticket of the same company and scale, not removed, and not the same ticket. It writes `weighing.ticket_scale_redos` (§R4) with `status = 'confirmed'` and `matched_on = {'manual'}`, by the user. With the automatic pairing of §R4:
  - the person's choice always wins: an automatic or suggested pair of that old ticket to **another** ticket becomes `rejected`, audited;
  - a pair with the **same** ticket just becomes `confirmed` by the user;
  - a new ticket already paired with another old ticket answers 409 `scale_redo_in_use` ("Este ticket já está ligado a outro ticket excluído na balança.");
  - changing the reason away from `wrong_weight_redone` keeps the pair. Undoing the pair is its own action (`scale_redo_rejected`, §R4).
  - A pair suggested by §R4 is shown with the reason form, so confirming it and choosing "Peso errado (refeito em outro ticket)" is one step.
- **The on-screen warning** (§8): `GET /scale-reviews/summary` gains `reasons_pending`: tickets with a non-returned episode and no reason. The shell's warning counts it: "Há {n} exclusões da balança sem motivo." The queue gains the filter `scale_review=reason_pending`.
- **The past deletions.** Every past delete of a ticket **the system holds** opens its episode with "Motivo pendente": the held notices of app v0.1.0, the S-1 list, and the first reconciliation of app 0.2.0. A delete of a ticket the system never received (deleted before the app's setup date, or never sent) has no ticket in the system, so it cannot carry a reason. Of the 78, S-1 shows how many are in the system (Q-R2).
- **The scale user who deleted** (only if query 1 shows a column that holds it):
  - the app reads that one column for `EXCLUSÃO` rows, and the user's name from `Users` (two named columns, a grant line each);
  - the presence report gains the optional field `removed_by_scale_user` (text, 1 to 100 characters);
  - the episode stores it, and the history line shows "Excluído na balança por {usuário da balança} em {data}".
  - LGPD: it is an employee's name. It goes in the audit `personal_fields`, it is never logged, and it is kept only with the episode (purged with the ticket). No user id or login of the scale is sent. QA [Security] reviews the grant.
  - If no column holds it, nothing is read, and the line has no name.
- **Storage (additive).** `ticket_scale_removals` (new in R1', so part of its migration) gains:
  - `reason TEXT NULL`, with a `CHECK` on the codes;
  - `reason_note TEXT NULL`, set exactly when the reason is `other`, 1 to 500 characters;
  - `reason_set_at TIMESTAMPTZ NULL` and `reason_set_by_user_id UUID NULL` (no FK);
  - `removed_by_scale_user TEXT NULL`;
  - a partial index on `(ticket_id)` where `returned_at IS NULL AND reason IS NULL`, for the count.
- **Audit.** `weighing.ticket.scale_removal_reason_set`: the user, the episode before and after. `personal_fields` lists `/reason_note` (free text) and `/removed_by_scale_user`. A manual pair also writes `scale_redo_confirmed` (§R4).

#### R7. Every change at the scale updates the ticket (decided)

The rule per field, replacing §4's and §R2's tables:

| Field changed at the scale | Nothing linked | Something linked |
|---|---|---|
| driver, carrier, plates | update only | update only (no reversal, repost or review, even with an NF-e or contract) |
| gross and tare weight; discounts (moisture, impurity, ardido, quebrado, avariado: weight, percentage or code) | revert, apply, repost automatically (the safra kept, §R2) | review |
| producer, product | review | review |
| safra (not a scale field; only through the system's `revert` and `repost`) | review | review |
| buyer on outbound, entrada/saída, "avulsa" | still open: Q-S9 and Q-T5 | — |
| names, measured value, scale code | update only, as today | update only |

- **The ticket's history, every change, before and after per field.** Today a correction stores only the names of the changed fields (`weighing.ticket_corrections.fields`); before and after are only in the audit, which the ticket screen does not show.
  - Additive: `ticket_corrections` gains `changes JSONB NULL`, with `[{ "field", "before", "after" }]` and the `corrected_at` it already has (date and time). It is written by every correction: the scale's resend, the user's `PATCH`, and the automatic redo.
  - Weights, discounts (code, percentage, kg), plates, times and the scale code are stored as values. Participants and the product are stored as alias references (`alias_id`, `external_id`), with names shown from the aliases, so no extra copy of a name is kept.
  - Plates are personal data, so the column is in the ticket's personal data for anonymization and export. QA [Security] confirms it follows `ticket_participants.name`.
  - Rows written before have `changes` null and show only the field names.
  - The ticket screen's history shows each change with its date and time, who made it (user or "balança"), and before → after.
- **A version that mixes rules** (for example plate and weight): the update-only fields are applied at once (ADR 0006, Decision 17, item 4); the rest follows its row, and the strictest row present wins (review over automatic).

#### R8. Discounts not read today (to add once the user's answers arrive)

- **`DescontoTickets`:** what it holds is unknown (a money discount, or a weight discount outside the grain table). The app's `PesoFinalTotal` check (AC-18a) passed on the tickets sent, so it most likely does not change the final weight. Queries 2 and 3 settle it.
  - If it changes the weight that goes to the stock, the app reads it with named columns and a grant line, maps it as a discount (a new discount code, linked once like the others), and the fingerprint covers it at once (it is in the body).
  - If it does not, it stays out.
- **`DescontoGraoTickets.Indice`** (SA-15: possibly the measured moisture or impurity). The fee table (#98) locks the rate from the **measured** values. So this column is needed for #98 at this scale: `measured_value` in the import, already accepted by the API, and in the fingerprint once mapped. The app adds it after SA-15 is confirmed with a sample ticket.
- **Rescan window:** no change. The 30-day rescan every 5 minutes and the daily full rescan cover any table the body includes.

#### R9. A discount change and the drying/cleaning fee (#98)

The fee table is specified (`docs/product/features/drying-cleaning-fee-table.md` on `agent/po-rules`; Q-F8 and Q-F9 open with the user) and not built. It locks a rate on each **receipt** (an inbound ticket in the stock) from the measured moisture and impurity, and charges it at the withdrawal, consuming receipts oldest first. A moisture or impurity change at the scale therefore changes that receipt's rate. The contract #98's build must follow:
- **The receipt follows the ticket's stock movement.** The automatic redo (revert, apply, repost) cancels the old receipt and creates the new one. The new rate is taken from the **table version in force at the ticket's second weighing**, never the one in force at the repost (the spec's "never retroactive"; Q-R3). With the new measured values it may fall in another range. With a value missing it is "sem taxa definida" (Q-F8 decides whether as a whole).
- **New links for §3** (owned by `finance`, added to `ticket_commercial_links` when #98 is built):
  - `fee_charged`: a priced withdrawal already consumed part of this receipt and its fee title exists, settled or not;
  - `fee_overridden`: a person set the receipt's rate with `drying_fee_override:update`.

  Either one sends the change to **review**: the system never reprices a fee already charged, and never overrides a person's rate.
- A receipt consumed only by a `Pending` withdrawal (its fee not priced yet, as Q-F9 (a) proposes) is not a link: the withdrawal is priced later with the new rate.
- A ticket linked to a service contract is already a link (§3); its fee is billed by the statement.
- **Until #98 is built** there is no per-receipt rate. A discount change only moves the stock's weight; the withdrawal fee is still per saca of the withdrawal, so it is unaffected.
- **Moisture and impurity also need the measured value at this scale** (R8, `Indice`), or every receipt is "sem taxa definida" under Q-F2 (b).

#### Queries for the user (SSMS on the scale's database; structure and counts only)

```sql
-- 1. Does the log (or Logs) keep who deleted? Columns of TicketsLog, Logs and Users
SELECT TABLE_NAME, COLUMN_NAME, DATA_TYPE, CHARACTER_MAXIMUM_LENGTH, IS_NULLABLE
FROM INFORMATION_SCHEMA.COLUMNS
WHERE TABLE_SCHEMA = 'dbo' AND TABLE_NAME IN ('TicketsLog', 'Logs', 'Users')
ORDER BY TABLE_NAME, ORDINAL_POSITION;

-- 2. The discount and product tables: columns
SELECT TABLE_NAME, COLUMN_NAME, DATA_TYPE, CHARACTER_MAXIMUM_LENGTH, IS_NULLABLE
FROM INFORMATION_SCHEMA.COLUMNS
WHERE TABLE_SCHEMA = 'dbo'
  AND TABLE_NAME IN ('DescontoTickets', 'Descontos', 'DescontoGraoTickets', 'DescontosGrao', 'DescontoGraoProdutos', 'ProdutoTicket')
ORDER BY TABLE_NAME, ORDINAL_POSITION;

-- 3. Their foreign keys and row counts
SELECT OBJECT_NAME(fk.parent_object_id) AS tabela, c1.name AS coluna,
       OBJECT_NAME(fk.referenced_object_id) AS referencia, c2.name AS coluna_referencia
FROM sys.foreign_keys fk
JOIN sys.foreign_key_columns fkc ON fkc.constraint_object_id = fk.object_id
JOIN sys.columns c1 ON c1.object_id = fkc.parent_object_id AND c1.column_id = fkc.parent_column_id
JOIN sys.columns c2 ON c2.object_id = fkc.referenced_object_id AND c2.column_id = fkc.referenced_column_id
WHERE OBJECT_NAME(fk.parent_object_id) IN ('DescontoTickets', 'DescontoGraoTickets', 'DescontoGraoProdutos', 'ProdutoTicket', 'TicketsLog', 'Logs')
ORDER BY tabela, coluna;

SELECT t.name AS tabela, SUM(p.rows) AS linhas
FROM sys.tables t
JOIN sys.partitions p ON p.object_id = t.object_id AND p.index_id IN (0, 1)
WHERE t.name IN ('DescontoTickets', 'Descontos', 'DescontoGraoTickets', 'DescontosGrao', 'DescontoGraoProdutos', 'ProdutoTicket', 'Logs')
GROUP BY t.name ORDER BY t.name;
```

If query 1 shows a user column in `TicketsLog` (or in `Logs`, with the ticket's id), the Architect gives one count query to see whether it is filled on the `EXCLUSÃO` rows, then the read of R6.

#### New questions for the user

- **Q-R1. Changing a deletion reason after it is set.** (a) Allowed at any time by whoever can correct tickets, with the before and after in the history (**recommended**: a reason typed in a hurry can be fixed). (b) Locked once set.
- **Q-R2. Past deletions of tickets the system never received** (deleted before the app started sending, so not in the system). (a) Only the tickets in the system carry a reason; the others never touched the stock and stay only in the scale's log (**recommended**). (b) The system keeps a list of every scale deletion, with or without a ticket, so all 78 get a reason (a new list and screen).
- **Q-R3. The drying/cleaning rate after a ticket is redone automatically** (when #98 exists). (a) The table version in force at the ticket's weighing, with the new moisture and impurity (**recommended**: never retroactive). (b) The version in force at the redo.
- **Q-R4. A moisture or impurity change on a receipt whose fee was already charged in a withdrawal.** (a) Review: a person decides whether to adjust the withdrawal's fee (**recommended**). (b) Reprice automatically and adjust the withdrawal's receivable when it has no settlement.

#### R10. The user's answers to the consolidated questions (2026-12-03)

Recorded in `docs/delivery/decisions.md` ("answers to the 17 consolidated scale decisions"). They close these questions and win over the text above where it differs.

- **Linked (Q-S2 (a), Q-S8 (a), and a new rule).**
  - An inbound ticket is linked when reversing it would take the owner's balance below zero (`inventory` refuses it).
  - A sale or withdrawal without price, contract or title is not a link.
  - **A closed safra blocks.** A ticket whose stock movement is in a safra with a harvest closing in force (`finance.harvest_closings`, `reopened_at IS NULL`) is linked (`closed_harvest`, owned by `finance`, added to `ticket_commercial_links`). This covers deletions and changes alike.
  - Quality standards, the drying/cleaning fee, the `drying` module and transfers between owners are not links. They count only through the below-zero balance.
  - A financial title still is a link (the user's list of 12-03).
  - Reading "fee" as the #98 receipt rate, R9's `fee_overridden` is dropped. R9's `fee_charged` stays only through the withdrawal's fee title, which is a title (Q-R4 stays open for the repricing question).
- **Field rules (Q-S9, Q-S10, Q-S11, Q-T4, Q-T5).**
  - Product, buyer and entrada↔saída: always review. "Avulsa" too (Q-T5 (a)).
  - Discounts: like the weight.
  - Date or time: automatic, keeping the safra. A new date that falls in **another safra** (by the product's harvest dates, `inventory`, read through the existing harvest catalog port) or in a **closed month** goes to review.
  - "Closed month" has no definition in the system today: `finance` decided no date lock (2026-11-09, 5a). Until the user defines it (Q-R5), only the safra test applies.
- **The daily cap (Q-S12):** `min(20, max(3, ceil(0.10 × A)))`, with A the scale's average per day with tickets over 30 days; 3 today. Approved.
- **Redo pairing (Q-S14 (a), Q-S13 (a)).**
  - A strong match is linked automatically and a weak one is suggested.
  - The old ticket's links (freight, service contract, sale) are re-attached by a person.
  - **The automatic link fills the deletion reason** when it is still empty. It uses a new code, `redone` → "Refeito no ticket {código do novo ticket}", set by `System` (audit `scale_removal_reason_set`), and a person may change it.
- **A ticket that reappears (Q-S3 (a)).** One reversed automatically is reposted automatically. One reversed by a person waits for a person.
- **A ticket deleted before it reached the stock** (`skipped`, `awaiting_links`, `rejected`) never enters the stock. It is `excluded`, and the jobs skip it.
- **Review actions need a reason.** "Estornar e marcar como excluído na balança" and "Manter no sistema" are refused without a deletion reason set (422 `scale_removal_reason_required`: "Informe o motivo da exclusão antes de confirmar."). The form sends the reason with the action.
- **Notifications (replaces §8's WhatsApp rule and Q-S7).**
  - A WhatsApp per ticket goes **only when it goes to review**, to the scale's responsible, with R1's limit of one per ticket per 24 hours.
  - Automatic reversals are **not** sent one by one. A daily job (`app`, 07:00 America/Sao_Paulo) sends **one summary per scale** to the responsible, with the count and the codes of the tickets reversed automatically in the previous day (`ScaleAutoReversalsSummarized`, counts and codes only, no names).
  - **Owners** get a message only when the daily cap is exceeded (§R3).
- **Transport (Q-T1, Q-T3).**
  - A resend whose changes are only transport fields (driver, carrier, plates) records the reason **"Transporte completado pela balança"**, without the "Corrigido" mark.
  - The driver's CPF is not read.
  - Transport fields are applied at once; the weight follows its rule.
- **Remove and purge.**
  - "Remover" is the **soft remove**: `deleted_at` is set, and the ticket is hidden from the lists. Its rows, its episodes, its history and every audit record are kept. It still answers `ticket_conflict` to the scale. It is blocked while the ticket is in the stock, as today.
  - **Purge is refused** for a ticket with any scale history: a removal episode, a change episode, or a redo pair. Answer: 422 `ticket_has_scale_history` ("Este ticket tem histórico da balança e não pode ser apagado de vez."). The assistant cannot purge either (purges are human-only).
  - This replaces R1's "purging deletes them (cascade)". The `ON DELETE CASCADE` stays only for the company purge, which deletes the whole company by its own process.

**Questions still open after these answers.** Q-S5 (the queue's layout), Q-R1 to Q-R4 (Revision 3), and:
- **Q-R5. "Mês fechado" for a date change.** The system has no month close today. (a) Until a month close exists, only "another safra" or a closed safra sends a date change to review (**recommended**). (b) A month counts as closed when its withheld-tax (Funrural) payable has a settlement. (c) Specify a month close first (a new feature).

### Revision 4 (2026-12-03): the API contract the screens need

**Status:** approved (2026-12-03): the Code Reviewer approved the design against it; F1 decided by the user (§R19). Written by the Software Architect. It closes the gaps the Code Reviewer found between the screens (`agent/ux-scale` @ ac4eaa2f: `frontend/docs/design/screens/weighing/scale-review.md`, `scale-removal-reason.md`, `ticket-scale-status.md`, `scale-auto-reversal.md`) and this ADR. Where it differs from Delta 1 and Revisions 1 to 3, this revision wins. Everything here is additive: the tables are new in R1', or nullable columns.

#### R11. Decision routes

All of them are for the owner or `ticket:update`, users only (an integration key gets 403); the assistant can use them with a preview. Each answers the ticket (`200`) and checks the aggregate's `version` (409 `conflict`). The reason fields are those of §R6.

| Route | Body | From | Does |
|---|---|---|---|
| `POST /tickets/{id}/scale-removal/revert` ("Estornar do estoque" / "Confirmar exclusão") | `{ reason?, note?, redo_ticket_id? }` | `in_review` | sets the reason when one is sent; refuses without one (422 `scale_removal_reason_required`). A `posted` ticket → `reverting` (the usual revert, by the user). A ticket not in the stock, or already reversed (including `linked_after_reversal`) → `excluded`. |
| `POST /tickets/{id}/scale-removal/keep` ("Manter no sistema") | `{ reason?, note?, redo_ticket_id? }` | `in_review`, `excluded` | the same reason rule; → `kept`. An `excluded` ticket goes back to `reverted`; the person reposts it. Replaces R1's body-less `keep`. |
| `PUT /tickets/{id}/scale-removal/reason` | `{ reason, note?, redo_ticket_id? }` | any state except `returned` | §R6 |
| `POST /tickets/{id}/scale-change/apply` ("Aplicar alteração") | none | change `in_review` | applies the stored `changes[]` (§R13): revert if `posted` (by the user), apply the after-values as "Corrigido pela balança", repost with the pinned safra; stores the episode's fingerprint as the scale's last sent version, so the app's held retry answers 200 → `applied` |
| `POST /tickets/{id}/scale-change/decline` ("Manter versão do sistema") | none | change `in_review` | → `declined`; the import answers 200, unchanged, to that fingerprint |
| `POST /scale-redos/{redo_id}/reject` ("Não é este" / "Desfazer ligação") | none | `suggested` or `confirmed` | → `rejected`; audit `scale_redo_rejected`. Confirming goes through the reason route (§R6). |
| `PUT /scales/{id}/auto-reversal` | `{ enabled: bool }` | — | **owner only.** On: `auto_resolve_since` = the server's `now` and `auto_resolve_enabled_by_user_id` = the user. Off: both null. Repeating the current state changes nothing (200). Audit `weighing.scale.auto_reversal_set` with before and after. Answers the scale. |

New errors:
- 422 `scale_removal_not_in_review` ("Este ticket não está em revisão de exclusão.");
- 422 `scale_change_not_in_review` ("Este ticket não tem alteração da balança para revisar.");
- 422 `scale_redo_ticket_excluded` (§R18);
- 422 `scale_redo_not_open` ("Esta ligação já foi desfeita.").

#### R12. The scale's response

`GET /scales/{id}` and every route that answers a scale gain:

`auto_reversal: { enabled, since, enabled_by_user_id, enabled_by_name, daily_cap, used_last_24h }`

- `enabled_by_name` is resolved like a correction's `user_name`: `null` for a former member.
- `daily_cap` comes from the §R3 formula, computed when the scale is read.
- `used_last_24h` counts the scale's automatic reversals, of removals and of changes.

Storage: `weighing.scales.auto_resolve_enabled_by_user_id UUID NULL`, no FK, set exactly when `auto_resolve_since` is set.

#### R13. The ticket's response: `scale_removal`, `scale_removals`, `scale_change`

**`scale_removal`** is the latest episode, or `null` when there is none. A `returned` one is included, because the screens show "Voltou na balança". Its fields:

| Field | Meaning |
|---|---|
| `id`, `status` | `open`, `reverting`, `in_review`, `excluded`, `kept`, `returned` |
| `origin` | `app_report` ("Aplicativo da balança") or `reconciliation` ("Conferência com a balança", AC-60). The presence report gains the optional body field `source`: `log`, `absence` or `reconciliation`. A report with `reconciliation` stores `reconciliation`; any other, or none, stores `app_report`. |
| `outcome` | what happened to the stock, apart from the status (see below) |
| `detected_at`, `removed_at_scale_at`, `removed_by_scale_user` | as §2 and §R6 |
| `reasons[]` | the review reasons (the codes of `scale-review.md`, confirmed in §R17) |
| `links[]` | §R14. A snapshot taken when the episode went to `in_review`, so the list needs no live call. `GET /tickets/{id}` answers them live instead. |
| `reason`, `reason_note`, `reason_set_at`, `reason_set_by` | `reason_set_by` is `{ kind: "user" | "system", user_id, name }` |
| `reversed_at` | when `TicketStockReversed` arrived |
| `automatic` | `true` when the system reversed it |
| `resolved_at`, `resolved_by` | the person's decision (revert, keep), `{ user_id, name }` |
| `returned_at`, `reposted_at` | when the ticket came back, and when it was reposted |

**`outcome`** removes the ambiguity of a ticket already reversed before its deletion (production ticket 31171):

| Value | When |
|---|---|
| `pending` | `open`, `reverting`, `in_review` |
| `reversed_by_system` | `excluded` after an automatic reversal |
| `reversed_in_review` | `excluded` after a person's "Estornar" |
| `not_in_stock` | `excluded`; the ticket was `skipped`, `awaiting_links` or `rejected` when the episode was evaluated |
| `already_reversed` | `excluded`; the ticket was already `reverted` when the episode was evaluated (reversed earlier by a person or the assistant) |
| `kept` | `kept` |
| `returned` | `returned`; nothing was reposted |
| `returned_reposted` | `returned`; the system reposted it (Q-S3 (a)) |

**`scale_removals`** lists every episode, oldest first, each with `events[]`:
- each event has `at`, `kind`, `actor` (`{ kind: "user" | "system" | "integration", user_id, name }`), and the reason fields when it is a reason event;
- `kind` is one of `detected`, `to_review`, `reversal_requested`, `reversed`, `excluded`, `kept`, `returned`, `reposted`, `reason_set`, `reason_changed`;
- a reason event carries `{ reason, reason_note, before_reason, before_note }`.

This is the history of AC-90. Storage: a new table, `weighing.ticket_scale_removal_events` (`id`, `episode_id` FK `ON DELETE CASCADE`, `at`, `kind`, `actor_kind`, `user_id` with no FK, `data JSONB`).
- `data` holds the reason codes and notes. The notes are free text, so the audit lists them in `personal_fields`, and `data_export` exports the table with the ticket.
- The episode table keeps its current columns as the latest state.

**`scale_change`** is the latest change episode that is not `superseded`, or `null`. Its fields:
- `id`;
- `status`: `in_review`, `reverting`, `awaiting_resend`, `applied`, `declined`;
- `detected_at` and `changed_at_scale_at`. The latter is the `ATUALIZAÇÃO` time of the log mark that announced the change. The import body gains it as an optional field, additive; it is `null` when the change was found by a rescan;
- `reasons[]`;
- `changes[]`, each `{ field, before, after }`, using the field registry of `ticket.md`. Weights are in kg as decimal strings. Participants and the product are `{ alias_id, external_id, name }`. Discounts are `{ alias_id, name, discount_percentage, weight_kg }`;
- `automatic`, `resolved_at`, `resolved_by`.

Storage: `weighing.ticket_scale_changes` gains `changes JSONB NOT NULL` and `changed_at_scale_at TIMESTAMPTZ NULL`. It is a new table, so both are part of its migration. `changes` is what "Aplicar alteração" applies (§R11), so the server never depends on the app's retry for it.

#### R14. `links[]`

Each link is `{ kind, reference, record_id, detail }`:
- `kind` is one of `nfe`, `sale`, `withdrawal`, `freight`, `service_contract`, `harvest_closing`, `closed_harvest`, `title`;
- `record_id` is the id the chip opens: the NF-e, sale, withdrawal, freight, service contract or closing;
- `reference` is its number when it has one;
- `detail` is the sale's `{ contract_id, contract_number, fixation_ids[], title_id, title_amount_cents, title_settled_cents }`, the NF-e's `{ number, series, status }`, the withdrawal's `{ title_id, title_amount_cents, title_settled_cents }`, or `null`.

`finance::ticket_commercial_links` and `fiscal::active_issued_invoices_for_sales` (§3) return these fields. Nothing in them is personal data.

#### R15. `scale_redos[]` and corrections

**`scale_redos`** lists the ticket's pairs, from 0 to 2: a ticket can be the new one of one pair and the old one of another. Each element:
- `id`;
- `role` (`old`: this ticket was deleted; `new`: this ticket is the redo);
- `status` (`suggested`, `confirmed`, `rejected`; a rejected pair is listed only in the history);
- `other_ticket_id`, `other_scale_code`;
- `difference_kg`: new final weight minus old, a decimal string;
- `matched_on[]`;
- `paired_at`: when it was suggested or confirmed;
- `confirmed_by`: `{ kind: "system" | "user", user_id, name }`.

*(Ended with BAL-41, 2026-12-29.)* `GET /tickets/{id}` also answers `scale_redo_candidates[]` for an old ticket with several candidates, each `{ ticket_id, scale_code, difference_kg }`, computed live.

**`corrections[]`** each gain:
- `changes`: `[{ field, before, after }]` as in `scale_change`; `null` for rows written before §R7;
- `source`: `user`, `scale`, `scale_transport` ("Transporte completado pela balança", ADR 0006 Decision 17) or `scale_redo` (an automatic redo).

#### R16. List filters

`GET /tickets` gains these filters; the ordering applies only to the review filters:
- `scale_review=removal`: tickets whose latest episode is `in_review`;
- `scale_review=change`: tickets whose change episode is `in_review`;
- `scale_review=reason_pending`: an episode not `returned` and without a reason;
- `scale_kept=true`: tickets whose latest episode is `kept`.

- **Order:** with `scale_review`, oldest detection first (`detected_at`, then `id`); otherwise the list keeps its usual order.
- **Combining:** they combine with `scale_id` and `search`.
- **How they are written:** each is an `EXISTS` on its table, so a ticket appears once. Each has its partial index: the R1' index on `status`, and the §R6 index for reasons.
- **Unchanged:** `removed_at_scale=true` (R1) stays, meaning "any episode not returned".

#### R17. Review reason codes

The list proposed in `scale-review.md` is confirmed as the API's `reasons[]` codes:
- `linked`, `backlog`, `auto_off`, `daily_cap`;
- `insufficient_stock`, `stock_rejected` (with `stock_rejection` carrying the inventory's code);
- `linked_after_reversal`;
- `producer_change`, `product_change`, `customer_change`, `direction_change`, `third_party_change`;
- `harvest_change`, `date_other_harvest`, `harvest_unknown`.

`auto_off` is the gate "the scale's automatic mode is off". A new code is additive; the screens show an unknown code as it came.

#### R18. Rule added to §R6: the new ticket of a redo

`redo_ticket_id`, and every candidate of §R4, must be a ticket:
- of the same company and scale;
- not removed in the system;
- not the same ticket;
- **not "Excluído na balança"**, meaning it has no removal episode with status `open`, `reverting`, `in_review` or `excluded` (AC-87).

Otherwise 422 `scale_redo_ticket_excluded` ("Este ticket também foi excluído na balança e não pode ser o novo ticket.") or 404 `not_found`. The ticket picker excludes such tickets: `GET /tickets?scale_id=…&search=…&scale_redo_target=true` applies the same rule.

#### F1. "Corrigir ticket" on a ticket under review: pending the user

Not decided. The options for the user:
- **(a) Allow `PATCH /tickets/{id}` while an episode or change is `in_review`.** The correction follows its usual rules: `ticket_in_stock` refuses stock fields while the ticket is in the stock. The review item stays until a decision.
  - For: one step.
  - Against: the ticket and its pending decision can drift apart. A person could correct the weight while the review still offers "Estornar" on the old data.
- **(b) "Corrigir" first confirms "Manter no sistema"** (`POST .../scale-removal/keep` with its reason, or `.../scale-change/decline` for a change), then opens the correction (**recommended**).
  - For: the review is closed with a recorded decision and reason before the data changes. Nothing stays pending on stale data.
  - Against: two steps in one flow.

#### R19. Decided by the user (2026-12-03): F1 and the warning banner

- **F1 (b).** On a ticket under review, "Corrigir ticket" first confirms the decision, then opens the correction.
  - For a removal: `POST /tickets/{id}/scale-removal/keep`, with its reason.
  - For a change: `POST /tickets/{id}/scale-change/decline`.
  - `PATCH /tickets/{id}` stays refused with 422 `ticket_removed_at_scale` while the ticket is "Excluído na balança" (an episode `open`, `reverting`, `in_review` or `excluded`, §2).
  - It is accepted again once the episode is `kept` or `returned`.
  - Option (a) of F1 is rejected.
- **The top banner** ("Há {n} exclusões da balança para revisar." / "… sem motivo.", §8 and §R6) is shown only to users who can decide: the owner or `ticket:update`.
  - `GET /scale-reviews/summary` keeps `ticket:read`, so the counts stay readable where the lists already are.
  - The frontend hides the banner without `ticket:update`.

#### R20. A report that opens an episode bumps the ticket's version (amends E1; Database Architect H-1 on B1, 2026-12-03)

Since Delta 1 and §R19, an open episode **holds** the ticket: no `PATCH`, `repost`, stock request or soft remove while the ticket is "Excluído na balança". E1's rule ("a report never increments `weighing.tickets.version`") then lets a stale writer save over the hold. That writer read the ticket before the episode opened, and its `version` check still passes.

**Amendment.** A presence report increments `weighing.tickets.version` **only when it opens an episode** (outcome `opened`). This happens in the same conditional `UPDATE` that moves `last_presence_observed_at`, in the report's transaction:
- `SET last_presence_observed_at = $t, version = version + 1 [, scale_removal_notified_at = ...] WHERE id = $1 AND (last_presence_observed_at IS NULL OR last_presence_observed_at < $t)`;
- with `version + 1` only on the opening path.

A writer that read the ticket before the episode opened then fails its `version` check with 409 `conflict`. It re-reads the ticket and meets the hold (`ticket_removed_at_scale`).

The other outcomes do **not** bump the version: `moved` (only the mark moves), `returned`, `kept_noop`, and every refused or ignored report. A return only lifts a hold, so a writer that read the held ticket was already refused and loses nothing. A user's correction or decision is therefore never failed by a report that changes nothing for it.

The resolver's transitions of §2 and the decision routes of §R11 already save through the aggregate with the normal `version` check. Unchanged.

## Amendment (2026-12-10): the unknown-route answer is 404 `route_not_found`

Since 4f2bdca0 (2026-12-01) the router answers a route it doesn't serve with 404 `route_not_found` (`backend/docs/http.md`), no longer with 404 `not_found` as confirmed in R1. The scale app 0.1.0 classified that answer on `PUT /scales/{scale_id}/tickets/{external_id}/presence` as an unexpected server answer and paused the whole queue; since reports go before ticket sends, the first removal notice (2026-12-03) held every ticket send until the fix.

**Amendment.** On the presence route the app treats 404 `route_not_found` exactly as 404 `not_found`: "no route yet". The presence reports are held and retried after 1 hour, and the import keeps running (scale app 0.1.1, `desktop/scale-app/docs/queue.md`). The rows above that name 404 `not_found` as the unknown-route answer read as "404 `not_found` or `route_not_found`". Any change to the router's fallback answer is checked against the scale app first (`backend/docs/http.md`).
