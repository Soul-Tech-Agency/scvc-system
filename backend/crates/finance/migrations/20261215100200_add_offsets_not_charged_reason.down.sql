SET LOCAL lock_timeout = '5s';

SELECT finance.assert_offsets_checks_known();

ALTER TABLE finance.offsets DROP CONSTRAINT IF EXISTS offsets_not_charged_reason_check;

SELECT finance.assert_offsets_checks_known();
