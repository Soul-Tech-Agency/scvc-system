-- One-way once the company has a balance below zero: this refuses and changes nothing. Bring those
-- balances to zero in the app first (a transfer from another balance), never by SQL.
SET LOCAL lock_timeout = '5s';

LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM inventory.stock_balances WHERE owner_id IS NULL AND quantity < 0) THEN
    RAISE EXCEPTION 'inventory.stock_balances has company balances below zero: resolve them before going back';
  END IF;
END
$$;

ALTER TABLE inventory.stock_balances
  DROP CONSTRAINT stock_balances_quantity_check,
  ADD CONSTRAINT stock_balances_quantity_check
    CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0));

DROP TRIGGER stock_balances_company_negative_check ON inventory.stock_balances;

DROP FUNCTION inventory.refuse_negative_company_stock();
