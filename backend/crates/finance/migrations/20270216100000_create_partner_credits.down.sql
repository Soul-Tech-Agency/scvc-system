SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.partner_credits) THEN
    RAISE EXCEPTION 'a customer credit is recorded: undoing would lose it';
  END IF;
END $$;

DROP TABLE finance.partner_credits;
