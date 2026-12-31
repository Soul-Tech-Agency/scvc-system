-- One more reason of a commission's reversal: removing a fixation reverses the percentage commissions
-- of the loads it priced. Every row that passes still passes, none changes.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.commission_reversals IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  last_code CONSTANT text := '''not_charged''::text]';
  def text;
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
   WHERE conrelid = 'finance.commission_reversals'::regclass
     AND conname = 'commission_reversals_reason_check';
  IF def IS NULL OR position(last_code IN def) = 0 THEN
    RAISE EXCEPTION 'commission_reversals_reason_check is not in a known shape: %', def;
  END IF;
  EXECUTE format(
    'ALTER TABLE finance.commission_reversals DROP CONSTRAINT commission_reversals_reason_check,
       ADD CONSTRAINT commission_reversals_reason_check %s',
    replace(def, last_code, '''not_charged''::text, ''fixation_released''::text]'));
END $$;
