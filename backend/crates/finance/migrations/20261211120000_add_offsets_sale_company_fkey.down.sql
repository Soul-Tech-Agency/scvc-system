SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.offsets DROP CONSTRAINT IF EXISTS offsets_sale_company_fkey;
