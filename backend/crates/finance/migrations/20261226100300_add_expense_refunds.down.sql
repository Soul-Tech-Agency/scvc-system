SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.expense_refunds IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.expense_refunds) THEN
    RAISE EXCEPTION 'finance.expense_refunds holds refunds: roll forward';
  END IF;
END $$;

DROP TABLE finance.expense_refunds;
DROP FUNCTION finance.expense_refunds_check();
