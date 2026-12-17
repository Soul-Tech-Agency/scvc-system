SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM weighing.discount_aliases WHERE unit IS NOT NULL) THEN
    RAISE EXCEPTION 'units are set: roll forward';
  END IF;
END
$$;

ALTER TABLE weighing.discount_aliases
  DROP CONSTRAINT discount_aliases_unit_check,
  DROP COLUMN unit;
