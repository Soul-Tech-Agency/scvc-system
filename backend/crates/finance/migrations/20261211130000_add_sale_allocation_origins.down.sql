-- Refuses while any title or commission has the origin 'sale_allocation'; otherwise the checks
-- lose only 'sale_allocation' and the view is the one 20261109100000 left.
SET LOCAL lock_timeout = '5s';
LOCK TABLE finance.titles, finance.commissions IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  IF EXISTS (SELECT 1 FROM finance.titles WHERE origin = 'sale_allocation')
     OR EXISTS (SELECT 1 FROM finance.commissions WHERE origin = 'sale_allocation') THEN
    RAISE EXCEPTION 'titles or commissions of a sale allocation exist: the migration cannot be reverted';
  END IF;
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_origin_check' AND contype = 'c';
  IF def IS NULL THEN
    RAISE EXCEPTION 'titles_origin_check is missing on finance.titles or not a CHECK';
  END IF;
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
  EXECUTE format('ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (%s))',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY v)
     FROM unnest(array_remove(live, 'sale_allocation')) AS v));
END $$;

ALTER TABLE finance.commissions DROP CONSTRAINT commissions_origin_check;
ALTER TABLE finance.commissions ADD CONSTRAINT commissions_origin_check
  CHECK (origin IN ('purchase', 'sale', 'fixed'));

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
  );
