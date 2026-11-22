SET LOCAL lock_timeout = '5s';

ALTER TABLE party.users
  ADD COLUMN email_verified_at TIMESTAMPTZ,
  ADD COLUMN phone_verified_at TIMESTAMPTZ;
