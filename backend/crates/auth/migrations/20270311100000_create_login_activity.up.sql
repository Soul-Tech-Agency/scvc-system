SET LOCAL lock_timeout = '5s';

CREATE TABLE auth.login_activity (
  id          UUID PRIMARY KEY,
  kind        TEXT NOT NULL CHECK (kind IN ('login_try', 'confirmation_try', 'code_request')),
  account_key TEXT NULL,
  source_key  TEXT NULL,
  user_id     UUID NULL,
  occurred_at TIMESTAMPTZ NOT NULL,
  CHECK (kind = 'code_request' OR account_key IS NOT NULL)
);

CREATE INDEX login_activity_account_idx ON auth.login_activity (account_key, occurred_at);
CREATE INDEX login_activity_source_idx ON auth.login_activity (source_key, occurred_at);
CREATE INDEX login_activity_user_idx ON auth.login_activity (user_id, occurred_at);

CREATE TABLE auth.login_notices (
  user_id     UUID PRIMARY KEY,
  notified_at TIMESTAMPTZ NOT NULL
);
