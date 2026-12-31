SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.purchase_over_contracts) THEN
    RAISE EXCEPTION 'finance.purchase_over_contracts has rows; reverting would lose them';
  END IF;
END $$;

DROP TABLE finance.purchase_over_contracts;
