SET LOCAL lock_timeout = '5s';
LOCK TABLE finance.service_contracts, finance.withdrawals, finance.withdrawal_waiver_allocations,
  finance.service_ticket_links IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.withdrawal_waiver_allocations a
               JOIN finance.withdrawals w ON w.id = a.withdrawal_id
              WHERE a.ended_at IS NOT NULL OR a.position <> 1 OR a.quantity <> w.quantity
                 OR a.service_contract_id IS DISTINCT FROM w.waived_by_service_contract_id) THEN
    RAISE EXCEPTION 'finance.withdrawal_waiver_allocations holds waivers that waived_by_service_contract_id cannot hold';
  END IF;
END $$;

DROP INDEX IF EXISTS finance.service_contracts_client_product_idx;
ALTER TABLE finance.service_ticket_links
  DROP CONSTRAINT IF EXISTS service_ticket_links_measured_grams_check,
  DROP COLUMN IF EXISTS entry_movement_id,
  DROP COLUMN IF EXISTS measured_grams;
ALTER TABLE finance.withdrawals
  DROP CONSTRAINT IF EXISTS withdrawals_waived_quantity_check,
  DROP COLUMN IF EXISTS waived_quantity;
DROP TRIGGER IF EXISTS withdrawal_waiver_allocations_within_source
  ON finance.withdrawal_waiver_allocations;
DROP TABLE IF EXISTS finance.withdrawal_waiver_allocations;

DO $$
DECLARE guard regprocedure := to_regprocedure('finance.check_allocations_within_source()');
BEGIN
  IF guard IS NOT NULL AND NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgfoid = guard) THEN
    DROP FUNCTION finance.check_allocations_within_source();
  END IF;
END $$;
