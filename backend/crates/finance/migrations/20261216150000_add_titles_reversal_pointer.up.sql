-- ADR 0037 amendment R2 §10.5, §14.1, §14.3 (DBA A-H1, A-M2, A-M3) and ADR 0043 §9.1, §9.3 (DBA R3-17
-- to R3-20), slice 1-0b1: a write-once pointer from a title to the `reversal` that closed it, the
-- history number of a title per origin, at most one active title per origin, and the triggers that
-- keep a reversed title closed. Every existing row gets `origin_seq` 1 and no pointer, and
-- `titles_origin_key` already makes `(origin, origin_id)` unique among live rows, so both new
-- indexes build; the `DO` below proves it first. The view `titles_missing_invoice` keeps B3's
-- columns and only drops reversed titles; its text is guarded by content (B3's or this one's,
-- deparsed on PostgreSQL 16.16).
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
  shared bigint;
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint
                  WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_id_company_key') THEN
    ALTER TABLE finance.titles ADD CONSTRAINT titles_id_company_key UNIQUE (id, company_id);
  END IF;
  SELECT count(*) INTO shared FROM (
    SELECT 1 FROM finance.titles
     WHERE origin_id IS NOT NULL AND deleted_at IS NULL
     GROUP BY origin, origin_id HAVING count(*) > 1) AS repeated;
  IF shared > 0 THEN
    RAISE EXCEPTION 'finance.titles: % origins have more than one live title', shared;
  END IF;
END $$;

ALTER TABLE finance.titles
  ADD COLUMN origin_seq SMALLINT NOT NULL DEFAULT 1,
  ADD COLUMN reversed_by_offset_id UUID;

CREATE UNIQUE INDEX titles_origin_active_key ON finance.titles (origin, origin_id)
  WHERE origin_id IS NOT NULL AND deleted_at IS NULL AND reversed_by_offset_id IS NULL;
CREATE UNIQUE INDEX titles_origin_seq_key ON finance.titles (origin, origin_id, origin_seq)
  WHERE origin_id IS NOT NULL AND deleted_at IS NULL;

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
  )
  AND t.reversed_by_offset_id IS NULL;

CREATE FUNCTION finance.guard_title_reversed_by()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
BEGIN
  IF OLD.reversed_by_offset_id IS NOT NULL
     AND (NEW.reversed_by_offset_id IS DISTINCT FROM OLD.reversed_by_offset_id
          OR NEW.deleted_at IS DISTINCT FROM OLD.deleted_at) THEN
    RAISE EXCEPTION 'finance.titles: the reversed title % keeps its reversal and is never removed',
      OLD.id
      USING ERRCODE = 'restrict_violation';
  END IF;
  RETURN NEW;
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.guard_title_reversed_by() FROM PUBLIC;

CREATE TRIGGER titles_reversed_by_write_once
  BEFORE UPDATE ON finance.titles
  FOR EACH ROW EXECUTE FUNCTION finance.guard_title_reversed_by();

CREATE FUNCTION finance.check_title_reversed()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
DECLARE
  title record;
  reversal record;
BEGIN
  SELECT t.id, t.company_id, t.deleted_at, t.reversed_by_offset_id INTO title
    FROM finance.titles t WHERE t.id = NEW.id;
  IF title.id IS NULL OR title.reversed_by_offset_id IS NULL THEN
    RETURN NULL;
  END IF;
  SELECT o.id, o.company_id, o.purpose, o.deleted_at INTO reversal
    FROM finance.offsets o WHERE o.id = title.reversed_by_offset_id;
  IF reversal.id IS NULL OR reversal.purpose <> 'reversal' OR reversal.company_id <> title.company_id
     OR reversal.deleted_at IS NOT NULL OR title.deleted_at IS NOT NULL
     OR NOT EXISTS (SELECT 1 FROM finance.settlements s
                     WHERE s.title_id = title.id AND s.offset_id = reversal.id
                       AND s.deleted_at IS NULL)
     OR EXISTS (SELECT 1 FROM finance.settlements s
                 WHERE s.title_id = title.id AND s.deleted_at IS NULL
                   AND s.offset_id IS DISTINCT FROM reversal.id)
     OR EXISTS (SELECT 1 FROM finance.installments i
                 WHERE i.title_id = title.id AND i.settled <> i.amount) THEN
    RAISE EXCEPTION 'finance.titles: title % is not fully reversed by offset %',
      title.id, title.reversed_by_offset_id
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NULL;
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.check_title_reversed() FROM PUBLIC;

CREATE CONSTRAINT TRIGGER titles_reversed_by_valid
  AFTER INSERT OR UPDATE ON finance.titles
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW WHEN (NEW.reversed_by_offset_id IS NOT NULL)
  EXECUTE FUNCTION finance.check_title_reversed();

CREATE FUNCTION finance.check_installment_reversed()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.titles t
              JOIN finance.installments i ON i.title_id = t.id
              WHERE t.id = NEW.title_id AND t.reversed_by_offset_id IS NOT NULL
                AND i.settled <> i.amount) THEN
    RAISE EXCEPTION 'finance.installments: the reversed title % must stay fully settled',
      NEW.title_id
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NULL;
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.check_installment_reversed() FROM PUBLIC;

CREATE CONSTRAINT TRIGGER installments_reversed_closed
  AFTER INSERT OR UPDATE ON finance.installments
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW EXECUTE FUNCTION finance.check_installment_reversed();
