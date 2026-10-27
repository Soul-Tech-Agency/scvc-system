SET LOCAL lock_timeout = '5s';

ALTER TABLE party.users
  ADD COLUMN phone_proven_at TIMESTAMPTZ;
