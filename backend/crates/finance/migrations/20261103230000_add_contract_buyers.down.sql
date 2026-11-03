SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.contract_buyers) THEN
    RAISE EXCEPTION 'finance.contract_buyers has rows: the contract buyers migration cannot be reverted';
  END IF;
END $$;

DROP TABLE finance.contract_buyers;
