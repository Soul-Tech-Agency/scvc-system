SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM farming.harvest_records) THEN
    RAISE EXCEPTION 'farming.harvest_records has rows';
  END IF;
END
$$;

DROP TABLE farming.harvest_records;
