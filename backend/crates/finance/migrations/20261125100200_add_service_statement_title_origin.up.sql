-- ADR 0034 D10 migration 3 (#84, DBA DB-5): titles_origin_check gains 'service_statement'. Read
-- by content as 20261111190000 does: only the current 12-value set is accepted, anything else
-- raises. The new CHECK is NOT VALID; 20261125100300 validates it. titles_partner_check is
-- unchanged: a service receivable has a partner.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_origin_check' AND contype = 'c';
  IF def IS NULL THEN
    RAISE EXCEPTION 'titles_origin_check is missing on finance.titles or not a CHECK';
  END IF;
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF live IS DISTINCT FROM ARRAY['brokerage', 'employee_payment', 'fixation', 'freight', 'input_purchase', 'intercompany_payable', 'intercompany_receivable', 'manual', 'monthly_withholding', 'purchase', 'sale', 'withdrawal'] THEN
    RAISE EXCEPTION 'titles_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.titles RENAME CONSTRAINT titles_origin_check TO titles_origin_check_old;
  EXECUTE 'ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (''manual'', ''purchase'', ''sale'', ''fixation'', ''withdrawal'', ''freight'', ''input_purchase'', ''brokerage'', ''monthly_withholding'', ''employee_payment'', ''intercompany_receivable'', ''intercompany_payable'', ''service_statement'')) NOT VALID';
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check_old;
END $$;
