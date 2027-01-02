SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM party.users WHERE deleted_at IS NULL GROUP BY phone HAVING count(*) > 1
  ) THEN
    RAISE EXCEPTION 'party.users has several users not removed with the same phone';
  END IF;
END $$;

CREATE UNIQUE INDEX users_phone_key ON party.users (phone) WHERE deleted_at IS NULL;

DROP INDEX party.users_proven_phone_key;
