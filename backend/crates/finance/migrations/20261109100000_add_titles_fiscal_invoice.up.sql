-- ADR 0018 Decision 9, Amendment 2 L5/L9 (finance M2): the manual title made from a received
-- note's duplicatas ("Criar conta a pagar/receber a partir das duplicatas") names the note.
-- Additive: a metadata-only column on a small table, a CHECK that is trivially valid (every
-- value is NULL), a partial unique index, and the "sem nota fiscal" view's third NOT EXISTS.
-- No foreign key: fiscal's invoice is another module's record (an id only).
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles ADD COLUMN fiscal_invoice_id UUID;

-- Only a manual title names a note (the precedent is planting_id). Workload: none to scan,
-- the column was just added.
ALTER TABLE finance.titles
  ADD CONSTRAINT titles_fiscal_invoice_manual_check
  CHECK (fiscal_invoice_id IS NULL OR origin = 'manual') NOT VALID;
ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_fiscal_invoice_manual_check;

-- One live title per note and company: the second confirm and a concurrent race answer the
-- existing title (CreateTitleFromFiscalNote catches 23505 on this name). Also the lookup of
-- title_by_fiscal_invoice, the title-draft's existing_title, and the view below.
CREATE UNIQUE INDEX titles_fiscal_invoice_key ON finance.titles (company_id, fiscal_invoice_id)
  WHERE fiscal_invoice_id IS NOT NULL AND deleted_at IS NULL;

-- "sem nota fiscal" (ADR 0016 Decision 3, ADR 0018 Decision 9 and L5): a title made from an
-- active note's duplicatas has its nota fiscal. A third NOT EXISTS, never an OR (M4); the
-- note's projection is looked up by its primary key.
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
