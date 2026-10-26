SET LOCAL lock_timeout = '5s';

ALTER TABLE party.users
  DROP COLUMN confirmation_channel,
  DROP COLUMN email_proven_at;
