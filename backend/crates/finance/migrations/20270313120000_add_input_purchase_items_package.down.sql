SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.input_purchase_items IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.input_purchase_items WHERE package_grams IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.input_purchase_items: what the package of a bought seed weighed is recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.input_purchase_items DROP COLUMN package_grams;
