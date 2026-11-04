SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM inventory.stock_balances WHERE quantity < 0) THEN
    RAISE EXCEPTION 'inventory.stock_balances has negative balances: resolve them before going back';
  END IF;
END
$$;

DROP INDEX inventory.stock_balances_negative_idx;

ALTER TABLE inventory.stock_balances
  DROP CONSTRAINT stock_balances_quantity_check,
  ADD CONSTRAINT stock_balances_quantity_check CHECK (quantity >= 0);
