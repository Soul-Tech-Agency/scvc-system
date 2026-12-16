-- ADR 0037 D3 R2 step 2 and Delta 7 section 7.5 (#121 B3): titles_origin_check and
-- commissions_origin_check widened by content with 'sale_allocation' (the titles' with or without
-- the waiver's 'waiver_shortfall_charge'), NOT VALID, validated by 20261211130100; a
-- 'sale_allocation' receivable is covered by a live note of its allocation's sale. Changes no row.
SET LOCAL lock_timeout = '5s';
LOCK TABLE finance.titles, finance.commissions IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
  known TEXT[] := ARRAY['brokerage', 'employee_payment', 'fixation', 'freight', 'input_purchase', 'intercompany_payable', 'intercompany_receivable', 'manual', 'monthly_withholding', 'purchase', 'sale', 'service_statement', 'withdrawal'];
  widened TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_origin_check' AND contype = 'c';
  IF def IS NULL THEN
    RAISE EXCEPTION 'titles_origin_check is missing on finance.titles or not a CHECK';
  END IF;
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF 'sale_allocation' = ANY(live) THEN
    RETURN;
  END IF;
  IF live IS DISTINCT FROM known
     AND live IS DISTINCT FROM (SELECT array_agg(v ORDER BY v) FROM unnest(known || 'waiver_shortfall_charge'::text) AS v) THEN
    RAISE EXCEPTION 'titles_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  SELECT array_agg(v ORDER BY v) INTO widened FROM unnest(live || 'sale_allocation'::text) AS v;
  ALTER TABLE finance.titles RENAME CONSTRAINT titles_origin_check TO titles_origin_check_old;
  EXECUTE format('ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (%s)) NOT VALID',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY v) FROM unnest(widened) AS v));
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check_old;
END $$;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.commissions'::regclass AND conname = 'commissions_origin_check'
    AND contype = 'c';
  IF def IS NULL THEN
    RAISE EXCEPTION 'commissions_origin_check is missing on finance.commissions or not a CHECK';
  END IF;
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF 'sale_allocation' = ANY(live) THEN
    RETURN;
  END IF;
  IF live IS DISTINCT FROM ARRAY['fixed', 'purchase', 'sale'] THEN
    RAISE EXCEPTION 'commissions_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.commissions RENAME CONSTRAINT commissions_origin_check
    TO commissions_origin_check_old;
  ALTER TABLE finance.commissions ADD CONSTRAINT commissions_origin_check
    CHECK (origin IN ('fixed', 'purchase', 'sale', 'sale_allocation')) NOT VALID;
  ALTER TABLE finance.commissions DROP CONSTRAINT commissions_origin_check_old;
END $$;

CREATE OR REPLACE VIEW finance.titles_missing_invoice AS
SELECT t.company_id, t.id AS title_id
FROM finance.titles t
WHERE t.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1 FROM finance.document_links l
    JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
    WHERE l.company_id = t.company_id AND l.title_id = t.id AND l.unlinked_at IS NULL
      AND l.doc_type = 'nota_fiscal' AND d.purged_at IS NULL
  )
  AND NOT EXISTS (
    SELECT 1 FROM finance.fiscal_notes fn
    WHERE fn.company_id = t.company_id AND fn.status = 'active'
      AND fn.operation = t.origin AND fn.operation_id = t.origin_id
  )
  AND NOT EXISTS (
    SELECT 1 FROM finance.fiscal_notes fn
    WHERE fn.company_id = t.company_id AND fn.status = 'active' AND fn.title_id = t.id
  )
  AND NOT EXISTS (
    SELECT 1 FROM finance.fiscal_notes fn
    WHERE fn.invoice_id = t.fiscal_invoice_id AND fn.company_id = t.company_id
      AND fn.status = 'active'
  )
  AND NOT EXISTS (
    SELECT 1 FROM finance.sale_allocations a
    JOIN finance.fiscal_notes fn
      ON fn.company_id = a.company_id AND fn.status = 'active'
     AND fn.operation = 'sale' AND fn.operation_id = a.sale_id
    WHERE t.origin = 'sale_allocation' AND a.id = t.origin_id AND a.company_id = t.company_id
  );
