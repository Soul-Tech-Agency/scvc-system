SET LOCAL lock_timeout = '5s';

CREATE TABLE auth.assistant_connection_companies (
  id             UUID PRIMARY KEY,
  connection_id  UUID NOT NULL REFERENCES auth.assistant_connections (id) ON DELETE CASCADE,
  company_id     UUID NOT NULL,
  scope          TEXT NOT NULL CHECK (scope IN ('read', 'partners_titles', 'full')),
  added_at       TIMESTAMPTZ NOT NULL,
  last_used_at   TIMESTAMPTZ,
  removed_at     TIMESTAMPTZ,
  removed_by     UUID,
  removed_reason TEXT CHECK (removed_reason IN ('member', 'owner', 'membership_lost', 'company_disabled', 'company_removed')),
  CONSTRAINT assistant_connection_companies_removed CHECK ((removed_at IS NULL) = (removed_reason IS NULL))
);

CREATE UNIQUE INDEX assistant_connection_companies_active_uq
  ON auth.assistant_connection_companies (connection_id, company_id) WHERE removed_at IS NULL;
CREATE INDEX assistant_connection_companies_company_idx
  ON auth.assistant_connection_companies (company_id) WHERE removed_at IS NULL;
CREATE INDEX assistant_connection_companies_connection_idx
  ON auth.assistant_connection_companies (connection_id);

CREATE INDEX assistant_connections_replace_idx
  ON auth.assistant_connections (user_id, client_id) WHERE revoked_at IS NULL;

CREATE TABLE auth.assistant_code_companies (
  authorization_id UUID NOT NULL REFERENCES auth.assistant_codes (authorization_id) ON DELETE CASCADE,
  company_id       UUID NOT NULL,
  scope            TEXT NOT NULL CHECK (scope IN ('read', 'full')),
  PRIMARY KEY (authorization_id, company_id)
);

ALTER TABLE auth.assistant_connections
  ADD COLUMN revoked_reason TEXT CHECK (revoked_reason IN
    ('member', 'owner', 'assistant', 'oauth_revoke', 'token_reuse', 'member_or_company', 'user_removed', 'no_company', 'replaced'));

ALTER TABLE auth.assistant_connections ADD COLUMN redirect_uri TEXT;

ALTER TABLE auth.assistant_connections
  ADD COLUMN ever_multi_company BOOLEAN NOT NULL DEFAULT false;

UPDATE auth.assistant_connections c SET redirect_uri = (
  SELECT a.redirect_uri
  FROM auth.assistant_codes k
  JOIN auth.assistant_authorizations a ON a.id = k.authorization_id
  WHERE k.connection_id = c.id
  ORDER BY a.created_at DESC, a.id DESC
  LIMIT 1);

ALTER TABLE auth.assistant_connections ALTER COLUMN company_id DROP NOT NULL;
ALTER TABLE auth.assistant_connections ALTER COLUMN scope DROP NOT NULL;
ALTER TABLE auth.assistant_codes ALTER COLUMN company_id DROP NOT NULL;
ALTER TABLE auth.assistant_codes ALTER COLUMN scope DROP NOT NULL;

INSERT INTO auth.assistant_connection_companies
  (id, connection_id, company_id, scope, added_at, last_used_at)
SELECT gen_random_uuid(), id, company_id, scope, created_at, last_used_at
FROM auth.assistant_connections;

UPDATE auth.assistant_connections c SET ever_multi_company = true
WHERE (SELECT count(*) FROM auth.assistant_connection_companies r
       WHERE r.connection_id = c.id) > 1;

INSERT INTO auth.assistant_code_companies (authorization_id, company_id, scope)
SELECT authorization_id, company_id, scope
FROM auth.assistant_codes
WHERE used_at IS NULL AND scope IN ('read', 'full');

DO $$
DECLARE
  connections bigint;
  copied bigint;
  codes bigint;
  copied_codes bigint;
BEGIN
  SELECT count(*) INTO connections FROM auth.assistant_connections;
  SELECT count(*) INTO copied
  FROM auth.assistant_connection_companies r
  JOIN auth.assistant_connections c
    ON c.id = r.connection_id AND c.company_id = r.company_id AND c.scope = r.scope
   AND c.created_at = r.added_at AND c.last_used_at IS NOT DISTINCT FROM r.last_used_at
  WHERE r.removed_at IS NULL;
  SELECT count(*) INTO codes FROM auth.assistant_codes
  WHERE used_at IS NULL AND scope IN ('read', 'full');
  SELECT count(*) INTO copied_codes
  FROM auth.assistant_code_companies r
  JOIN auth.assistant_codes c
    ON c.authorization_id = r.authorization_id AND c.company_id = r.company_id AND c.scope = r.scope;
  IF connections <> copied OR codes <> copied_codes THEN
    RAISE EXCEPTION 'assistant companies backfill mismatch: connections % copied %, codes % copied %',
      connections, copied, codes, copied_codes;
  END IF;
END $$;
