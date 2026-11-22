SET LOCAL lock_timeout = '5s';
LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE;
ALTER TABLE inventory.stock_balances
  ADD CONSTRAINT stock_balances_quantity_check CHECK (quantity >= 0) NOT VALID;
DROP TRIGGER stock_balances_quantity_guard ON inventory.stock_balances;
DROP FUNCTION inventory.stock_balances_quantity_guard();
