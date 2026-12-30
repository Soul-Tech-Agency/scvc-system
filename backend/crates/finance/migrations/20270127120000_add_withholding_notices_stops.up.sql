SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.withholding_notices
  ADD COLUMN producer_id UUID,
  DROP CONSTRAINT withholding_notices_kind_check,
  ADD CONSTRAINT withholding_notices_kind_check
    CHECK (kind IN ('tax_removed', 'rate_changed', 'month_moved', 'tax_stopped', 'producer_stopped')),
  DROP CONSTRAINT withholding_notices_shape_check,
  ADD CONSTRAINT withholding_notices_shape_check CHECK (
    (kind = 'tax_removed' AND purchase_id IS NOT NULL AND reason IS NOT NULL)
    OR (kind = 'rate_changed' AND reason IS NOT NULL
        AND previous_rate IS NOT NULL AND rate IS NOT NULL)
    OR (kind = 'month_moved' AND purchase_id IS NOT NULL
        AND previous_month IS NOT NULL AND month IS NOT NULL)
    OR (kind = 'tax_stopped' AND reason IS NOT NULL)
    OR (kind = 'producer_stopped' AND producer_id IS NOT NULL AND reason IS NOT NULL)
  );
