SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  def text := pg_get_viewdef('finance.titles_missing_invoice'::regclass, true);
BEGIN
  IF def <> $v$ SELECT company_id,
    id AS title_id
   FROM finance.titles t
  WHERE deleted_at IS NULL AND NOT (EXISTS ( SELECT 1
           FROM finance.document_links l
             JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
          WHERE l.company_id = t.company_id AND l.title_id = t.id AND l.unlinked_at IS NULL AND l.doc_type = 'nota_fiscal'::text AND d.purged_at IS NULL)) AND NOT (EXISTS ( SELECT 1
           FROM finance.fiscal_notes fn
          WHERE fn.company_id = t.company_id AND fn.status = 'active'::text AND fn.operation = t.origin AND fn.operation_id = t.origin_id)) AND NOT (EXISTS ( SELECT 1
           FROM finance.fiscal_notes fn
          WHERE fn.company_id = t.company_id AND fn.status = 'active'::text AND fn.title_id = t.id)) AND NOT (EXISTS ( SELECT 1
           FROM finance.fiscal_notes fn
          WHERE fn.invoice_id = t.fiscal_invoice_id AND fn.company_id = t.company_id AND fn.status = 'active'::text)) AND NOT (EXISTS ( SELECT 1
           FROM finance.sale_allocations a
             JOIN finance.fiscal_notes fn ON fn.company_id = a.company_id AND fn.status = 'active'::text AND fn.operation = 'sale'::text AND fn.operation_id = a.sale_id
          WHERE t.origin = 'sale_allocation'::text AND a.id = t.origin_id AND a.company_id = t.company_id));$v$
     AND def <> $v$ SELECT company_id,
    id AS title_id
   FROM finance.titles t
  WHERE deleted_at IS NULL AND NOT (EXISTS ( SELECT 1
           FROM finance.document_links l
             JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
          WHERE l.company_id = t.company_id AND l.title_id = t.id AND l.unlinked_at IS NULL AND l.doc_type = 'nota_fiscal'::text AND d.purged_at IS NULL)) AND NOT (EXISTS ( SELECT 1
           FROM finance.fiscal_notes fn
          WHERE fn.company_id = t.company_id AND fn.status = 'active'::text AND fn.operation = t.origin AND fn.operation_id = t.origin_id)) AND NOT (EXISTS ( SELECT 1
           FROM finance.fiscal_notes fn
          WHERE fn.company_id = t.company_id AND fn.status = 'active'::text AND fn.title_id = t.id)) AND NOT (EXISTS ( SELECT 1
           FROM finance.fiscal_notes fn
          WHERE fn.invoice_id = t.fiscal_invoice_id AND fn.company_id = t.company_id AND fn.status = 'active'::text)) AND NOT (EXISTS ( SELECT 1
           FROM finance.sale_allocations a
             JOIN finance.fiscal_notes fn ON fn.company_id = a.company_id AND fn.status = 'active'::text AND fn.operation = 'sale'::text AND fn.operation_id = a.sale_id
          WHERE t.origin = 'sale_allocation'::text AND a.id = t.origin_id AND a.company_id = t.company_id)) AND reversed_by_offset_id IS NULL;$v$ THEN
    RAISE EXCEPTION 'finance.titles_missing_invoice has an unknown text: %', def;
  END IF;
END $$;

DO $$
DECLARE
  kept bigint;
BEGIN
  SELECT count(*) INTO kept FROM finance.titles
   WHERE reversed_by_offset_id IS NOT NULL OR origin_seq > 1;
  IF kept > 0 THEN
    RAISE EXCEPTION 'finance.titles: % titles are reversed or re-issued; the down would lose them', kept;
  END IF;
END $$;

-- B3's view first, before its column goes; never CASCADE.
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

DROP TRIGGER installments_reversed_closed ON finance.installments;
DROP TRIGGER titles_reversed_by_valid ON finance.titles;
DROP TRIGGER titles_reversed_by_write_once ON finance.titles;
DROP FUNCTION finance.check_installment_reversed();
DROP FUNCTION finance.check_title_reversed();
DROP FUNCTION finance.guard_title_reversed_by();

DROP INDEX finance.titles_origin_seq_key;
DROP INDEX finance.titles_origin_active_key;

ALTER TABLE finance.titles
  DROP COLUMN reversed_by_offset_id,
  DROP COLUMN origin_seq;
