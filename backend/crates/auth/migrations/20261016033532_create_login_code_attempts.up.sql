SET LOCAL lock_timeout = '5s';

CREATE TABLE auth.login_code_attempts (
  id            UUID PRIMARY KEY,
  user_id       UUID NOT NULL,
  login_code_id UUID NOT NULL,
  attempted_at  TIMESTAMPTZ NOT NULL
);

CREATE INDEX login_code_attempts_user_idx ON auth.login_code_attempts (user_id, attempted_at);
