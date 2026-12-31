SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.purchase_withholdings, finance.offsets IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.purchase_withholdings WHERE guide_title_id IS NOT NULL)
     OR EXISTS (SELECT 1 FROM finance.offsets WHERE purchase_id IS NOT NULL) THEN
    RAISE EXCEPTION 'finance: the guides of withheld amounts and the purchases of reversals are recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.offsets DROP COLUMN purchase_id;
ALTER TABLE finance.purchase_withholdings DROP COLUMN guide_title_id;
