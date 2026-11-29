-- ADR 0034 D10 migration 2 (#84, D6): the service contract that waived a withdrawal's fee.
-- Catalog only: a nullable column with no default and no backfill, and its foreign key NOT VALID
-- (validated by 20261125100300).
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.withdrawals ADD COLUMN waived_by_service_contract_id UUID;

ALTER TABLE finance.withdrawals
  ADD CONSTRAINT withdrawals_waived_by_service_contract_fkey
  FOREIGN KEY (waived_by_service_contract_id, company_id)
  REFERENCES finance.service_contracts (id, company_id)
  NOT VALID;
