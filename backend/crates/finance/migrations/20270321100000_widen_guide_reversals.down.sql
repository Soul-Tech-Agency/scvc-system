SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles IN SHARE ROW EXCLUSIVE MODE;

DO $$
DECLARE
  kept bigint;
BEGIN
  SELECT count(*) INTO kept FROM finance.titles t
   WHERE t.reversed_by_offset_id IS NOT NULL
     AND EXISTS (SELECT 1 FROM finance.settlements s
                  WHERE s.title_id = t.id AND s.deleted_at IS NULL
                    AND s.offset_id IS DISTINCT FROM t.reversed_by_offset_id);
  IF kept > 0 THEN
    RAISE EXCEPTION 'finance.titles: % guides were reversed by several reversals; the down would refuse them', kept;
  END IF;
END $$;

CREATE OR REPLACE FUNCTION finance.check_title_reversed()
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
                          WHERE i.title_id = t.id) <> o.amount
                     OR EXISTS (SELECT 1 FROM finance.installments i
                                 WHERE i.title_id = t.id
                                   AND (i.settled <> i.amount
                                        OR i.amount <> (SELECT coalesce(sum(s.amount), 0)
                                                          FROM finance.settlements s
                                                         WHERE s.title_id = t.id
                                                           AND s.offset_id = o.id
                                                           AND s.installment_number = i.number
                                                           AND s.deleted_at IS NULL))))) THEN
    RAISE EXCEPTION 'finance.installments: the reversed title % must stay fully settled',
      changed_title
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NULL;
END
$fn$;
