SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.sales ADD COLUMN IF NOT EXISTS grain_debt_action_id uuid NULL;
