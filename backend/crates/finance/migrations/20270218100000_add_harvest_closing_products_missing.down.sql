SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.harvest_closing_products DROP COLUMN missing_quantity;
