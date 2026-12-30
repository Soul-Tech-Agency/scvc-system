SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.commission_reversals VALIDATE CONSTRAINT commission_reversals_reason_check;
ALTER TABLE finance.commission_reversals VALIDATE CONSTRAINT commission_reversals_offset_check;
ALTER TABLE finance.commission_reversals VALIDATE CONSTRAINT commission_reversals_offset_fkey;
