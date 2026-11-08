SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.titles WHERE partner_id IS NULL) THEN
    RAISE EXCEPTION 'finance.titles has titles without a payee: the payables without payee migration cannot be reverted';
  END IF;
END $$;

ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check;
ALTER TABLE finance.titles ALTER COLUMN partner_id SET NOT NULL;
