-- no-transaction
CREATE INDEX CONCURRENTLY stock_balances_negative_idx ON inventory.stock_balances (company_id, product_id) WHERE quantity < 0;
