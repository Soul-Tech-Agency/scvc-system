-- ADR 0034 D10 migration 4 (#84), run outside busy hours: both VALIDATEs first (SHARE UPDATE
-- EXCLUSIVE: writes go on), then the withdrawals' partial index as the last statement (DBA
-- re-check N3).
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_origin_check;
ALTER TABLE finance.withdrawals VALIDATE CONSTRAINT withdrawals_waived_by_service_contract_fkey;

CREATE INDEX withdrawals_waived_by_service_contract_idx
  ON finance.withdrawals (waived_by_service_contract_id)
  WHERE waived_by_service_contract_id IS NOT NULL;
