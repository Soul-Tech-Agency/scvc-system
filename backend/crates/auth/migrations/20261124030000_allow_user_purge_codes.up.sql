SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM auth.login_codes
    WHERE (purpose IN ('company_purge', 'user_purge')) <> (purge_request_id IS NOT NULL)
  ) THEN
    RAISE EXCEPTION 'auth.login_codes has a code whose purge_request_id does not match its purpose';
  END IF;
END
$$;

ALTER TABLE auth.login_codes
  DROP CONSTRAINT login_codes_purpose_check,
  ADD CONSTRAINT login_codes_purpose_check
    CHECK (purpose IN ('sign_up', 'login', 'contact_change', 'company_purge', 'user_purge')),
  DROP CONSTRAINT login_codes_purge_request_check,
  ADD CONSTRAINT login_codes_purge_request_check
    CHECK ((purpose IN ('company_purge', 'user_purge')) = (purge_request_id IS NOT NULL));
