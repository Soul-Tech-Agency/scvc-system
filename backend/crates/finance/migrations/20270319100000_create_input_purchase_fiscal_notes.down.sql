SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.input_purchase_fiscal_notes IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.input_purchase_fiscal_notes) THEN
    RAISE EXCEPTION 'finance.input_purchase_fiscal_notes has rows; reverting would lose which note each purchase was opened from';
  END IF;
END $$;

DROP TABLE finance.input_purchase_fiscal_notes;
