SET LOCAL lock_timeout = '5s';

CREATE OR REPLACE FUNCTION finance.check_title_reversed()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
DECLARE
  title record;
  reversal record;
BEGIN
  SELECT t.id, t.company_id, t.deleted_at, t.origin, t.reversed_by_offset_id INTO title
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
                   AND s.offset_id IS DISTINCT FROM reversal.id
                   AND (title.origin <> 'monthly_withholding'
                        OR NOT EXISTS (SELECT 1 FROM finance.offsets o
                                        WHERE o.id = s.offset_id AND o.purpose = 'reversal'
                                          AND o.company_id = title.company_id
                                          AND o.deleted_at IS NULL)))
     OR EXISTS (SELECT 1 FROM finance.installments i
                 WHERE i.title_id = title.id AND i.settled <> i.amount) THEN
    RAISE EXCEPTION 'finance.titles: title % is not fully reversed by offset %',
      title.id, title.reversed_by_offset_id
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NULL;
END
$fn$;

CREATE OR REPLACE FUNCTION finance.check_installment_reversed()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
DECLARE
  changed_title uuid;
BEGIN
  IF TG_OP = 'DELETE' THEN
    changed_title := OLD.title_id;
  ELSE
    changed_title := NEW.title_id;
  END IF;
  IF EXISTS (SELECT 1 FROM finance.titles t
              JOIN finance.offsets o ON o.id = t.reversed_by_offset_id
              WHERE t.id = changed_title
                AND (NOT EXISTS (SELECT 1 FROM finance.installments i WHERE i.title_id = t.id)
                     OR (SELECT coalesce(sum(i.amount), 0) FROM finance.installments i
                          WHERE i.title_id = t.id)
                        <> (SELECT coalesce(sum(r.amount), 0) FROM finance.offsets r
                             WHERE r.id = o.id
                                OR (t.origin = 'monthly_withholding' AND r.purpose = 'reversal'
                                    AND r.company_id = t.company_id AND r.deleted_at IS NULL
                                    AND r.id IN (SELECT s.offset_id FROM finance.settlements s
                                                  WHERE s.title_id = t.id
                                                    AND s.deleted_at IS NULL)))
                     OR EXISTS (SELECT 1 FROM finance.installments i
                                 WHERE i.title_id = t.id
                                   AND (i.settled <> i.amount
                                        OR i.amount <> (SELECT coalesce(sum(s.amount), 0)
                                                          FROM finance.settlements s
                                                         WHERE s.title_id = t.id
                                                           AND (s.offset_id = o.id
                                                                OR (t.origin = 'monthly_withholding'
                                                                    AND EXISTS (
                                                                      SELECT 1 FROM finance.offsets r
                                                                       WHERE r.id = s.offset_id
                                                                         AND r.purpose = 'reversal'
                                                                         AND r.company_id = t.company_id
                                                                         AND r.deleted_at IS NULL)))
                                                           AND s.installment_number = i.number
                                                           AND s.deleted_at IS NULL))))) THEN
    RAISE EXCEPTION 'finance.installments: the reversed title % must stay fully settled',
      changed_title
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NULL;
END
$fn$;
