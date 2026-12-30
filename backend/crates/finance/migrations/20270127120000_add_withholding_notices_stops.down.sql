SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.withholding_notices
             WHERE kind IN ('tax_stopped', 'producer_stopped')) THEN
    RAISE EXCEPTION 'a notice of a tax or a producer no longer withheld is recorded: undoing would lose it';
  END IF;
END $$;

ALTER TABLE finance.withholding_notices
  DROP CONSTRAINT withholding_notices_kind_check,
  ADD CONSTRAINT withholding_notices_kind_check
    CHECK (kind IN ('tax_removed', 'rate_changed', 'month_moved')),
  DROP CONSTRAINT withholding_notices_shape_check,
  ADD CONSTRAINT withholding_notices_shape_check CHECK (
    (kind = 'tax_removed' AND purchase_id IS NOT NULL AND reason IS NOT NULL)
    OR (kind = 'rate_changed' AND reason IS NOT NULL
        AND previous_rate IS NOT NULL AND rate IS NOT NULL)
    OR (kind = 'month_moved' AND purchase_id IS NOT NULL
        AND previous_month IS NOT NULL AND month IS NOT NULL)
  ),
  DROP COLUMN producer_id;
