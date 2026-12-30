SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.harvest_closing_products
  ADD COLUMN missing_quantity BIGINT CHECK (missing_quantity >= 0);
