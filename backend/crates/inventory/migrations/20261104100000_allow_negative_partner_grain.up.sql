SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.stock_balances
  DROP CONSTRAINT stock_balances_quantity_check,
  ADD CONSTRAINT stock_balances_quantity_check
    CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0));

CREATE INDEX stock_balances_negative_idx
  ON inventory.stock_balances (company_id) WHERE quantity < 0;
