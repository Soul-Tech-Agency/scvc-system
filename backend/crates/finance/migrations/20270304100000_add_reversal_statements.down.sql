SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.settlements WHERE no_money_moved)
     OR EXISTS (SELECT 1 FROM finance.transactions WHERE reversal_reason IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.settlements or finance.transactions has reversal statements; reverting would lose them';
  END IF;
END $$;

ALTER TABLE finance.transactions DROP COLUMN reversal_reason;

ALTER TABLE finance.settlements DROP COLUMN no_money_moved;
