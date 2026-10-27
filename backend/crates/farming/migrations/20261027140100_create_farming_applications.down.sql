SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM farming.applications) THEN
    RAISE EXCEPTION 'farming.applications has rows';
  END IF;
END
$$;

DROP TABLE farming.application_items;
DROP TABLE farming.applications;
