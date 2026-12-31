SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM farming.applications WHERE machine_id IS NOT NULL) THEN
    RAISE EXCEPTION 'farming.applications has machines';
  END IF;
END
$$;

ALTER TABLE farming.applications DROP COLUMN machine_id;
