SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM party.users WHERE email IS NULL) THEN
    RAISE EXCEPTION 'party.users has users without e-mail';
  END IF;
END
$$;

ALTER TABLE party.users ALTER COLUMN email SET NOT NULL;
