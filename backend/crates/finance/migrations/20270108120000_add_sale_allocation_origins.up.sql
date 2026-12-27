-- ADR 0037 D3 R2 (#121): titles and commissions may belong to one share of a sale, and a share's
-- receivable is covered by a live note of its sale. Only widens; no row changes and nothing writes
-- the origin yet.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  target RECORD;
  def TEXT;
  live TEXT[];
BEGIN
  FOR target IN
    SELECT * FROM (VALUES
      ('titles', 'titles_origin_check', ARRAY['manual', 'sale', 'contract_shortfall']),
      ('commissions', 'commissions_origin_check', ARRAY['purchase', 'sale', 'fixed'])
    ) AS t (rel, name, known)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
    WHERE conrelid = format('finance.%I', target.rel)::regclass AND contype = 'c'
      AND conname = target.name;
    SELECT array_agg(v[1] ORDER BY n) INTO live
    FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
    IF live IS NULL OR NOT live @> target.known THEN
      RAISE EXCEPTION '% is not in a known shape (values %): %', target.name, live, def;
    END IF;
    CONTINUE WHEN 'sale_allocation' = ANY (live);
    EXECUTE format('ALTER TABLE finance.%I RENAME CONSTRAINT %I TO %I',
      target.rel, target.name, target.name || '_old');
    EXECUTE format('ALTER TABLE finance.%I ADD CONSTRAINT %I CHECK (origin IN (%s)) NOT VALID',
      target.rel, target.name,
      (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
       FROM unnest(live || 'sale_allocation'::text) WITH ORDINALITY AS m (v, n)));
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
  )
  AND NOT EXISTS (
    SELECT 1 FROM finance.sale_allocations a
    JOIN finance.fiscal_notes fn
      ON fn.company_id = a.company_id AND fn.status = 'active'
     AND fn.operation = 'sale' AND fn.operation_id = a.sale_id
    WHERE t.origin = 'sale_allocation' AND a.id = t.origin_id AND a.company_id = t.company_id
  );
