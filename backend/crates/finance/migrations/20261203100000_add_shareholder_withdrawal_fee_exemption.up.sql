-- ADR 0039 D6 migration 1 (#123), slice S1-F: the per-company switch (off for every company) and
-- the withdrawal's exemption mark (NULL for every existing row). No row changes.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.settings, finance.withdrawals IN ACCESS EXCLUSIVE MODE;

ALTER TABLE finance.settings
  ADD COLUMN shareholder_withdrawals_fee_free BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE finance.withdrawals
  ADD COLUMN fee_exemption TEXT;

ALTER TABLE finance.withdrawals
  ADD CONSTRAINT withdrawals_fee_exemption_check
    CHECK (fee_exemption IN ('shareholder')) NOT VALID;

ALTER TABLE finance.withdrawals
  ADD CONSTRAINT withdrawals_fee_exemption_waiver_check
    CHECK (fee_exemption IS NULL
           OR (waived_quantity = 0 AND waived_by_service_contract_id IS NULL)) NOT VALID;

ALTER TABLE finance.withdrawals
  ADD CONSTRAINT withdrawals_fee_exemption_status_check
    CHECK (fee_exemption IS NULL OR status <> 'pending') NOT VALID;
