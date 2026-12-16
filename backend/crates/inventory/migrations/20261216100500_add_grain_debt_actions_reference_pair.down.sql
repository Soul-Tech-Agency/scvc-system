SET LOCAL lock_timeout = '5s';

DROP INDEX IF EXISTS inventory.grain_debt_actions_reversal_movement_idx;
ALTER TABLE inventory.grain_debt_actions
  DROP CONSTRAINT IF EXISTS grain_debt_actions_reference_pair_check;
