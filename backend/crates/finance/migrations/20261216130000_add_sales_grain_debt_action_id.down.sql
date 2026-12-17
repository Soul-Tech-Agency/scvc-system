SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.sales WHERE grain_debt_action_id IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.sales has grain-debt charges: grain_debt_action_id would be lost';
  END IF;
END $$;

ALTER TABLE finance.sales DROP COLUMN IF EXISTS grain_debt_action_id;
