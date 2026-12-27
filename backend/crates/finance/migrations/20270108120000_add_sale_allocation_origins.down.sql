SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles, finance.commissions IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  target RECORD;
  def TEXT;
  live TEXT[];
BEGIN
  IF EXISTS (SELECT 1 FROM finance.titles WHERE origin = 'sale_allocation')
     OR EXISTS (SELECT 1 FROM finance.commissions WHERE origin = 'sale_allocation') THEN
    RAISE EXCEPTION 'finance has titles or commissions of a share of a sale: this migration does not go back';
  END IF;
  FOR target IN
    SELECT * FROM (VALUES
      ('titles', 'titles_origin_check'),
      ('commissions', 'commissions_origin_check')
    ) AS t (rel, name)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
    WHERE conrelid = format('finance.%I', target.rel)::regclass AND contype = 'c'
      AND conname = target.name;
    SELECT array_agg(v[1] ORDER BY n) INTO live
    FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
    IF live IS NULL OR NOT 'sale_allocation' = ANY (live) THEN
      RAISE EXCEPTION '% is not in a known shape (values %): %', target.name, live, def;
    END IF;
    EXECUTE format('ALTER TABLE finance.%I RENAME CONSTRAINT %I TO %I',
      target.rel, target.name, target.name || '_old');
    EXECUTE format('ALTER TABLE finance.%I ADD CONSTRAINT %I CHECK (origin IN (%s))',
      target.rel, target.name,
      (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
       FROM unnest(live) WITH ORDINALITY AS m (v, n) WHERE v <> 'sale_allocation'));
    EXECUTE format('ALTER TABLE finance.%I DROP CONSTRAINT %I', target.rel, target.name || '_old');
  END LOOP;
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
  );
