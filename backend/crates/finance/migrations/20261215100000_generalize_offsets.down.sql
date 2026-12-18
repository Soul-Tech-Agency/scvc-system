SET LOCAL lock_timeout = '5s';

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  def text;
  found text[];
  kept bigint;
BEGIN
  SELECT pg_get_constraintdef(c.oid) INTO def FROM pg_constraint c
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_purpose_check';
  SELECT array_agg(m[1] ORDER BY m[1]) INTO found
    FROM regexp_matches(def, $re$'([a-z_]+)'::text$re$, 'g') AS m;
  IF found IS DISTINCT FROM ARRAY['barter', 'creditor_forgave', 'encontro', 'not_charged'] THEN
    RAISE EXCEPTION 'finance.offsets: take back the later purposes first; offsets_purpose_check is %',
      def;
  END IF;
  IF EXISTS (SELECT 1 FROM pg_constraint c
              WHERE c.conrelid = 'finance.offsets'::regclass
                AND c.conname IN ('offsets_not_charged_reason_check', 'offsets_intercompany_shape',
                                  'offsets_encontro_reason_check')) THEN
    RAISE EXCEPTION 'finance.offsets: take back the later offset migrations first';
  END IF;
  SELECT count(*) INTO kept FROM finance.offsets
   WHERE purpose <> 'barter' OR contract_id IS NULL OR sale_id IS NULL OR reason IS NOT NULL
      OR created_by IS NOT NULL OR reversed_by IS NOT NULL OR reversal_reason IS NOT NULL;
  IF kept > 0 THEN
    RAISE EXCEPTION 'finance.offsets: % offsets are not plain barter; the down would lose them', kept;
  END IF;
END $$;

ALTER TABLE finance.offsets
  DROP CONSTRAINT offsets_purpose_check,
  DROP CONSTRAINT offsets_reason_check,
  DROP CONSTRAINT offsets_purpose_shape,
  DROP CONSTRAINT offsets_reversal_shape,
  DROP CONSTRAINT offsets_reversal_reason_check,
  ALTER COLUMN contract_id SET NOT NULL,
  ALTER COLUMN sale_id SET NOT NULL,
  DROP COLUMN purpose,
  DROP COLUMN reason,
  DROP COLUMN created_by,
  DROP COLUMN reversed_by,
  DROP COLUMN reversal_reason;

SELECT finance.assert_offsets_checks_known();

DROP FUNCTION finance.assert_offsets_checks_known();
