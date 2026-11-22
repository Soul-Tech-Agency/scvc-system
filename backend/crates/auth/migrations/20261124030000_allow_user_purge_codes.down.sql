SET LOCAL lock_timeout = '5s';

DELETE FROM auth.login_codes WHERE purpose = 'user_purge';

ALTER TABLE auth.login_codes
  DROP CONSTRAINT login_codes_purpose_check,
  ADD CONSTRAINT login_codes_purpose_check
    CHECK (purpose IN ('sign_up', 'login', 'contact_change', 'company_purge')),
  DROP CONSTRAINT login_codes_purge_request_check,
  ADD CONSTRAINT login_codes_purge_request_check
    CHECK ((purpose = 'company_purge') = (purge_request_id IS NOT NULL));
