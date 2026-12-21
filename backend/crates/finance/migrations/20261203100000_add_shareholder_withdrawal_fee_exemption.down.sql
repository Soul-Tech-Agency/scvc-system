SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.settings, finance.withdrawals IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.withdrawals WHERE fee_exemption IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.withdrawals holds sócio fee exemptions: they would be lost';
  END IF;
  IF EXISTS (SELECT 1 FROM finance.settings WHERE shareholder_withdrawals_fee_free) THEN
    RAISE EXCEPTION 'finance.settings has shareholder_withdrawals_fee_free on: it would be lost';
  END IF;
END $$;

ALTER TABLE finance.withdrawals
  DROP CONSTRAINT IF EXISTS withdrawals_fee_exemption_status_check,
  DROP CONSTRAINT IF EXISTS withdrawals_fee_exemption_waiver_check,
  DROP CONSTRAINT IF EXISTS withdrawals_fee_exemption_check,
  DROP COLUMN IF EXISTS fee_exemption;

ALTER TABLE finance.settings
  DROP COLUMN IF EXISTS shareholder_withdrawals_fee_free;
