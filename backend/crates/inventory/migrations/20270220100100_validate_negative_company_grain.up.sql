SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.stock_balances VALIDATE CONSTRAINT stock_balances_quantity_check;
