SET LOCAL lock_timeout = '5s';

DO $$
DECLARE def text := (SELECT pg_get_constraintdef(oid) FROM pg_constraint
  WHERE conrelid = 'inventory.stock_balances'::regclass AND conname = 'stock_balances_quantity_check');
BEGIN
  IF def = 'CHECK (((quantity >= 0) OR (value = 0)))' OR def = 'CHECK (((quantity >= 0) OR (value = 0))) NOT VALID' THEN
    RETURN;
  ELSIF def IS DISTINCT FROM 'CHECK (((quantity >= 0) OR ((owner_id IS NOT NULL) AND (value = 0))))' THEN
    RAISE EXCEPTION 'stock_balances_quantity_check is in an unexpected form: stop and review';
  END IF;
  ALTER TABLE inventory.stock_balances
    DROP CONSTRAINT stock_balances_quantity_check,
    ADD CONSTRAINT stock_balances_quantity_check CHECK (quantity >= 0 OR value = 0) NOT VALID;
END $$;
