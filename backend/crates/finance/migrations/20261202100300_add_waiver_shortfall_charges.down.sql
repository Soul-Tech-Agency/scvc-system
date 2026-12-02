-- Refuses while any shortfall charge or any title of that origin exists: the old model has no
-- place for them. titles_origin_check loses only 'waiver_shortfall_charge'.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles, finance.settings, finance.waiver_shortfall_charges,
  finance.waiver_shortfall_charge_reductions IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  IF EXISTS (SELECT 1 FROM finance.waiver_shortfall_charges)
     OR EXISTS (SELECT 1 FROM finance.titles WHERE origin = 'waiver_shortfall_charge') THEN
    RAISE EXCEPTION 'waiver shortfall charges exist: the migration cannot be reverted';
  END IF;
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_origin_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF NOT 'waiver_shortfall_charge' = ANY(live) THEN
    RAISE EXCEPTION 'titles_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
  EXECUTE format('ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (%s))',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY v)
     FROM unnest(array_remove(live, 'waiver_shortfall_charge')) AS v));
END $$;

ALTER TABLE finance.settings DROP CONSTRAINT settings_shortfall_charge_term_check,
  DROP COLUMN shortfall_charge_term_business_days;
DROP TABLE finance.waiver_shortfall_charge_reductions;
DROP TABLE finance.waiver_shortfall_charges;
