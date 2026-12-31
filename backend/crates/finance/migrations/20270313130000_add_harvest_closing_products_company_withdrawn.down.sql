SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.harvest_closing_products IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM finance.harvest_closing_products
    WHERE company_withdrawn_quantity IS NOT NULL OR company_withdrawn_cost IS NOT NULL
  ) THEN
    RAISE EXCEPTION 'finance.harvest_closing_products: what a closing found of the company''s own withdrawals is recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.harvest_closing_products
  DROP COLUMN company_withdrawn_quantity,
  DROP COLUMN company_withdrawn_cost;
