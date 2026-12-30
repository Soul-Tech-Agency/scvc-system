SET LOCAL lock_timeout = '5s';

DROP TRIGGER IF EXISTS grain_debt_actions_guard ON inventory.grain_debt_actions;
DROP FUNCTION IF EXISTS inventory.guard_grain_debt_action();
DROP FUNCTION IF EXISTS inventory.authorize_partner_anonymization(uuid, uuid);
