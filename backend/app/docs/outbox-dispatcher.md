# Outbox dispatcher

```sql
CREATE TABLE outbox.events (
  id              UUID PRIMARY KEY,
  event_type      TEXT NOT NULL,
  payload         JSONB NOT NULL,
  sensitive       BOOLEAN NOT NULL DEFAULT false,
  created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
  attempts        INT NOT NULL DEFAULT 0,
  next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  last_error      TEXT,
  failed_at       TIMESTAMPTZ
);

CREATE INDEX events_pending_idx ON outbox.events (created_at, id) WHERE failed_at IS NULL;
```

- Every module's subscribers are registered at startup. The dispatcher only takes event types that have at least one subscriber, so an event published before its subscriber exists waits until it does (or until its company is purged, see below).
- There are two dispatchers in the process (`Dispatcher::codes_and_others`), each with its own `LISTEN` and its own batches: one for the events that send a code to a person or lead to one (`CODE_EVENTS`: `LoginCodeRequested`, `UserRegistered`, `ContactChangeRequested`, `CompanyPurgeRequested`), so that a code doesn't wait behind the other messages, and one for all the others. A new event that leads to a code goes into `CODE_EVENTS`. All the subscribers of an event type are in the same dispatcher, because the event is deleted when the subscribers of the dispatcher that took it succeed. Events of different types have no order between them, as before with the retries.
- It wakes up on `LISTEN outbox`, for a notice with the type of an event it delivers or without a type, and every 5 seconds as a fallback. Then, while there are events: it opens a transaction, takes up to 20 with `outbox::claim`, hands each one to every subscriber of its type, one after the other, and commits.
- Each subscriber call has 30 seconds. A call that takes longer is canceled and counts as a failure, as does a panic, so a stuck subscriber never holds the batch's row locks for good.
- When all of an event's subscribers succeed, the event is deleted (`outbox::delete`). When one fails, `outbox::retry` records the error and schedules a new attempt with exponential backoff; after the 10th attempt, the event gets `failed_at` and stays in the table to be investigated, with its payload cleared if it is sensitive. A failed event is never deleted automatically, but for the ones of a purged company (see below).
- An event that fails for good is logged at `error` level, with its id and type. The operator puts failed events back in the queue with the binary's `requeue-failed` command, in the server's console (EasyPanel): `requeue-failed --id <uuid>` for one event, or `requeue-failed --type <EventType>` for every failed event of a type. It calls the kernel's `outbox::requeue`, prints how many events went back, and exits. Sensitive events, whose payload was cleared, never go back: a login code has expired by then anyway.
- A retried event goes to all of its subscribers again; their inboxes make that harmless.
- **A purged company.** On `CompanyPurged`, after every other subscriber, `src/outbox_events.rs` deletes with `outbox::purge_company` the company's events that nobody will deliver: the ones that failed for good and the ones of a type without a subscriber in this version. The company's events that wait for a subscriber stay and are delivered as usual. The failed ones that still count after the purge go back to the queue instead, with no attempts: the change records (`ActionPerformed`), without `before` and `after`; the request records (`RequestHandled`), whole, as `audit` keeps them; and the notice that the company's file is ready (`CompanyExportReady`). An event is the company's when its payload has that `company_id`, so the ones without a company, and the sensitive ones already cleared, stay.
  - When it deleted something, it logs at `info` how many events of each type, and records one `ActionPerformed` (`outbox.company_purged`). The number is only in the log: the record reaches `audit` after the purge, which clears its content. It has no inbox: when `CompanyPurged` is delivered again, it also deletes what failed since. An event of the company that fails for good after that stays, as any other.
  - It is registered last (`subscribers` in `main.rs`), because the types with a subscriber are the ones of the subscribers before it: a module registered after it would lose its pending events of the purged company.
- Logs never include payloads, only the event's id and type.
