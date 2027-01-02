SET LOCAL lock_timeout = '5s';

CREATE UNIQUE INDEX users_proven_phone_key ON party.users (phone)
  WHERE deleted_at IS NULL AND phone_proven_at IS NOT NULL;

DROP INDEX party.users_phone_key;
