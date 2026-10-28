# Queue, event id, answers, and scheduler

Implements ADR 0006 Decisions 4, 5, and 11 in `crates/core` (`body.rs`, `store.rs`, `answer.rs`, `api.rs`, `engine.rs`). Texts the operator reads are in `texts.rs`.

## Start date and read position

- The setup's **start date** (`StartPoint`: a date and the setup's IANA zone, default `America/Sao_Paulo`) is required (Q-1, user, 2026-10-28). `since()` is that date's local midnight. Every finished ticket whose second weighing is on or after it is sent, oldest first; older ones are never sent (the core drops them even if an adapter returns them).
- `ReadPosition` (table `read_position`, one row, JSON) moves through:
  1. `NotStarted`: the first cycle takes `start_cursor(since)` (and `count_window(since)` for the progress, when the adapter has it) **before** reading the backlog, so nothing that finishes during the backlog is missed;
  2. `Backlog { since, after, follow }`: one `read_window(since, 200, after)` page per cycle, oldest second weighing first;
  3. `Following { cursor }`: `read_since(cursor, open set, 200)` every 10 s.
- Setting the position back to `NotStarted` (an earlier start date) reads the backlog again; tickets already sent with the same content are not resent.
- Status shows the backlog as `Backlog { since, total, sent }` ("Enviando tickets desde {data}: {sent} de {total}"); `total` is `None` when the adapter can't count.

## Open set

`Open` tickets go into `open_tickets` and are passed to every `read_since` until they come back finished, skipped, or invalid. An entry older than the edit window (30 days) is dropped. An open id that `read_since` does not return is taken as deleted at the scale: it leaves the open set and the ticket is `cancelled` (AC-36b).

## Body, fingerprint, `event_id`

- The body is `RegisterTicketBody`: absent fields are left out (never `null`), blank plates and blank codes are left out, decimals are strings without trailing zeros (`"857.5"`), times are ISO 8601 with the adapter's offset.
- Fingerprint: SHA-256 of the canonical JSON (keys sorted, no spaces) of the body without `scale_id` and `event_id`.
- `event_id` = `{brand}:{external_id}:{n}:{first 16 hex of the fingerprint}`, made once at enqueue, stored with the item, reused on every retry. `n` is the ticket's local version: +1 for every new item (an edit, a revert, "Reenviar"). An `external_id` that would make it longer than 200 characters is replaced by the first 32 hex of its SHA-256.
- Before queuing, the core checks the brand-free rules (`body::validate`): gross > 0, tare ≥ 0, second weighing not before the first, no discount on an outbound ticket, discount kg not negative and at most 3 decimal places, discount percentage from 0 to 100, total of the discounts not above net. A failure is an `Invalid` ticket.

## Outbox

SQLite at the path the shell gives (`%LOCALAPPDATA%\SCVC\Balanca\balanca.db`), WAL, `synchronous=FULL`, migrations by `PRAGMA user_version` (a database newer than the app refuses to open: `StoreError::TooNew`). One writer: the engine.

| Read | Action |
|---|---|
| finished, same fingerprint as an open item | nothing |
| finished, same fingerprint as the last sent and no open item | nothing (AC-40) |
| finished, same fingerprint as the last **failed** item | nothing until it changes or "Reenviar" (AC-44) |
| finished, other fingerprint | the open item (pending or blocked) becomes `superseded` (body deleted); a new `pending` item with `n + 1` |
| finished, back to the last sent content while the open item was never attempted | the open item is `superseded`, nothing new is sent |
| skipped (product 2), cancelled or deleted (AC-36b), or invalid | the open item, if any, is `superseded`; the ticket shows as skipped or with its problem (once, not every cycle); a ticket already sent and then moved to product 2 stays sent; one cancelled or deleted is listed under "Excluídos ou cancelados" (with the "continua no sistema" text when it was sent); nothing is ever removed in the system |
| "Reenviar" | always a new item with `n + 1`, even with the same content |

- At most one open item (`pending`, `sending`, `blocked`) per ticket (unique index).
- Items go out one at a time, oldest second weighing first. An item is `sending` while its request is in flight; at start-up `sending` becomes `pending` again with the same `event_id` (safe: the API applies an event once).
- Bodies are deleted when an item is `done`, `failed`, or `superseded`; only `pending` and `blocked` keep one. `done` and `superseded` items are deleted 30 days after they finish; `activity` keeps the last 500 lines.

## Answers

| Answer | Item | Queue |
|---|---|---|
| 201, 200 | `done`; the fingerprint becomes the last sent, the system id is kept | the offline backoff resets |
| 409 `ticket_in_stock` | `blocked`; retried every hour with the **same** `event_id` | goes on |
| 409 `ticket_conflict` | `failed`, never retried | goes on |
| 409 `event_id_reused` | `failed`; logged as a defect; "Reenviar" makes a new version | goes on |
| 409 `conflict` (concurrent write) | stays `pending`, retried after its own backoff | goes on |
| 422, 400, any other 4xx | `failed` with the code, field, and message | goes on |
| 401, 403, 404 | stays `pending` | **paused** 15 minutes, or until the setup is saved (`Command::SetupSaved`) |
| 429 | stays `pending` | paused for `Retry-After` (1 s to 1 h), else 60 s |
| 408, 5xx, timeout, connection, DNS, TLS | stays `pending` | paused with backoff 5 s doubling to 10 minutes, jitter 50-100 %, no attempt limit |

- Timeouts: 10 s to connect, 30 s per request; no redirects followed; the address must be `https://` (`http://` only for `localhost`).
- The `Date` header of every answer gives the clock skew; more than 5 minutes shows "O relógio do computador está errado."

## Scheduler (`Engine::run`)

One task owns the store and does, in a loop: a read cycle every 10 s, the edit scan every 5 minutes (only when `Following`: `read_window(max(now − 30 days, start), …)` page by page), housekeeping every hour, and sends items until the next read is due. Between them it sleeps until the next read, the next due item, or a command. Commands from the shell: `Resend`, `ResendCode`, `SetPaused` ("Pausar envio"), `SetupSaved`, `Shutdown`; closing the channel also stops it.

## Logs

`tracing` events carry only `external_id`, `event_id`, status, error code and field, counts, and timings: never bodies, names, plates, the API's message text, the key, or the SQL connection. `tests/logs.rs` checks it.

## Assumptions and open points

- `409 conflict` (two writes at once) is not in the ADR's table: treated as a transient retry of the item.
- 401/403/404 keep the item `pending` (not `failed`): nothing is discarded, as AC-27 asks.
- `event_id_reused` is `failed` (ADR) rather than retried (spec AC-27): a retry with the same id can only get the same answer.
