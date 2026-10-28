SET LOCAL lock_timeout = '5s';

ALTER TABLE auth.assistant_codes DROP CONSTRAINT assistant_codes_scope_check;
ALTER TABLE auth.assistant_codes ADD CONSTRAINT assistant_codes_scope_check
  CHECK (scope IN ('read', 'partners_titles', 'full'));
ALTER TABLE auth.assistant_connections DROP CONSTRAINT assistant_connections_scope_check;
ALTER TABLE auth.assistant_connections ADD CONSTRAINT assistant_connections_scope_check
  CHECK (scope IN ('read', 'partners_titles', 'full'));
