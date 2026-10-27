SET LOCAL lock_timeout = '5s';

ALTER TABLE auth.assistant_codes DROP CONSTRAINT assistant_codes_scope_check;
ALTER TABLE auth.assistant_codes ADD CONSTRAINT assistant_codes_scope_check
  CHECK (scope IN ('read', 'partners_titles'));
ALTER TABLE auth.assistant_connections DROP CONSTRAINT assistant_connections_scope_check;
ALTER TABLE auth.assistant_connections ADD CONSTRAINT assistant_connections_scope_check
  CHECK (scope IN ('read', 'partners_titles'));

CREATE TABLE auth.assistant_confirmations (
  id            UUID PRIMARY KEY,
  token_hash    TEXT NOT NULL UNIQUE,
  batch_sha256  TEXT NOT NULL,
  user_id       UUID NOT NULL,
  company_id    UUID NOT NULL,
  connection_id UUID NOT NULL,
  tool          TEXT NOT NULL,
  item_count    INTEGER NOT NULL CHECK (item_count BETWEEN 1 AND 100),
  created_at    TIMESTAMPTZ NOT NULL,
  expires_at    TIMESTAMPTZ NOT NULL
);

CREATE INDEX assistant_confirmations_expires_idx ON auth.assistant_confirmations (expires_at);

CREATE TABLE auth.assistant_confirmation_items (
  confirmation_id UUID NOT NULL REFERENCES auth.assistant_confirmations (id) ON DELETE CASCADE,
  index           INTEGER NOT NULL,
  item_sha256     TEXT NOT NULL,
  state           TEXT NOT NULL CHECK (state IN ('pending', 'running', 'done', 'failed')),
  started_at      TIMESTAMPTZ,
  status          SMALLINT,
  response        JSONB,
  finished_at     TIMESTAMPTZ,
  PRIMARY KEY (confirmation_id, index)
);
