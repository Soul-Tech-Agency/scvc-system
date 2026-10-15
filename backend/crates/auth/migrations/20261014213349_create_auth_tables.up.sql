SET LOCAL lock_timeout = '5s';

CREATE TABLE auth.login_codes (
  id               UUID PRIMARY KEY,
  user_id          UUID NOT NULL,
  purpose          TEXT NOT NULL CHECK (purpose IN ('sign_up', 'login', 'contact_change', 'company_purge')),
  purge_request_id UUID,
  channel          TEXT NOT NULL CHECK (channel IN ('email', 'whatsapp')),
  destination      TEXT NOT NULL,
  code_hash        TEXT NOT NULL,
  attempts         SMALLINT NOT NULL DEFAULT 0 CHECK (attempts >= 0),
  expires_at       TIMESTAMPTZ NOT NULL,
  used_at          TIMESTAMPTZ,
  created_at       TIMESTAMPTZ NOT NULL,
  CONSTRAINT login_codes_purge_request_check
    CHECK ((purpose = 'company_purge') = (purge_request_id IS NOT NULL))
);

CREATE INDEX login_codes_user_idx ON auth.login_codes (user_id, created_at);
CREATE INDEX login_codes_destination_idx ON auth.login_codes (destination, created_at);

CREATE TABLE auth.sessions (
  id         UUID PRIMARY KEY,
  user_id    UUID NOT NULL,
  token_hash TEXT NOT NULL,
  ip         TEXT,
  user_agent TEXT,
  created_at TIMESTAMPTZ NOT NULL,
  expires_at TIMESTAMPTZ NOT NULL,
  ended_at   TIMESTAMPTZ
);

CREATE UNIQUE INDEX sessions_token_hash_key ON auth.sessions (token_hash);
CREATE INDEX sessions_user_idx ON auth.sessions (user_id, created_at DESC, id DESC);

CREATE TABLE auth.integration_keys (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  name        TEXT NOT NULL,
  secret_hash TEXT NOT NULL,
  last_four   VARCHAR(4) NOT NULL,
  permissions TEXT[] NOT NULL CHECK (cardinality(permissions) > 0),
  created_by  UUID NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  revoked_at  TIMESTAMPTZ
);

CREATE UNIQUE INDEX integration_keys_company_name_key ON auth.integration_keys (company_id, name) WHERE revoked_at IS NULL;
CREATE INDEX integration_keys_company_idx ON auth.integration_keys (company_id, created_at DESC, id DESC) WHERE revoked_at IS NULL;

CREATE TABLE auth.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
