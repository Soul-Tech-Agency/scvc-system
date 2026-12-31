SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.titles WHERE machine_id IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.titles: which machine a bill is for is recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.titles DROP COLUMN machine_id;
