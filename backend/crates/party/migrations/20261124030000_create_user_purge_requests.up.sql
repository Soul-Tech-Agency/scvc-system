SET LOCAL lock_timeout = '5s';

CREATE TABLE party.user_purge_requests (
  id         UUID PRIMARY KEY,
  user_id    UUID NOT NULL REFERENCES party.users (id) ON DELETE CASCADE,
  channel    TEXT NOT NULL CHECK (channel IN ('email', 'whatsapp')),
  status     TEXT NOT NULL CHECK (status IN ('awaiting_code', 'scheduled', 'canceled')),
  purge_at   TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT user_purge_requests_purge_at_check CHECK (
    (status <> 'awaiting_code' OR purge_at IS NULL)
    AND (status <> 'scheduled' OR purge_at IS NOT NULL)
  )
);

CREATE UNIQUE INDEX user_purge_requests_open_user_key
  ON party.user_purge_requests (user_id)
  WHERE status IN ('awaiting_code', 'scheduled');
CREATE INDEX user_purge_requests_user_idx ON party.user_purge_requests (user_id);
CREATE INDEX user_purge_requests_due_idx
  ON party.user_purge_requests (purge_at)
  WHERE status = 'scheduled';
