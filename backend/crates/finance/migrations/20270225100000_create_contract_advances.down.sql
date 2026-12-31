SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.contract_advances) THEN
    RAISE EXCEPTION 'an advance on a contract is recorded: undoing would lose it';
  END IF;
END $$;

DROP TABLE finance.contract_advance_moves;
DROP TABLE finance.contract_advances;
