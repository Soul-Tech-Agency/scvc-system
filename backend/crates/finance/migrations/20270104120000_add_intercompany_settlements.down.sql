SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets, finance.intercompany_settlements IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.intercompany_settlements)
     OR EXISTS (SELECT 1 FROM finance.offsets
                WHERE purpose = 'intercompany_not_charged' OR intercompany_settlement_id IS NOT NULL) THEN
    RAISE EXCEPTION 'finance has settlements between companies: this migration does not go back';
  END IF;
END $$;

SELECT finance.assert_offsets_checks_known();

ALTER TABLE finance.offsets DROP CONSTRAINT offsets_intercompany_shape;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.offsets'::regclass AND contype = 'c' AND conname = 'offsets_purpose_check';
  SELECT array_agg(v[1] ORDER BY n) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
  IF live IS NULL OR NOT 'intercompany_not_charged' = ANY (live) THEN
    RAISE EXCEPTION 'offsets_purpose_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.offsets RENAME CONSTRAINT offsets_purpose_check TO offsets_purpose_check_old;
  EXECUTE format('ALTER TABLE finance.offsets ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s))',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
     FROM unnest(array_remove(live, 'intercompany_not_charged')) WITH ORDINALITY AS m (v, n)));
  ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check_old;
END $$;

ALTER TABLE finance.offsets DROP COLUMN intercompany_settlement_id;
DROP TABLE finance.intercompany_settlements;

SELECT finance.assert_offsets_checks_known();
