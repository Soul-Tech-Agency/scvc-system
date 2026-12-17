-- One-way once the company has a negative balance.
-- Resolve it in the app (an increase adjustment, a purchase, a Correction from a partner), never by SQL.
SET LOCAL lock_timeout = '5s';

LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM inventory.stock_balances WHERE quantity < 0 AND owner_id IS NULL) THEN
    RAISE EXCEPTION 'inventory.stock_balances has negative company balances: resolve them before going back';
  END IF;
END
$$;

ALTER TABLE inventory.stock_balances
  DROP CONSTRAINT stock_balances_quantity_check,
  ADD CONSTRAINT stock_balances_quantity_check
    CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0));
