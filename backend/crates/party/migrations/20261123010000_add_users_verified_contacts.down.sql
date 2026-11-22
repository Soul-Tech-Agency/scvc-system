SET LOCAL lock_timeout = '5s';

ALTER TABLE party.users
  DROP COLUMN phone_verified_at,
  DROP COLUMN email_verified_at;
