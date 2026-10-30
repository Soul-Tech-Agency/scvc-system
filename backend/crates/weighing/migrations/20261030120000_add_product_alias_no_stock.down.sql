SET LOCAL lock_timeout = '5s';
ALTER TABLE weighing.product_aliases DROP CONSTRAINT product_aliases_no_stock_check;
ALTER TABLE weighing.product_aliases DROP COLUMN no_stock;
