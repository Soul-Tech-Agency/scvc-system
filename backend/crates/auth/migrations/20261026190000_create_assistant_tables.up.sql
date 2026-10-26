SET LOCAL lock_timeout = '5s';

CREATE TABLE auth.assistant_authorizations (
  id             UUID PRIMARY KEY,
  client_id      TEXT NOT NULL,
  client_name    TEXT NOT NULL,
  redirect_uri   TEXT NOT NULL,
  state          TEXT,
  code_challenge TEXT NOT NULL,
  scopes         TEXT[] NOT NULL,
  resource       TEXT NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL,
  expires_at     TIMESTAMPTZ NOT NULL,
  decided_by     UUID,
  decided_at     TIMESTAMPTZ,
  CONSTRAINT assistant_authorizations_decided CHECK ((decided_by IS NULL) = (decided_at IS NULL))
);

CREATE INDEX assistant_authorizations_created_idx ON auth.assistant_authorizations (created_at);
CREATE INDEX assistant_authorizations_decided_by_idx ON auth.assistant_authorizations (decided_by);

CREATE TABLE auth.assistant_codes (
  authorization_id UUID PRIMARY KEY REFERENCES auth.assistant_authorizations (id) ON DELETE CASCADE,
  company_id       UUID NOT NULL,
  scope            TEXT NOT NULL CHECK (scope IN ('read')),
  code_hash        TEXT NOT NULL UNIQUE,
  expires_at       TIMESTAMPTZ NOT NULL,
  used_at          TIMESTAMPTZ,
  connection_id    UUID,
  CONSTRAINT assistant_codes_used CHECK ((used_at IS NULL) = (connection_id IS NULL))
);

CREATE INDEX assistant_codes_company_idx ON auth.assistant_codes (company_id);

CREATE TABLE auth.assistant_connections (
  id                UUID PRIMARY KEY,
  user_id           UUID NOT NULL,
  company_id        UUID NOT NULL,
  client_id         TEXT NOT NULL,
  client_name       TEXT NOT NULL,
  scope             TEXT NOT NULL CHECK (scope IN ('read')),
  resource          TEXT NOT NULL,
  created_at        TIMESTAMPTZ NOT NULL,
  last_used_at      TIMESTAMPTZ,
  last_refreshed_at TIMESTAMPTZ,
  revoked_at        TIMESTAMPTZ
);

CREATE INDEX assistant_connections_company_idx ON auth.assistant_connections (company_id, user_id);
CREATE INDEX assistant_connections_user_idx ON auth.assistant_connections (user_id);

CREATE TABLE auth.assistant_tokens (
  id            UUID PRIMARY KEY,
  connection_id UUID NOT NULL REFERENCES auth.assistant_connections (id) ON DELETE CASCADE,
  kind          TEXT NOT NULL CHECK (kind IN ('access', 'refresh')),
  token_hash    TEXT NOT NULL UNIQUE,
  created_at    TIMESTAMPTZ NOT NULL,
  expires_at    TIMESTAMPTZ NOT NULL,
  spent_at      TIMESTAMPTZ
);

CREATE INDEX assistant_tokens_connection_idx ON auth.assistant_tokens (connection_id);
CREATE INDEX assistant_tokens_expires_idx ON auth.assistant_tokens (expires_at);
