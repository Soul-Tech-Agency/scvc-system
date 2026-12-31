-- The company's own grain that left without a buyer, and its cost, as a closing found them (#156).
-- Nothing reads or writes them yet. Only adds; no row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.harvest_closing_products
  ADD COLUMN company_withdrawn_quantity BIGINT,
  ADD COLUMN company_withdrawn_cost BIGINT;
