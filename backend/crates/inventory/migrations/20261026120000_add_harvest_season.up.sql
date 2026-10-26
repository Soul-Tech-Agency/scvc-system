SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.harvests
  ADD COLUMN season TEXT CONSTRAINT harvests_season_check CHECK (season IN ('first', 'second', 'third'));

ALTER TABLE inventory.harvests
  ADD CONSTRAINT harvests_no_overlap_per_season EXCLUDE USING gist (
    company_id WITH =,
    crop WITH =,
    (COALESCE(season, '')) WITH =,
    daterange(starts_on, ends_on, '[]') WITH &&
  ) WHERE (deleted_at IS NULL);

ALTER TABLE inventory.harvests DROP CONSTRAINT harvests_no_overlap;
