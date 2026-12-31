-- ADR 0046 R11.4 and R12 (K-14, user, 2026-12-15): a partner purged at his request keeps his
-- grain-debt actions without the typed reasons. No row changes here: the trigger only refuses the
-- updates the code never makes.
SET LOCAL lock_timeout = '5s';

CREATE FUNCTION inventory.authorize_partner_anonymization(p_company_id uuid, p_partner_id uuid)
RETURNS void
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
  PERFORM set_config(
    'inventory.anonymizing_partner',
    p_company_id::text || ':' || p_partner_id::text || ':' || txid_current()::text,
    true
  );
END
$$;

REVOKE EXECUTE ON FUNCTION inventory.authorize_partner_anonymization(uuid, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION inventory.authorize_partner_anonymization(uuid, uuid) TO CURRENT_USER;

CREATE FUNCTION inventory.guard_grain_debt_action() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
  forgotten CONSTANT text := 'Removido a pedido do titular';
  reversal CONSTANT text[] :=
    ARRAY['reversal_movement_id', 'reversed_by', 'reversed_at', 'reversal_reason'];
  reasons CONSTANT text[] := ARRAY['reason', 'reversal_reason'];
BEGIN
  IF OLD.reversal_movement_id IS NULL AND OLD.reversed_by IS NULL
     AND OLD.reversed_at IS NULL AND OLD.reversal_reason IS NULL
     AND NEW.reversal_movement_id IS NOT NULL AND NEW.reversed_by IS NOT NULL
     AND NEW.reversed_at IS NOT NULL
     AND (NEW.reversal_reason IS NULL OR OLD.kind = 'waive')
     AND to_jsonb(NEW) - reversal = to_jsonb(OLD) - reversal THEN
    RETURN NEW;
  END IF;
  IF OLD.kind = 'waive'
     AND current_setting('inventory.anonymizing_partner', true)
         = OLD.company_id::text || ':' || OLD.owner_id::text || ':' || txid_current()::text
     AND NEW.reason = forgotten
     AND NEW.reversal_reason IS NOT DISTINCT FROM
         (CASE WHEN OLD.reversal_reason IS NOT NULL THEN forgotten END)
     AND to_jsonb(NEW) - reasons = to_jsonb(OLD) - reasons THEN
    RETURN NEW;
  END IF;
  RAISE EXCEPTION 'a grain-debt action only changes once, to record its reversal'
    USING ERRCODE = 'check_violation', CONSTRAINT = 'grain_debt_actions_guard';
END
$$;

REVOKE EXECUTE ON FUNCTION inventory.guard_grain_debt_action() FROM PUBLIC;

CREATE TRIGGER grain_debt_actions_guard
  BEFORE UPDATE ON inventory.grain_debt_actions
  FOR EACH ROW EXECUTE FUNCTION inventory.guard_grain_debt_action();
