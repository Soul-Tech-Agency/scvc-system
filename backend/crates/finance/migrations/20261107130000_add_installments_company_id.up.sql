SET LOCAL lock_timeout = '5s';

-- ADR 0020 D3-1 / D4-1, expand step 1: nullable until the backfill job and the contract step.
ALTER TABLE finance.installments ADD COLUMN company_id UUID;
