# Outbox and inbox (feature `postgres`)

The `outbox.events` table is created by `app`'s migration (see `app/docs/outbox-dispatcher.md`): `id`, `event_type`, `payload` (the whole envelope, `JSONB`), `sensitive`, `created_at`, `attempts`, `next_attempt_at`, `last_error`, `failed_at`. Each module's first migration creates its inbox:

```sql
CREATE TABLE <module>.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
```

```rust
pub mod outbox {
    pub async fn enqueue(conn: &mut PgConnection, action: &ActionPerformed, events: &[EventEnvelope]) -> Result<(), RepositoryError>;
    pub async fn enqueue_events(conn: &mut PgConnection, events: &[EventEnvelope]) -> Result<(), RepositoryError>;
    pub async fn claim(conn: &mut PgConnection, event_types: &[String], limit: i64) -> Result<Vec<EventEnvelope>, RepositoryError>;
    pub async fn delete(conn: &mut PgConnection, id: Uuid) -> Result<(), RepositoryError>;
    pub async fn retry(conn: &mut PgConnection, id: Uuid, error: &str) -> Result<(), RepositoryError>;
    pub async fn requeue(conn: &mut PgConnection, id: Option<Uuid>, event_type: Option<&str>) -> Result<u64, RepositoryError>;
    pub async fn purge_company(conn: &mut PgConnection, company_id: Uuid, delivered_types: &[String], kept_types: &[&str]) -> Result<Vec<(String, i64)>, RepositoryError>;
}

pub mod inbox {
    pub async fn record(conn: &mut PgConnection, table: &'static str, entry: &InboxEntry) -> Result<bool, RepositoryError>;
    pub async fn contains(conn: &mut PgConnection, table: &'static str, entry: &InboxEntry) -> Result<bool, RepositoryError>;
}
```

- `enqueue` writes the `ActionPerformed` and the events. `enqueue_events` is only for writes that change no data (e.g., `inventory` refusing a ticket). Both end with one `pg_notify('outbox', <event type>)` for each type written, which Postgres delivers on commit, so that only the dispatcher of that type wakes. `enqueue_events(&[])` writes nothing and sends no notification.
- `claim`, `delete`, and `retry` are used only by `app`'s dispatcher, inside its transaction:

```sql
SELECT id, payload, attempts FROM outbox.events
WHERE failed_at IS NULL AND next_attempt_at <= now() AND event_type = ANY($1)
ORDER BY created_at, id
LIMIT $2
FOR UPDATE SKIP LOCKED;

UPDATE outbox.events SET
  attempts        = attempts + 1,
  last_error      = $2,
  next_attempt_at = now() + LEAST(power(2, attempts) * interval '5 seconds', interval '1 hour'),
  failed_at       = CASE WHEN attempts + 1 >= 10 THEN now() END,
  payload         = CASE WHEN attempts + 1 >= 10 AND sensitive THEN '{}'::jsonb ELSE payload END
WHERE id = $1;
```

- `claim` with no event types returns nothing. A stored envelope that `claim` can't decode isn't returned: it goes to `retry`, so it follows the backoff and ends failed instead of blocking every batch.
- `requeue` is used only by `app`'s `requeue-failed` command. It takes an id, an event type, or both, puts the matching failed events that aren't sensitive back in the queue, returns how many, and ends with a `pg_notify` of an empty text, which wakes every dispatcher. With neither an id nor a type, it returns 0 and changes nothing:

```sql
UPDATE outbox.events SET
  attempts        = 0,
  last_error      = NULL,
  failed_at       = NULL,
  next_attempt_at = now()
WHERE failed_at IS NOT NULL AND NOT sensitive
  AND ($1::uuid IS NULL OR id = $1)
  AND ($2::text IS NULL OR event_type = $2);
```

- `purge_company` is used only by `app`'s `CompanyPurged` subscriber. It puts the company's failed events of `kept_types` back in the queue, as `requeue` does, a change record without its `before` and `after`, then deletes the ones that failed for good and the ones of a type outside `delivered_types` (the types with a subscriber), and returns how many of each type:

```sql
DELETE FROM outbox.events
WHERE payload -> 'payload' ->> 'company_id' = $1::text
  AND (failed_at IS NOT NULL OR event_type <> ALL($2))
RETURNING event_type;
```

- `inbox::record` runs `INSERT ... ON CONFLICT DO NOTHING` and returns `true` when it inserted. `table` is a constant such as `"weighing.inbox"`, so the SQL is built with `AssertSqlSafe(format!(...))`; a `table` that isn't a lowercase `schema.table` is refused with `RepositoryError::Unexpected`.
- `inbox::contains` is for a subscriber whose effect can't be in the transaction (sending a message): it checks before acting.

## Period locks (ADR 0045 D1, R2.7)

`shared_kernel::period_lock` holds the advisory locks of the period close, one key per company-month:

- `period_key(company_id: Uuid, month: NaiveDate) -> String`: `period:<company_id>:<yyyy-mm>`, the uuid lowercase and hyphenated, the month the 1st of the month in Brasília (only its year and month are read). `finance.period_key` in SQL gives the same text.
- `share_periods(conn: &mut PgConnection, periods: &[(Uuid, NaiveDate)])` takes `pg_advisory_xact_lock_shared(hashtextextended(key, 0))` for a writer; `hold_periods` (same arguments) takes `pg_advisory_xact_lock` for a close or a reopen. Both return `Result<(), RepositoryError>`.
- Each one deduplicates the keys and sorts them as strings, so every module takes them in the same global order, reads `current_setting('lock_timeout')`, sets it to `5s` with `set_config(…, true)`, takes one lock per key, then restores the earlier value, so the rest of the transaction keeps its own timeout. An empty list takes nothing and leaves the timeout alone.
- They run inside a READ COMMITTED transaction, as its first locks (step −1, before any row lock). A lock timeout (`55P03`) or a deadlock (`40P01`) is `RepositoryError::Conflict(CONTENTION)` (through `contention`), answered as the generic 409 `conflict`; an event's transaction fails and the outbox delivers it again.
