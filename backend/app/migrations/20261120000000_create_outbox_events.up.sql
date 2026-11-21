SET LOCAL lock_timeout = '5s';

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

CREATE INDEX events_pending_idx ON outbox.events (event_type, created_at, id) WHERE failed_at IS NULL;
