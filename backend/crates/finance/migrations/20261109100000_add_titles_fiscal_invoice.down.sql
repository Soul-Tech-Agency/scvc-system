SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.titles WHERE fiscal_invoice_id IS NOT NULL) THEN
    RAISE EXCEPTION 'a title was made from a fiscal note: finance M2 (titles.fiscal_invoice_id) cannot be reverted';
  END IF;
END $$;

-- The view as ADR 0016's documents migration (20261105130000) left it.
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
  );

DROP INDEX finance.titles_fiscal_invoice_key;
ALTER TABLE finance.titles DROP CONSTRAINT titles_fiscal_invoice_manual_check;
ALTER TABLE finance.titles DROP COLUMN fiscal_invoice_id;
