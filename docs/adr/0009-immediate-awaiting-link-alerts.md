# ADR 0009: Immediate alerts for tickets awaiting a link

**Status:** accepted (2026-10-30, user: the ceiling, no alert on a user's correction, summaries without producer codes; technical parameters by the Software Architect), not built · **Author:** Software Architect · **Spec:** [immediate-awaiting-alert](../product/features/immediate-awaiting-alert.md) (#69) · **User decisions:** [decisions](../delivery/decisions.md), 2026-10-30 (Q-1 to Q-6, and the night entry on the mechanism) · **Related:** ADR 0006 (the scale desktop app) and ADR 0008 (tickets removed at the scale), both on `build/scale-app` · **Proposal it comes from:** `inbox/reports/prancheta-immediate-awaiting-alert.md` (outside the repository)

## Context

A ticket imported from the scale whose product or producer code has no link stays in `AwaitingLinks`. Today `weighing`'s hourly `AlertAwaitingTicketsUseCase` tells the scale's responsible only after 24 h, then every 24 h (`TicketsAwaitingStockDetected`, a count per scale). The user wants: one WhatsApp message per ticket as it arrives, naming the ticket, the producer and the missing code; one summary when the scale app is catching up on old tickets; nothing between 22:00 and 06:00 (held tickets go at 06:00, as one summary when more than 3); no reminder; never for `Skipped` tickets (pesagem avulsa, Lenha's "não vai ao estoque"); a ticket linked meanwhile is never announced.

Constraints: `notification`'s index already gives `weighing` the decision of when to alert and about what; `notification` finds recipients, renders and sends. The import must never fail because of a message. The producer's name and code are personal data (a scale may use a CPF as the code). WhatsApp goes through Evolution/Baileys (a WhatsApp Web session), which can be restricted for bursts of automated messages. ADR 0006 assumed `POST /tickets` would not change.

## Decision

1. **The scale app marks catch-up sends with a request header**, `X-Scale-Catch-Up: <episode id>`, not a body field, so the mark stays out of every comparison the import makes (unchanged resend, `event_id_reused`, the app's fingerprint). Only an integration key's request counts; it changes only the alert.
2. **`weighing` owns the decision and its state**: an alert is decided when the import puts a ticket into `AwaitingLinks`; it goes at once, or is held (night, catch-up, ceiling) in `weighing.ticket_alerts` and released by a job every minute, which drops tickets that left `AwaitingLinks`. `DispatchAwaitingAlertsUseCase` replaces the hourly job; there is no reminder.
3. **Two new kernel events**: `TicketAwaitingLinkDetected` (one ticket, **sensitive**: it carries the producer's name and code) and `TicketsAwaitingLinkSummarized` (a scale; counts and product codes only). `notification` sends both to the responsible, or else the owners, by WhatsApp.
4. **A ceiling of 20 single-ticket messages per scale per hour**; the rest of that hour goes as one summary when the hour ends.
5. **Release behind a switch**, `AWAITING_ALERT_MODE` (`hourly` | `immediate`), so the backend ships before the app version that sends the header and the immediate mode is turned on only after the site's app is updated.
6. **`sensitive` widens** from "carries a secret" to "carries a secret or one person's data meant for one recipient": never logged, payload cleared when it fails for good, never re-queued. `TicketAwaitingLinkDetected` has no expiry, so its subscriber never skips it for age.

## Options considered

| Option | Why not |
|---|---|
| Body field `catch_up` | must be excluded from three data comparisons in two code bases; a mistake turns a resend into an "update" or a 409 |
| Server-side rule by age or burst (R1, R2) | rejected by the user (Q-5) |
| Hold and summarize in `notification` | `notification` would have to know ticket statuses and links to drop linked tickets; its index says the publisher decides |
| Producer name fetched by `notification` through a port to `weighing` | a new cross-module port for one field; events already carry names (`WithholdingTaxPaymentChanged`); `sensitive` covers the outbox |
| No ceiling | storm risk from an old or faulty app, and a ban risk for the WhatsApp number (user rejected "no ceiling") |

## Consequences

- `POST /tickets` gains an optional header (ADR 0006's "no API change" no longer holds for slice #69). Old apps keep working; their catch-up is the normal flow, bounded by the ceiling.
- One additive table in `weighing`; `weighing.ticket_stock.alerted_at` stays as history (no drop, no backfill). Tickets already in `AwaitingLinks` at release get no new alert.
- `TicketsAwaitingStockDetected` stops being published; its subscriber stays one release (events already in the outbox), and the `TicketsAwaitingStock` template stays in `notification`'s enum and `CHECK` for good (old deliveries hold it).
- `notification` gets `APP_URL` (already read by `app` for `auth`) to build the link.
- Messages leave within about a minute of the import in the day flow; a failure is retried by the outbox (10 attempts, about 3 h) without touching the import.

## Contracts

### C1. Scale app → API: `X-Scale-Catch-Up` (slices W and D)

- `POST /tickets` takes the optional header `X-Scale-Catch-Up`: 1 to 64 characters of `[A-Za-z0-9-]` (the app sends a lowercase hyphenated UUID). Any other value: **400 `bad_request`**, nothing saved.
- Read only when the caller is an integration key; from a user's session it is ignored (no error). Never stored on the ticket, never in the ticket's audit, never in the answer; the answers and status codes of `POST /tickets` don't change.
- It matters only when this request moves the ticket into `AwaitingLinks` (C3).
- Documented in `openapi.json` as an optional header parameter of `POST /tickets`; the app's contract test checks it there.

**The app's episode** (slice D, ADR 0006's app): one id per catch-up episode, stored in `balanca.db` (new table `catch_up`: `id`, `reason` = `first_run` | `cursor_behind` | `resumed`, `started_at`, `ended_at`; additive migration by `user_version`), surviving link drops and restarts. It starts when the app (re)starts sending and:
1. it is the first run, or the start date was moved earlier (`first_run`);
2. `read_since` returned a full page of 200 (`cursor_behind`);
3. the sender starts (the app opened, or the setup saved) or resumes after any pause (link down, 5xx, 429, "Configuração inválida", and the operator's "Pausar envio") with **4 or more** pending items not queued by "Reenviar" (`resumed`): the check runs once, at the first send after the start or the pause.

Every item enqueued before the episode started (whatever read queued it: a rare edit among them is then summarized instead of alerted alone) and every item read while the cursor is behind carries the header, but only while its episode is open: an item of an episode already ended (a retry after a 409 `ticket_in_stock`, for example) goes without it. The thresholds are app constants: `CATCH_UP_RESUMED_MIN = 4`, and the page size 200. The episode ends when `read_since` returns less than a full page and no episode item is pending. The window rescan, the `TicketsLog` feed and "Reenviar" never carry it. The status screen shows "Pondo em dia" while an episode is open. The header holds no ticket data and may be logged.

### C2. Events (slice K)

In `shared_kernel::events`, published by `weighing`, consumed by `notification`:

```rust
pub struct TicketAwaitingLinkDetected {          // TYPE "TicketAwaitingLinkDetected", SENSITIVE = true
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_id: Uuid,
    pub scale_code: String,
    pub second_weighing_at: DateTime<Utc>,
    pub producer_name: Option<String>,           // as the scale sent it
    pub missing_product: Option<MissingProduct>, // at least one of the two is Some
    pub missing_producer: Option<MissingProducer>,
    pub held: bool,                              // released in the morning
}
pub struct MissingProduct { pub code: String, pub name: Option<String> }
pub struct MissingProducer { pub code: Option<String> } // None: the ticket has no Producer participant

pub struct TicketsAwaitingLinkSummarized {       // TYPE "TicketsAwaitingLinkSummarized", SENSITIVE = false
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub reason: AwaitingSummaryReason,           // catch_up | night | ceiling
    pub ticket_count: i64,                       // >= 1
    pub from: DateTime<Utc>,                     // earliest second_weighing_at
    pub to: DateTime<Utc>,                       // latest
    pub product_codes: Vec<MissingProduct>,      // distinct, at most 10, ordered by code
    pub product_code_count: i64,                 // distinct product codes in total
    pub producer_code_count: i64,                // distinct producer codes; never the codes
}
```

`AwaitingSummaryReason` serializes in snake_case; the kernel's event tests list both with their fields. The kernel's events doc changes `sensitive`'s definition as in Decision 6.

### C3. `weighing` (slice W)

**When.** In `register` (a new ticket, or the scale's resend applied as an update), in the same transaction, when the ticket's `stock_status` **becomes** `AwaitingLinks` and it has no row in `weighing.ticket_alerts`:
- missing codes: the product alias is unlinked → `missing_product`; the `Producer` participant's alias is neither linked nor `own_stock` → `missing_producer` with its code; no `Producer` participant at all → `missing_producer` with `code: None` (the message says the ticket came without a producer);
- `AWAITING_ALERT_MODE=hourly`: nothing (the old job runs);
- with a catch-up header → row `held`, reason `catch_up`;
- else, now in 22:00–06:00 `America/Sao_Paulo` → `held`, `night`, `due_at` the next 06:00;
- else, 20 rows of this scale with reason `immediate` and `settled_at` in the last 60 minutes → `held`, `ceiling`, `due_at` the start of the next hour;
- else → row `sent`, reason `immediate`, and `TicketAwaitingLinkDetected` published in the transaction.

Never: a ticket moved to `AwaitingLinks` by a user's correction (`PATCH /tickets/{id}`), by `repost`, or by a job; a `Skipped` ticket (it never enters `AwaitingLinks`).

**Catch-up due time.** All held `catch_up` rows of one `(scale_id, catch_up_id)` share `due_at` = the latest row's `created_at` + 10 minutes, capped at the first row's `created_at` + 2 hours; each new row updates the batch's `due_at`. Past the cap, the next row starts a new batch under the same id. **Spacing (amended 2026-10-31):** two `catch_up` summaries of one scale are at least 10 minutes apart; when a batch falls due sooner after the last one (the newest `settled_at` of a `sent` `catch_up` row of the scale), its rows' `due_at` moves to that last + 10 minutes and they join the next summary. So a scale sends at most 6 catch-up summaries an hour, whatever ids the client sends.

**Table `weighing.ticket_alerts`** (additive migration, `SET lock_timeout = '5s'`):

| Column | Type | Rules |
|---|---|---|
| `ticket_id` | `UUID` PK | 1:1 with `weighing.tickets` (FK, `ON DELETE CASCADE`) |
| `company_id`, `scale_id` | `UUID NOT NULL` | |
| `status` | `TEXT NOT NULL` | `held`, `sent`, `dropped` (`CHECK`) |
| `reason` | `TEXT NOT NULL` | `immediate`, `catch_up`, `night`, `ceiling` (`CHECK`) |
| `catch_up_id` | `TEXT` | set only when `reason = 'catch_up'` (`CHECK`) |
| `due_at` | `TIMESTAMPTZ` | null exactly when `reason = 'immediate'` (`CHECK`); kept after release as history |
| `created_at` | `TIMESTAMPTZ NOT NULL` | |
| `settled_at` | `TIMESTAMPTZ` | null only while `held` (`CHECK`) |

Indexes: `(due_at) WHERE status = 'held'`; `(scale_id, settled_at) WHERE reason = 'immediate'` (the ceiling's count). No names, codes or weights. Deleted with the ticket's purge and the company's.

**The job.** `DispatchAwaitingAlertsUseCase` (`System`), run by `app` every minute through `dispatch_awaiting_alerts(pool, request_id)`, replacing `alert_awaiting_tickets` in the schedule (the hourly job runs only with `AWAITING_ALERT_MODE=hourly`). It takes the `held` rows with `due_at <= now()`, across companies (acting with `Actor::system(None, company_id)`), grouped as below, each group in its own transaction, locking the rows (`FOR UPDATE SKIP LOCKED`, so two instances never send twice):
1. rows whose ticket is no longer `AwaitingLinks`, or is removed → `dropped`;
2. the rest, by group:
   - all due `catch_up` rows of one scale, **whatever their `catch_up_id`** (amended 2026-10-31: the id only sets the due time; batches due together go as one message, so a client that changes the id cannot multiply messages), or `ceiling` rows of one scale and hour → one `TicketsAwaitingLinkSummarized` (`reason` `catch_up` / `ceiling`); if now is in the quiet hours, the rows' `due_at` moves to 06:00 instead and they join that morning's group;
   - at 06:00, every remaining `held` row of a scale (night rows, plus catch-up and ceiling rows moved to the morning): **more than 3** → one summary with `reason` `night`; **3 or fewer** → one `TicketAwaitingLinkDetected` each, `held: true`, **for the night rows only**; the moved `catch_up` rows go as one `catch_up` summary and the moved `ceiling` rows as one `ceiling` summary (amended 2026-10-31: a row held for a summary never becomes a single message; only a ticket that arrived at night can);
3. the rows become `sent` with `settled_at`, the events are published in the same transaction, and one `ActionPerformed` per group (`weighing.ticket_alert.dispatch`) holds the scale, the counts and the ticket ids, no personal fields.

Night-released single messages don't count toward the ceiling.

**Docs updated in the build:** `crates/weighing/docs/stock.md` (Alerts), `scales-and-import.md` (the header), `integration.md` (events, audit), `CLAUDE.md` (the table).

### C4. `notification` (slice N)

- `SendAwaitingLinkAlertUseCase` and `SendAwaitingLinkSummaryUseCase` (`System`), subscribers of the two events; recipients as today's alert: the responsible if still a member (`RecipientDirectory.members`), else the company's owners; WhatsApp only, proven phones only. Nobody reachable: the inbox entry is recorded, nothing fails.
- New `Template` values `TicketAwaitingLink` (`ticket_awaiting_link`) and `TicketsAwaitingLinkSummary` (`tickets_awaiting_link_summary`), added to the enum and the `CHECK`; `TicketsAwaitingStock` stays.
- `{link}` = `{APP_URL}/balanca/tickets?situacao=awaiting_links&balanca={scale_id}&periodo=todos` (the tickets screen's pt-BR query parameters, confirmed by the frontend). Dates and times in Brasília time.
- Texts: the PO writes them in the spec; the contract fixes only what they hold. The single message: the scale's name, `scale_code`, the weighing's date and time, the producer's name (when present), the missing product's code and name and/or the missing producer's code, the link, and a "durante a noite" mention when `held`. The summary: the scale's name, `ticket_count`, the date range, the reason in words, the listed product codes and names (with "e mais N" when `product_code_count` exceeds the list), `producer_code_count` as a number, the link. Never a name or a producer code.
- The producer's name and code never go to a log (only `LogGateway`, in development, writes texts).
- `TicketsAwaitingStockDetected`'s subscriber stays until the release after `immediate` is on.

### C5. `app` (slice K)

- `AWAITING_ALERT_MODE`: `hourly` (default) or `immediate`; any other value refuses to start. `hourly` schedules the old job and makes `register` write no alert rows; `immediate` schedules `dispatch_awaiting_alerts` every minute and not the old job.
- `APP_URL` handed to `notification` (required when `immediate`).
- Subscribers of the two new events registered for `notification`.

### C6. Frontend (slice F)

None: the tickets list already opens filtered from `situacao=awaiting_links&balanca=<scale_id>&periodo=todos` (its pt-BR query parameters), with no new code. Slice F only checks the link from a message.

## Slices and order

| Slice | Owner | Depends on |
|---|---|---|
| K | `backend-dev` Integration: C2, C5 | this ADR |
| W | `backend-dev` Owns `weighing`: C1 (API side), C3 | K's event types |
| N | `backend-dev` Owns `notification`: C4 | K's event types; parallel with W |
| D | Desktop engineer on `build/scale-app`: C1 (app side) | the header contract only; parallel with K, W, N |
| F | `frontend-qa` (optional): C6, the link opens the filtered list | parallel |

**Release:** K+W+N with `hourly` → D released and the site's app updated → `immediate` → the next release removes the switch, the old job and the old subscriber.

## Risks

- WhatsApp restriction of the number: the ceiling, summaries and night hold reduce volume; the operator watches the number.
- An app episode misjudged (e.g. 3 queued tickets after a drop go as 3 single messages): accepted; thresholds are app constants.
- Quiet hours use the server's clock in `America/Sao_Paulo`; per-company time zones are not modelled anywhere in the backend.
