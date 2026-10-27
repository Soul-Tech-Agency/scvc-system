SET LOCAL lock_timeout = '5s';

ALTER TABLE party.users
  DROP COLUMN phone_proven_at;
