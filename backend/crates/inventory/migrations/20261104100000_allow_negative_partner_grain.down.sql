-- One-way once a negative balance exists: this refuses, and a code-only
-- rollback is unsafe too (the previous build rejects negative rows on read).
-- Roll forward; resolve negatives with a Correction or a Sale in the app.
SET LOCAL lock_timeout = '5s';

LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM inventory.stock_balances WHERE quantity < 0) THEN
    RAISE EXCEPTION 'inventory.stock_balances has negative balances: resolve them before going back';
  END IF;
END
$$;

ALTER TABLE inventory.stock_balances
  DROP CONSTRAINT stock_balances_quantity_check,
  ADD CONSTRAINT stock_balances_quantity_check CHECK (quantity >= 0);
