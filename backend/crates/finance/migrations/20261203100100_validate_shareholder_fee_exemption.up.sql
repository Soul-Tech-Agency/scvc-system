-- ADR 0039 D6 migration 2 (#123), slice S1-F.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.withdrawals VALIDATE CONSTRAINT withdrawals_fee_exemption_check;
ALTER TABLE finance.withdrawals VALIDATE CONSTRAINT withdrawals_fee_exemption_waiver_check;
ALTER TABLE finance.withdrawals VALIDATE CONSTRAINT withdrawals_fee_exemption_status_check;
