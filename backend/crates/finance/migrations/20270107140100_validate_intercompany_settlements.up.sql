SET LOCAL lock_timeout = '5s';

SELECT finance.assert_offsets_checks_known();

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.offsets
             WHERE (intercompany_settlement_id IS NOT NULL)
                   <> (purpose IN ('intercompany_offset', 'intercompany_not_charged'))) THEN
    RAISE EXCEPTION 'finance.offsets: a row does not fit offsets_intercompany_shape';
  END IF;
END $$;

ALTER TABLE finance.offsets
  VALIDATE CONSTRAINT offsets_purpose_check,
  VALIDATE CONSTRAINT offsets_intercompany_shape,
  VALIDATE CONSTRAINT offsets_intercompany_settlement_fkey;

SELECT finance.assert_offsets_checks_known();
