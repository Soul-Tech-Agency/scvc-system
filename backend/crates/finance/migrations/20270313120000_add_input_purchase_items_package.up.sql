-- What each package of a bought seed weighed that day (#107, AC-43). Nothing reads or writes it yet.
-- Only adds; no row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.input_purchase_items ADD COLUMN package_grams BIGINT;
