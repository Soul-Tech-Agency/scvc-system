SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM fiscal.profiles
    WHERE series IS NULL OR series = 0 OR next_number IS NULL OR next_number = 1000000000
  ) THEN
    RAISE EXCEPTION 'a profile has an empty series or counter, series 0, or an exhausted counter; the empty start cannot be reverted';
  END IF;
END
$$;

ALTER TABLE fiscal.profiles
  DROP CONSTRAINT profiles_series_check,
  ADD CONSTRAINT profiles_series_check CHECK (series BETWEEN 1 AND 999),
  DROP CONSTRAINT profiles_next_number_check,
  ADD CONSTRAINT profiles_next_number_check CHECK (next_number BETWEEN 1 AND 999999999),
  ALTER COLUMN series SET DEFAULT 1,
  ALTER COLUMN series SET NOT NULL,
  ALTER COLUMN next_number SET DEFAULT 1,
  ALTER COLUMN next_number SET NOT NULL;
