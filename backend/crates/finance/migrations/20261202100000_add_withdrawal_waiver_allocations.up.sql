-- ADR 0034 D15.9 migration 1 (#84, Delta 11), slice S3-F1: the withdrawals' waiver allocations
-- (ADR 0037 D0, second use), the withdrawal's waived_quantity mirror, and the links' measured
-- weight. The shortfall charges, their reductions and the Settings term come with S3-F2.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.service_contracts, finance.withdrawals, finance.service_ticket_links
  IN ACCESS EXCLUSIVE MODE;

CREATE OR REPLACE FUNCTION finance.check_allocations_within_source()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, finance
AS $$
DECLARE
  source_id uuid := (to_jsonb(NEW) ->> TG_ARGV[1])::uuid;
  source_quantity bigint;
  allocated numeric;
BEGIN
  EXECUTE format('SELECT %I FROM %I.%I WHERE id = $1', TG_ARGV[2], TG_TABLE_SCHEMA, TG_ARGV[0])
    INTO source_quantity USING source_id;
  EXECUTE format('SELECT COALESCE(SUM(quantity), 0) FROM %I.%I WHERE %I = $1 AND ended_at IS NULL',
                 TG_TABLE_SCHEMA, TG_TABLE_NAME, TG_ARGV[1])
    INTO allocated USING source_id;
  IF allocated > source_quantity THEN
    RAISE EXCEPTION 'allocations of %.% % exceed its quantity (% > %)',
      TG_TABLE_SCHEMA, TG_ARGV[0], source_id, allocated, source_quantity
      USING ERRCODE = 'check_violation', CONSTRAINT = TG_NAME;
  END IF;
  RETURN NULL;
END;
$$;

CREATE TABLE finance.withdrawal_waiver_allocations (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  withdrawal_id       UUID NOT NULL,
  service_contract_id UUID NOT NULL,
  quantity            BIGINT NOT NULL,
  position            SMALLINT NOT NULL,
  created_at          TIMESTAMPTZ NOT NULL,
  created_by          UUID,
  ended_at            TIMESTAMPTZ,
  ended_by            UUID,
  end_reason          TEXT,
  correction_note     TEXT,
  CONSTRAINT withdrawal_waiver_allocations_withdrawal_fkey FOREIGN KEY (withdrawal_id, company_id)
    REFERENCES finance.withdrawals (id, company_id),
  CONSTRAINT withdrawal_waiver_allocations_contract_fkey FOREIGN KEY (service_contract_id, company_id)
    REFERENCES finance.service_contracts (id, company_id),
  CONSTRAINT withdrawal_waiver_allocations_quantity_check CHECK (quantity > 0),
  CONSTRAINT withdrawal_waiver_allocations_position_check CHECK (position > 0),
  CONSTRAINT withdrawal_waiver_allocations_end_reason_check
    CHECK (end_reason IN ('replaced', 'corrected')),
  CONSTRAINT withdrawal_waiver_allocations_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL)),
  CONSTRAINT withdrawal_waiver_allocations_note_check
    CHECK (correction_note IS NULL OR end_reason = 'corrected'),
  CONSTRAINT withdrawal_waiver_allocations_note_length_check
    CHECK (char_length(correction_note) <= 500),
  CONSTRAINT withdrawal_waiver_allocations_id_withdrawal_key UNIQUE (id, withdrawal_id)
);

CREATE UNIQUE INDEX withdrawal_waiver_allocations_active_key
  ON finance.withdrawal_waiver_allocations (withdrawal_id, service_contract_id) WHERE ended_at IS NULL;
CREATE UNIQUE INDEX withdrawal_waiver_allocations_position_key
  ON finance.withdrawal_waiver_allocations (withdrawal_id, position) WHERE ended_at IS NULL;
CREATE INDEX withdrawal_waiver_allocations_target_idx
  ON finance.withdrawal_waiver_allocations (service_contract_id) WHERE ended_at IS NULL;
CREATE INDEX withdrawal_waiver_allocations_company_idx
  ON finance.withdrawal_waiver_allocations (company_id, withdrawal_id);

CREATE CONSTRAINT TRIGGER withdrawal_waiver_allocations_within_source
  AFTER INSERT OR UPDATE OF quantity, ended_at ON finance.withdrawal_waiver_allocations
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW WHEN (NEW.ended_at IS NULL)
  EXECUTE FUNCTION finance.check_allocations_within_source('withdrawals', 'withdrawal_id', 'quantity');

ALTER TABLE finance.withdrawals ADD COLUMN waived_quantity BIGINT NOT NULL DEFAULT 0;
ALTER TABLE finance.withdrawals
  ADD CONSTRAINT withdrawals_waived_quantity_check CHECK (waived_quantity BETWEEN 0 AND quantity)
  NOT VALID;

INSERT INTO finance.withdrawal_waiver_allocations
  (id, company_id, withdrawal_id, service_contract_id, quantity, position, created_at, created_by)
SELECT gen_random_uuid(), w.company_id, w.id, w.waived_by_service_contract_id, w.quantity, 1,
       w.created_at, NULL
FROM finance.withdrawals w
WHERE w.waived_by_service_contract_id IS NOT NULL;

UPDATE finance.withdrawals SET waived_quantity = quantity
WHERE waived_by_service_contract_id IS NOT NULL;

DO $$
DECLARE
  waived_count bigint;
  waived_sum numeric;
  allocation_count bigint;
  allocation_sum numeric;
  mirror_sum numeric;
  mismatched bigint;
BEGIN
  SELECT count(*), COALESCE(SUM(quantity), 0) INTO waived_count, waived_sum
    FROM finance.withdrawals WHERE waived_by_service_contract_id IS NOT NULL;
  SELECT count(*), COALESCE(SUM(quantity), 0) INTO allocation_count, allocation_sum
    FROM finance.withdrawal_waiver_allocations WHERE ended_at IS NULL;
  SELECT COALESCE(SUM(waived_quantity), 0) INTO mirror_sum FROM finance.withdrawals;
  IF waived_count <> allocation_count OR waived_sum <> allocation_sum OR waived_sum <> mirror_sum THEN
    RAISE EXCEPTION 'withdrawal_waiver_allocations backfill: % waived withdrawals of % g, % allocations of % g, waived_quantity % g',
      waived_count, waived_sum, allocation_count, allocation_sum, mirror_sum;
  END IF;
  SELECT count(*) INTO mismatched FROM finance.withdrawals w
   WHERE (w.waived_quantity > 0) <> (w.waived_by_service_contract_id IS NOT NULL)
      OR (w.waived_quantity > 0) <> EXISTS (SELECT 1 FROM finance.withdrawal_waiver_allocations a
                                             WHERE a.withdrawal_id = w.id AND a.ended_at IS NULL);
  IF mismatched > 0 THEN
    RAISE EXCEPTION 'withdrawal_waiver_allocations backfill: % withdrawals whose mirrors do not match their allocations', mismatched;
  END IF;
END $$;

ALTER TABLE finance.service_ticket_links
  ADD COLUMN measured_grams BIGINT,
  ADD COLUMN entry_movement_id UUID;

DO $$
DECLARE
  linked numeric;
  weighed numeric;
BEGIN
  IF to_regclass('weighing.tickets') IS NOT NULL THEN
    EXECUTE 'UPDATE finance.service_ticket_links l
                SET measured_grams = CASE WHEN s.stock_movement_id IS NOT NULL AND t.deleted_at IS NULL
                                          THEN t.final_weight_grams ELSE 0 END,
                    entry_movement_id = s.stock_movement_id
               FROM weighing.tickets t
               LEFT JOIN weighing.ticket_stock s ON s.ticket_id = t.id
              WHERE t.id = l.ticket_id AND t.company_id = l.company_id';
    UPDATE finance.service_ticket_links SET measured_grams = 0 WHERE measured_grams IS NULL;
    SELECT COALESCE(SUM(measured_grams), 0) INTO linked FROM finance.service_ticket_links;
    EXECUTE 'SELECT COALESCE(SUM(t.final_weight_grams), 0)
               FROM finance.service_ticket_links l
               JOIN weighing.tickets t ON t.id = l.ticket_id AND t.company_id = l.company_id
               JOIN weighing.ticket_stock s ON s.ticket_id = t.id
              WHERE s.stock_movement_id IS NOT NULL AND t.deleted_at IS NULL'
      INTO weighed;
    IF linked <> weighed THEN
      RAISE EXCEPTION 'service_ticket_links backfill: % g measured, % g in weighing', linked, weighed;
    END IF;
  END IF;
END $$;

ALTER TABLE finance.service_ticket_links
  ADD CONSTRAINT service_ticket_links_measured_grams_check CHECK (measured_grams >= 0) NOT VALID;

CREATE INDEX service_contracts_client_product_idx
  ON finance.service_contracts (company_id, partner_id, product_id, id) WHERE deleted_at IS NULL;
