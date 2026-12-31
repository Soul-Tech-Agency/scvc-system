SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.commission_reversals IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  added CONSTANT text := ', ''fixation_released''::text]';
  def text;
  kept bigint;
BEGIN
  SELECT count(*) INTO kept FROM finance.commission_reversals
   WHERE reason_code = 'fixation_released';
  IF kept > 0 THEN
    RAISE EXCEPTION 'finance.commission_reversals: % reversed with a removed fixation; the down would lose their reason',
      kept;
  END IF;
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
   WHERE conrelid = 'finance.commission_reversals'::regclass
     AND conname = 'commission_reversals_reason_check';
  IF def IS NULL OR position(added IN def) = 0 THEN
    RAISE EXCEPTION 'commission_reversals_reason_check is not in a known shape: %', def;
  END IF;
  EXECUTE format(
    'ALTER TABLE finance.commission_reversals DROP CONSTRAINT commission_reversals_reason_check,
       ADD CONSTRAINT commission_reversals_reason_check %s', replace(def, added, ']'));
END $$;
