SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.contracts IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.contracts WHERE former_partner_ids IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.contracts: who was a buyer or a broker of a contract is recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.contracts DROP COLUMN former_partner_ids;
