SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.company_withdrawals) THEN
    RAISE EXCEPTION 'a company withdrawal is recorded: undoing would lose it';
  END IF;
END $$;

DROP TABLE finance.company_withdrawals;
