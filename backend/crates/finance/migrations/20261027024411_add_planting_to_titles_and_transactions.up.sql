SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles ADD COLUMN planting_id UUID;
ALTER TABLE finance.transactions ADD COLUMN planting_id UUID;

CREATE INDEX titles_planting_idx ON finance.titles (company_id, planting_id)
  WHERE planting_id IS NOT NULL;
CREATE INDEX transactions_planting_idx ON finance.transactions (company_id, planting_id)
  WHERE planting_id IS NOT NULL;
