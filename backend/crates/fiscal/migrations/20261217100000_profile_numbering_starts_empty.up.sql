SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.profiles
  ALTER COLUMN series DROP DEFAULT,
  ALTER COLUMN series DROP NOT NULL,
  ALTER COLUMN next_number DROP DEFAULT,
  ALTER COLUMN next_number DROP NOT NULL,
  DROP CONSTRAINT profiles_series_check,
  ADD CONSTRAINT profiles_series_check CHECK (series BETWEEN 0 AND 999);
