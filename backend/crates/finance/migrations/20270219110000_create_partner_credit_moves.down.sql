SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.partner_credit_moves) THEN
    RAISE EXCEPTION 'a customer credit was used or returned: undoing would lose it';
  END IF;
END $$;

DROP TABLE finance.partner_credit_moves;
