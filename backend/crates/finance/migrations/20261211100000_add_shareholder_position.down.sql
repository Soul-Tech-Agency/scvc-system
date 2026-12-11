SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.shareholder_reference_prices)
     OR EXISTS (SELECT 1 FROM finance.shareholder_bill_marks) THEN
    RAISE EXCEPTION 'finance.shareholder_reference_prices or finance.shareholder_bill_marks has rows: purge them first';
  END IF;
END $$;

DROP TABLE finance.shareholder_bill_marks;
DROP TRIGGER shareholder_reference_prices_update ON finance.shareholder_reference_prices;
DROP TABLE finance.shareholder_reference_prices;
DROP FUNCTION finance.refuse_reference_price_update();
