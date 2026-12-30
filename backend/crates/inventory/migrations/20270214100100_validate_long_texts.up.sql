SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.grain_debt_actions VALIDATE CONSTRAINT grain_debt_actions_reason_check;
ALTER TABLE inventory.grain_debt_actions VALIDATE CONSTRAINT grain_debt_actions_reversal_reason_check;
