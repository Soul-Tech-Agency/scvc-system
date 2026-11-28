-- Refuses while any service statement title exists: the narrower CHECK would refuse it.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  IF EXISTS (SELECT 1 FROM finance.titles WHERE origin = 'service_statement') THEN
    RAISE EXCEPTION 'service statement titles exist: the title origin migration cannot be reverted';
  END IF;
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_origin_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF live IS DISTINCT FROM ARRAY['brokerage', 'employee_payment', 'fixation', 'freight', 'input_purchase', 'intercompany_payable', 'intercompany_receivable', 'manual', 'monthly_withholding', 'purchase', 'sale', 'service_statement', 'withdrawal'] THEN
    RAISE EXCEPTION 'titles_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
  EXECUTE 'ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (''manual'', ''purchase'', ''sale'', ''fixation'', ''withdrawal'', ''freight'', ''input_purchase'', ''brokerage'', ''monthly_withholding'', ''employee_payment'', ''intercompany_receivable'', ''intercompany_payable''))';
END $$;
