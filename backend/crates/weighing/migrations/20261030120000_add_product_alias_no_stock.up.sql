SET LOCAL lock_timeout = '5s';
ALTER TABLE weighing.product_aliases ADD COLUMN no_stock BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE weighing.product_aliases ADD CONSTRAINT product_aliases_no_stock_check CHECK (NOT (no_stock AND product_id IS NOT NULL));
