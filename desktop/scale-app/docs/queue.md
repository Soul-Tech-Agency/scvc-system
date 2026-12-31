# Queue, event id, answers, and scheduler

Implements ADR 0006 Decisions 4, 5, 11, and 16 in `crates/core` (`body.rs`, `store.rs`, `answer.rs`, `api.rs`, `engine.rs`, `presence.rs`), and the app side of ADR 0008. Texts the operator reads are in `texts.rs`.

## Start date and read position

- The setup's **start date** (`StartPoint`: a date and the setup's IANA zone, default `America/Sao_Paulo`) is required (Q-1, user, 2026-10-28). `since()` is that date's local midnight. Every finished ticket whose second weighing is on or after it is sent, oldest first; older ones are never sent (the core drops them even if an adapter returns them).
- `ReadPosition` (table `read_position`, one row, JSON) moves through:
  1. `NotStarted`: the first cycle takes `start_cursor(since)` (and `count_window(since)` for the progress, when the adapter has it) **before** reading the backlog, so nothing that finishes during the backlog is missed;
  2. `Backlog { since, after, follow }`: one `read_window(since, 200, after)` page per cycle, oldest second weighing first;
  3. `Following { cursor }`: `read_since(cursor, open set, 200)` every 10 s.
- Setting the position back to `NotStarted` (an earlier start date) reads the backlog again; tickets already sent with the same content are not resent.
- **The driver and the carrier of the old tickets (#180).** Before every read the engine asks the adapter whether it can read both (`ScaleSource::transport_allowed`). `settings.transport_since` keeps the moment of the first yes, or `no`. That first yes, also after a `no`, sets the position back to `NotStarted`, once: a ticket that has one of the two has another fingerprint and goes again, the others don't, and a restart goes on from the page it was at. `Backlog.sent` then counts only what was sent from that moment on, without a total ("120 enviados"), because most tickets don't go again. Going back to a version that doesn't read the two (0.1.1) and then to this one doesn't repeat it, because `transport_since` stays: a ticket the older version sent without them, and already past the 30 days, stays without them. While it is `no`, the tickets go without both and the status screen says so (`texts::TRANSPORT_NOT_ALLOWED`). A change of the scale or the database erases the key.
- Status shows the backlog as `Backlog { since, total, sent }` ("Enviando tickets desde {data}: {sent} de {total}"); `total` is `None` when the adapter can't count, and in the pass over the old tickets of #180.

## Open set

`Open` tickets go into `open_tickets` and are passed to every `read_since` until they come back finished, skipped, or invalid. An `Open` read with `closing_since` (weighed, only waiting for the scale to close it: BJ inbound without `PesoFinalTotal`) keeps that time; the status screen shows "{n} tickets de entrada esperam o peso final da balança há mais de 24 horas. …" for those weighed more than `CLOSING_WARN_HOURS` (24, PROVISIONAL: my number and text, the spec has none) ago. An entry older than the edit window (30 days) is dropped. An open id that `read_since` does not return: if the system never accepted it (no 2xx), it leaves the open set and the ticket is `cancelled`, with no alert (AC-57); if the system accepted it, it stays open and follows the removal rules below (two absences in a row, or a delete row, then `present: false`).

## Open list (tickets in progress, BAL-01)

What the 10-second `read_since` returns as `Open` is also sent to `PUT /scales/{scale_id}/open-tickets`, so the system shows the trucks at the scale (`open_list.rs`; the server's rules are in `backend/crates/weighing/docs/scales-and-import.md`). No other query is made.

- **Body:** each open ticket with what the adapter knows (`SourceRead::Open::details`); `awaiting_final_weight` when it has `closing_since`, else `weighing`; at most 200, the newest. A ticket with an excluded product has no details and is never sent. A held ticket (final weight, AC-18a) is finished at the scale, so it is not in the list.
- **When:** once on start, when the list changes, and every 5 minutes. Never during the backlog, and never after a failed read: an old list would look current.
- **Only the newest list, in memory:** no queue, no outbox row, no retry of an old one.
- **It never holds a ticket.** It goes only when there is nothing to send and at least 2 seconds to the next read; the next read, a due ticket or a command cuts it. "Pausar envio" and every pause of the queue stop it too.
- **A failure is silent:** no pause, no activity, no text on the status screen, one log line with the status and the count. Wait before the next try: 404, 405, 401, 403 and other refusals 1 hour (a server without the route); 400 and 422 5 minutes; 429 its `Retry-After`, 1 minute to 1 hour; 408, 5xx, no answer or cut 1 minute.

## Body, fingerprint, `event_id`

- The body is `RegisterTicketBody`: absent fields are left out (never `null`), blank plates and blank codes are left out, decimals are strings without trailing zeros (`"857.5"`), times are ISO 8601 with the adapter's offset.
- Fingerprint: SHA-256 of the canonical JSON (keys sorted, no spaces) of the body without `scale_id` and `event_id`.
- `event_id` = `{brand}:{external_id}:{n}:{first 16 hex of the fingerprint}`, made once at enqueue, stored with the item, reused on every retry. `n` is the ticket's local version: +1 for every new item (an edit, a revert, "Reenviar"). An `external_id` that would make it longer than 200 characters is replaced by the first 32 hex of its SHA-256.
- Before queuing, the core checks the brand-free rules (`body::validate`): gross > 0, tare ≥ 0, gross not below tare (`WeightOutOfRange`, checked before the discounts), second weighing not before the first, no discount on an outbound ticket, discount kg not negative and at most 3 decimal places, discount percentage from 0 to 100, total of the discounts not above net. A failure is an `Invalid` ticket.

## Outbox

SQLite at the path the shell gives (`%LOCALAPPDATA%\SCVC\Balanca\balanca.db`), WAL, `synchronous=FULL`, migrations by `PRAGMA user_version` (a database newer than the app refuses to open: `StoreError::TooNew`; migration 2 adds `tickets.last_failed_fp`; migration 3 adds the removal columns of `tickets`, `presence_reports` and `change_marks`; migration 4 adds `tickets.presence_refused`; migration 5 adds `tickets.held`, `tickets.held_override_fp`, which only the versions before #179 write (read once more at the start, see Outbox), and `open_tickets.closing_since`). **Backfill limit:** migration 3 fills `first_sent_at` from `sent_at`, which for a ticket sent more than once is its **last** accepted send, not its first. The app only uses it as the floor of `removed_at_scale_at`, so for those tickets a delete time between the real first send and the last one is left out of the report (the report still goes, without the field; the server's own floor is `created_at` − 5 minutes). Tickets sent after the update keep their real first send. One writer: the engine.

| Read | Action |
|---|---|
| finished, same fingerprint as an open item | nothing |
| finished, same fingerprint as the last sent and no open item | nothing (AC-40) |
| finished, same fingerprint as the last **failed** item | nothing until it changes or "Reenviar" (AC-44); after the ticket was held or invalid it goes again, because the final weight fixed at the scale does not change the fingerprint |
| finished, ticket removed in the system (`presence_closed_code` = `ticket_conflict`) | nothing is queued, and it leaves the held and the invalid ones; only "Reenviar" sends it (#180) |
| finished, other fingerprint | the open item (pending or blocked) becomes `superseded` (body deleted); a new `pending` item with `n + 1` |
| finished, back to the last sent content while the open item was never attempted | the open item is `superseded`, nothing new is sent |
| held (`SourceRead::Held`, AC-18a), content not sent yet | the open item, if any, is `superseded` (also a pending one with the same fingerprint: `PesoFinalTotal` is not in the fingerprint); the ticket is `invalid` with `held = 1`: counted as "Retidos (peso final)" (`Counts::held`, `ListKind::Held`), not in "Com erro" nor `Counts::invalid`; a changed content holds again. Its row says what to do under the problem (`ListRow::hint`): `texts::HELD`; `texts::HELD_CHANGE` when the system already has an earlier content of it; or, when the ticket has a discount above 0% that the app does not know (`ReadNote::DiscountNotSent`), `texts::unknown_discount`, kept after a line break in `tickets.problem` |
| held, content already sent (`Store::held_passes`: `last_sent_fp`), also when only the driver and the carrier are new (`body::fingerprint_without_transport`) | handled as finished: only those two can be new (#180), so what an older version sent anyway is not held again, and its "Reenviar" works; a refusal of it stays in "Com erro" |
| skipped (product 2), cancelled or deleted (AC-36b), or invalid | the open item, if any, is `superseded`; the ticket shows as skipped or with its problem (once, not every cycle); a ticket already sent and then moved to product 2 stays sent; one cancelled or deleted is listed under "Excluídos ou cancelados" (with the "continua no sistema" text when it was sent); nothing is ever removed in the system |
| "Reenviar" | a new item with `n + 1`, even with the same content; a held ticket is refused with its problem and nothing is queued (#179: the weight that enters is always the scale's); refused with "Este ticket já está na fila." while an item of the ticket is pending or sending (a blocked one is replaced) |

- **The final weight is not in the fingerprint** (`PesoFinalTotal` is a check, never sent): a held ticket and the same ticket accepted later have one fingerprint. So a pending item whose final weight turns wrong is held by the hold, not by a new fingerprint. There is no tolerance to change (BAL-14) and no way to send it as it is (user, 2026-12-29, BAL-13; #179): a held ticket leaves when it is fixed at the scale. The check never holds content already sent.
- At most one open item (`pending`, `sending`, `blocked`) per ticket (unique index).
- Items go out one at a time: the tickets the system never accepted first, then the ones sent again, each group oldest second weighing first (#180: a truck weighed while the old tickets are filled in doesn't wait for them). An item is `sending` while its request is in flight; at start-up `sending` becomes `pending` again with the same `event_id` (safe: the API applies an event once).
- **What an older version queued with "Enviar mesmo assim" is never sent** (#179): the queue goes before the first rescan, so at start-up (`Store::recover`) its item becomes `superseded` and the ticket is held with "Ticket {código}: o peso final não bate com o da balança."; the next read puts the two weights in the text, or queues the ticket if it was fixed. Content the system already has goes on. One whose answer was lost may be in the system and still shows as held.
- Bodies are deleted when an item is `done`, `failed`, or `superseded`; only `pending` and `blocked` keep one. `activity` keeps the last 500 lines.
- Retention (`Store::housekeeping`, hourly, the first one an hour after the app starts): from **20 days** waiting the status screen warns ("{n} tickets esperam há mais de 20 dias. O mais antigo sai da fila em {data} se não for enviado; depois disso, use Reenviar.", {data} never in the past; my text, the spec has none); a `pending` or `blocked` item enqueued more than **30 days** ago (user, 2026-12-29; it was 90) becomes `failed` with code `queue_expired`, its body deleted ("Ticket {código}: ficou mais de 30 dias sem ser enviado e saiu da fila. Use Reenviar.", in the error list and the activity).
- **Nothing leaves the queue silently** (user, 2026-12-29). An item already past the limit when the app starts (an update over an old queue file, a computer off for weeks) has that first hour to be sent; one that can't go is then listed. A listed one stays in "Com erro", with no time limit, until "Reenviar" sends it, as it is at the scale now. What is done to it at the scale (changed, no longer sent, deleted) also takes it off the list, but only if the app sees it: in the scale's log or, except for a deletion, with the weighing still inside the window. An expired ticket is usually older than the window, so in practice it is "Reenviar". The tickets themselves are only ever read at the scale.
- **Before anything is erased, the person reads how many tickets left the queue without being sent and are still in "Com erro".** They are the expired ones, an expired correction of a ticket already sent included; the refused and the held ones are not counted. `Store::unsent` adds the items that still wait, which only the uninstaller's question can show: the change of the scale or the database is refused while there are any (`setup.md`). An expired ticket never refuses that change: one deleted at the scale could not be sent any more and would block it for good.
- `done` and `superseded` rows are deleted 30 days after they finish; the other `failed` rows (API text, `event_id`) are deleted 30 days after they failed, and the ticket keeps only that item's fingerprint (`tickets.last_failed_fp`) so the same content is still not queued again (AC-44) until it changes or "Reenviar". One of these therefore leaves the "Com erro" list 30 days after it failed (QA Security, low 1).
- Writes are committed per ticket (each `offer`/`withdraw` is its own transaction) and the read position after the page, not "enqueue + cursor advance" in one transaction as ADR 0006 Decision 14 words it; a failed write (disk full) or a crash mid-page reads the page again, and the fingerprints make that a no-op, so nothing is lost or sent twice (Maestro, 2026-10-29: the per-ticket commit is accepted).

## Answers

| Answer | Item | Queue |
|---|---|---|
| 201, 200 | `done`; the fingerprint becomes the last sent, the system id is kept | the offline backoff resets |
| 409 `ticket_in_stock` | `blocked`; retried every hour with the **same** `event_id` | goes on |
| 409 `ticket_conflict` | `failed`, never retried. When the system had already accepted the ticket and nobody asked for this send ("Reenviar"): `superseded`, and the ticket is closed as a presence report closes it, with no error (`Store::mark_gone`, #180) | goes on |
| 409 `event_id_reused` | `failed`; logged as a defect; "Reenviar" makes a new version | goes on |
| 409 `conflict` (concurrent write) | stays `pending`, retried after its own backoff | goes on |
| 404 with code `not_found` | stays `pending` | **paused** 15 minutes, or until the setup is saved (the scale does not exist) |
| 404 with any other code or none (wrong route, an HTML page) | stays `pending` | paused with the offline backoff, cause `server_error` ("O sistema respondeu de um jeito inesperado…"; status card: confira o endereço) |
| 422, 400, any other 4xx | `failed` with the code, field, and message | goes on |
| 401, 403 | stays `pending` | **paused** 15 minutes, or until the setup is saved (`Command::SetupSaved`, or `settings::save` directly) |
| 429 | stays `pending` | paused for `Retry-After` (1 s to 1 h), else 60 s |
| 408, 5xx, timeout, connection, DNS, TLS | stays `pending` | paused with backoff 5 s doubling to 10 minutes, jitter 50-100 %, no attempt limit |

- Any HTTP answer clears an `offline` or `server_error` pause (also `ticket_in_stock` and other non-final answers); `status()` ignores a pause whose time has passed.
- Timeouts: 10 s to connect, 30 s per request; no redirects followed; the address must be `https://` (`http://` only for `localhost`); an answer body over 1 MiB is not read (the status code still counts).
- "Reenviar" after a lost answer is a correction, not a second ticket: the system keeps `external_id` unique per scale and a new `event_id` for it updates that ticket (backend `scales-and-import.md`); `tests/queue.rs` checks that the body keeps the same `external_id` and only `n` changes.
- The `Date` header of every answer gives the clock skew; more than 5 minutes shows how far and which way (slice 3, above).

## Scheduler (`Engine::run`)

One task owns the store and does, in a loop: a read cycle every 10 s, the last 2 days again every 30 s, the edit scan every 5 minutes, housekeeping every hour, and sends items until the next read is due. Between them it sleeps until the next read, the next due item, or a command. Commands from the shell: `Resend`, `ResendCode`, `SetPaused` ("Pausar envio"), `SetupSaved`, `TryNow` ("Tentar agora": lifts an offline wait and reads at once), `Shutdown`; closing the channel also stops it.

- **Reading pace (user, 2026-12-29).** New and open tickets and the change log every 10 s; the last 2 days again every 30 s (`recent_scan`), for a change that leaves no row in the scale's log; the 30-day window every 5 minutes (`edit_scan`). Both rescans run only when `Following` and with room on the disk: `read_window(max(now − days, start), …)` page by page. Only the 5-minute one looks for deleted tickets.
- **Light on the scale's computer.** The 30-second read goes right after a 10-second read that worked, so it stops while the scale can't be read; it never shares the turn of the 5-minute scan, which starts its 30 s again; and after one that took more than 2 s (`RECENT_SLOW`) the next is skipped: at least 60 s pass from its end, with a line in the log. One task makes every read, so two never run at once. Each one is a connection per 200 tickets of the 2 days; with none, a connection and one query, or two when the scale weighed something in the last 4 days (`OPEN_LOOKBACK_DAYS`).
- **Clock.** The pace runs on a monotonic timer: setting the computer's date or time doesn't stop or repeat the reads. The 2 days and the 30 days are counted back from the computer's clock, so a wrong clock moves them until it is corrected (the start date is still the limit); new tickets and the change log follow their own cursors.
- **A wait written with the clock ahead.** The next try of a ticket or of a deletion notice (`next_attempt_at`) and the pause of the queue (`paused_until`) are stored as times of the computer's clock, and none is ever longer than an hour. So one more than **2 hours** ahead (`store::WAIT_LIMIT_HOURS`) was written while the clock was ahead, and counts as over wherever it is read: once the clock is corrected the queue goes on by itself, at once or within 2 hours, with the same `event_id`. The list of tickets in progress, kept only in memory, follows the same rule; the wait after a failing send step doesn't, and restarting the app clears it.
- A local database error in a read, a rescan, housekeeping, or a send step is logged with its code only (`EngineError::code`, e.g. `store_sqlite_diskfull`) and published through `Engine::fault()`; the status screen shows "Envio parado: erro no banco local do aplicativo" with the code, and the tray is Parado. A successful read or send clears it. Scale database errors are not faults: they show as "Sem conexão com o banco da balança".
- A failing send step waits 5 s, doubling to 5 minutes, before the next try (no busy loop).

## Tickets removed at the scale (slice 3)

ADR 0006 Decision 16 and ADR 0008; AC-48 to AC-57. The app only reads the scale and tells the system; nothing is removed by itself.

**Change log.** After every successful read cycle the engine calls `ScaleSource::read_changes(cursor, start date, 200)`, up to 25 pages per cycle. The cursor is opaque: the adapter's `next` is stored as it is (`settings.change_cursor`), only after its page is handled, and handed back unchanged; `None` starts at the start date. `Ok(None)` means the brand has no change log: deletes are found by absence only. A failed log read is a scale error for the cycle ("Sem conexão com o banco da balança"); it is never read as "no changes" and never confirms a delete. Marks already handled are dropped by `(external_id, kind, at)` (`change_marks`, kept 2 days), so the adapter's overlap costs nothing. A mark that can't be handled now (the PC's clock reads a sentinel year) keeps the cursor before its page: the page is read again next cycle and only the unhandled marks act. `future_rows` (distinct log rows dated after the PC's clock, counted by the adapter) is summed over the pages of one cycle and kept as the value of the **last** cycle (a gauge, not a total) for "Copiar diagnóstico" ("linhas no futuro"); a failed log read leaves the last value. The warning in the log is written only when the value changes, not every cycle.

| Mark | Ticket in the app | Action |
|---|---|---|
| any | unknown, or closed by the system | nothing |
| `Updated`, `Other` | known | `read_one`, then the fingerprint (a new version if it differs). `Other` is counted, with its last raw value, for "Copiar diagnóstico"; it never raises an alert |
| `Deleted` | never accepted by the system | `read_one` absent: taken out of the queue, `cancelled` (AC-57) |
| `Deleted` | accepted, `read_one` absent | **removed**, confirmed in this cycle; the mark's time goes as `removed_at_scale_at` |
| `Deleted` | accepted, `read_one` present | **suspeito**: checked with `read_one` every cycle; absent confirms it; present 10 minutes after the row's own time (`DataAlteracao`, the mark's `at`) clears it, so an old row with the ticket present is cleared at once (PROVISIONAL, Maestro 2026-10-29) |

**Absence without a log row** (AC-48): every 5-minute rescan, an accepted ticket of the window (second weighing at least 1 day after the window's start) that the full rescan did not return and `read_one` does not find is absent once; a second time in a row it is removed (no `removed_at_scale_at`). Presence in between starts over. The 30-second read of the last 2 days sees only part of the window, so a ticket it does not return counts for nothing here (user, 2026-12-29). Removed tickets of any age are read again on every rescan, so one that comes back is seen (AC-54, SA-19).

**Presence wins** (AC-54): any real read of a removed ticket brings it back (`tickets.state` back to `sent`), and its next version, if the content changed, is queued as usual. `present: true` is reported only when the system may hold the alert (it accepted `present: false`, or a report that may have reached it was superseded).

**Reports.** `tickets` keeps what the app saw (`removal_state`, `presence_changed_at`, `removed_at_scale_at`) and what the system last accepted (`reported_presence`: present by default, `absent`, or `unknown` when a report that may have reached it was superseded). After each read and rescan, a ticket whose two differ gets one `presence_reports` item (one open per ticket): `PUT /scales/{scale_id}/tickets/{external_id}/presence` with `present`, `observed_at` (the moment of the change, the setup zone's offset) and, for `present: false`, `removed_at_scale_at` only when it is not the year 0001 or 9999, not later than `observed_at` + 5 minutes, and not earlier than the first accepted send. Every path segment is percent-encoded except `A-Z a-z 0-9 - _ ~`; an id the URL can't carry (empty, `.`, `..`) is refused locally as a defect. Reports go before ticket sends (a priority, not a block: a report that waits does not hold the ticket's new version).

| Answer | Report | Queue |
|---|---|---|
| 2xx (204) | `done`; `reported_presence` updated | goes on |
| 404 `scale_ticket_not_found`, 409 `ticket_conflict` | `closed`: the ticket is no longer watched; not an error, not listed or counted on the status screen (AC-55, user decision 2026-10-29), only in "Copiar diagnóstico" | goes on |
| 401, 403 | stays `pending` | paused, as for a ticket |
| 422 `invalid`, 400, other 4xx | `failed`, in "Com erro", never retried by itself: the refused value is kept on the ticket (`presence_refused`), so the 30-day purge of failed rows does not resend it; a new change at the scale (back, or removed again) clears it; on `observed_at` the text points at a slow clock | goes on |
| 422 `clock_skew` | stays `pending`; retried after 1 hour with a new `observed_at` read then; the status screen shows why | goes on |
| 429 `too_many_requests` | every report waits `Retry-After` (1 s to 1 h, else 60 s), same body | goes on |
| 429 `scale_removal_limit` | retried after 1 hour, same body | goes on |
| 404 `not_found`, 404 `route_not_found`, 404 without the API's error body, 405 with or without a body (e.g. `method_not_allowed`) | no route yet (an unknown route answered 404 `not_found` until 2026-12-01 and answers 404 `route_not_found` since, `backend/docs/http.md`; ADR 0008 amended 2026-10-30): every report is held and retried after 1 hour; the status screen says so in neutral words (`PRESENCE_ROUTE_MISSING`: no route yet **or** the scale not found, since a removed scale with nothing left to import is never caught by `POST /tickets`). Not a pause: a missing scale is caught by the import, where `POST /tickets` 404 `not_found` pauses with `ScaleNotFound` | goes on |
| 409 other (`conflict`) | retried after its own backoff | goes on |
| 408, 5xx, timeout, no link | stays `pending`, same body | the offline backoff |

**Status screen.** `engine::removal_status_of`: the counts (removed with the alert, reports waiting or failed, closed), the clock against the API's `Date` header ("O relógio deste computador está {n} minutos|horas|dias adiantado|atrasado em relação ao sistema. …", over 5 minutes), and the notices: of reports that wait on the clock or the route, and of the permission missing to read the driver and the carrier (#180). "Excluídos na balança" (the counter and the list) holds only sent tickets removed at the scale whose alert is in the system (`PresenceCounts::removed`), with the AC-56 text. A ticket never sent and deleted is not listed (AC-36b, AC-57); one the system answered is gone is closed and shown nowhere on the screen (AC-55, user decision 2026-10-29). `engine::change_log_diagnostics`: whether the brand has a log, the unknown kinds, and "edição sem registro no log" (a rescan edit that no mark announced in the previous 10 minutes, ADR 0006 Decision 16 item 4).

## Lists (status screen)

`engine::list_of(store, kind, offset, limit)`: newest first, 20 per page. `Errors`: invalid tickets (their problem text) and each ticket's latest `failed` or `blocked` item (the answer text; blocked ones with the next try); a failed item of a ticket that later became invalid, skipped, or cancelled is not listed (nor counted). `Sent`: tickets with a send time, newest first, `corrected` when more than one version was accepted, those from before and from after `transport_since` counted apart: the driver and the carrier filled in are not a correction (#180). The body isn't kept after a send, so the first real correction after that moment of a ticket sent before it isn't marked either. `Ignored` ("Ignorados e excluídos"): skipped (product 2) tickets and sent tickets removed at the scale with the alert open (AC-56 text). Never-sent deleted tickets and tickets the system no longer has are not listed.

"Reenviar" texts: queued → "Ticket {código}: na fila para envio." (the screen says "Na fila; vai sair quando a conexão voltar." while offline); "Este ticket já está na fila."; "O ticket {código} é do produto 2 e não é enviado."; "O ticket {código} ainda não foi finalizado na balança."; by number, unknown → "Não encontramos o ticket {código} na balança.".

## Logs

`tracing` events carry only `external_id`, `event_id`, status, error code and field, counts, and timings: never bodies, names, plates, the API's message text, the key, or the SQL connection. `tests/logs.rs` checks it.

## Assumptions and open points

- `409 conflict` (two writes at once) is not in the ADR's table: treated as a transient retry of the item.
- 401/403/404 keep the item `pending` (not `failed`): nothing is discarded, as AC-27 asks.
- The 30-day limit on waiting items is the user's (2026-12-29; it was QA Security's 90). The warning from 20 days is our number, and the 30-day purge of the other failed rows is QA Security's (2026-10-29), not the spec's.
- `event_id_reused` is `failed` (ADR) rather than retried (spec AC-27): a retry with the same id can only get the same answer.
