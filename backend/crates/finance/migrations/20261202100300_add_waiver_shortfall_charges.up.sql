-- ADR 0034 D15.9 migration 2 (#84, Delta 11 and 12), slice S3-F2: the shortfall charges and their
-- reductions (D15.3), the Settings term (Q-W12), and titles_origin_check widened by content with
-- 'waiver_shortfall_charge', with or without ADR 0037's 'sale_allocation'. The new CHECK is NOT
-- VALID; 20261202100400 validates it.
SET LOCAL lock_timeout = '5s';
LOCK TABLE finance.service_contracts, finance.withdrawals, finance.titles, finance.settings
  IN ACCESS EXCLUSIVE MODE;

CREATE TABLE finance.waiver_shortfall_charges (
  id                   UUID PRIMARY KEY,
  company_id           UUID NOT NULL,
  service_contract_id  UUID NOT NULL,
  partner_id           UUID NOT NULL,
  product_id           UUID NOT NULL,
  quantity             BIGINT NOT NULL,
  original_quantity    BIGINT NOT NULL,
  origin               TEXT NOT NULL,
  ticket_id            UUID NOT NULL,
  fee_per_sack         BIGINT,
  status               TEXT NOT NULL,
  due_on               DATE,
  decided_by           UUID,
  decided_at           TIMESTAMPTZ,
  reason               TEXT,
  title_id             UUID,
  cancel_cause         TEXT,
  cancel_ticket_id     UUID,
  cancel_withdrawal_id UUID,
  cancel_movement_id   UUID,
  created_by           UUID,
  version              BIGINT NOT NULL,
  created_at           TIMESTAMPTZ NOT NULL,
  CONSTRAINT waiver_shortfall_charges_id_company_key UNIQUE (id, company_id),
  CONSTRAINT waiver_shortfall_charges_contract_fkey FOREIGN KEY (service_contract_id, company_id)
    REFERENCES finance.service_contracts (id, company_id),
  CONSTRAINT waiver_shortfall_charges_title_fkey FOREIGN KEY (title_id, company_id)
    REFERENCES finance.titles (id, company_id),
  CONSTRAINT waiver_shortfall_charges_cancel_withdrawal_fkey
    FOREIGN KEY (cancel_withdrawal_id, company_id) REFERENCES finance.withdrawals (id, company_id),
  CONSTRAINT waiver_shortfall_charges_status_check
    CHECK (status IN ('pending', 'approved', 'dismissed', 'canceled')),
  CONSTRAINT waiver_shortfall_charges_origin_check
    CHECK (origin IN ('ticket_unlinked', 'ticket_corrected')),
  CONSTRAINT waiver_shortfall_charges_quantity_check CHECK (quantity > 0),
  CONSTRAINT waiver_shortfall_charges_original_check CHECK (quantity <= original_quantity),
  CONSTRAINT waiver_shortfall_charges_cancel_cause_check CHECK (cancel_cause IN
    ('ticket_linked', 'ticket_corrected_up', 'withdrawal_canceled', 'withdrawal_reversed')),
  CONSTRAINT waiver_shortfall_charges_cancel_check
    CHECK ((cancel_cause IS NOT NULL) = (status = 'canceled')),
  CONSTRAINT waiver_shortfall_charges_cancel_subject_check CHECK (status = 'canceled'
    OR num_nonnulls(cancel_ticket_id, cancel_withdrawal_id, cancel_movement_id) = 0),
  CONSTRAINT waiver_shortfall_charges_cancel_target_check
    CHECK (status <> 'canceled' OR num_nonnulls(cancel_ticket_id, cancel_withdrawal_id) = 1),
  CONSTRAINT waiver_shortfall_charges_fee_check CHECK (fee_per_sack IS NULL OR fee_per_sack > 0),
  CONSTRAINT waiver_shortfall_charges_decided_check
    CHECK ((status = 'pending') = (decided_at IS NULL)),
  CONSTRAINT waiver_shortfall_charges_approved_check
    CHECK (status <> 'approved' OR (fee_per_sack IS NOT NULL AND due_on IS NOT NULL)),
  CONSTRAINT waiver_shortfall_charges_title_check CHECK (title_id IS NULL OR status = 'approved'),
  CONSTRAINT waiver_shortfall_charges_reason_check
    CHECK (status NOT IN ('dismissed', 'canceled')
      OR (reason IS NOT NULL AND char_length(reason) BETWEEN 1 AND 500))
);
CREATE INDEX waiver_shortfall_charges_company_idx
  ON finance.waiver_shortfall_charges (company_id, created_at DESC, id DESC);
CREATE INDEX waiver_shortfall_charges_contract_idx
  ON finance.waiver_shortfall_charges (service_contract_id, created_at DESC, id DESC);
CREATE INDEX waiver_shortfall_charges_title_idx
  ON finance.waiver_shortfall_charges (title_id) WHERE title_id IS NOT NULL;
CREATE INDEX waiver_shortfall_charges_cancel_withdrawal_idx
  ON finance.waiver_shortfall_charges (cancel_withdrawal_id) WHERE cancel_withdrawal_id IS NOT NULL;

CREATE TABLE finance.waiver_shortfall_charge_reductions (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  charge_id       UUID NOT NULL,
  quantity_before BIGINT NOT NULL,
  quantity_after  BIGINT NOT NULL,
  cause           TEXT NOT NULL,
  ticket_id       UUID,
  withdrawal_id   UUID,
  movement_id     UUID,
  created_at      TIMESTAMPTZ NOT NULL,
  created_by      UUID,
  CONSTRAINT waiver_shortfall_charge_reductions_charge_fkey FOREIGN KEY (charge_id, company_id)
    REFERENCES finance.waiver_shortfall_charges (id, company_id),
  CONSTRAINT waiver_shortfall_charge_reductions_withdrawal_fkey
    FOREIGN KEY (withdrawal_id, company_id) REFERENCES finance.withdrawals (id, company_id),
  CONSTRAINT waiver_shortfall_charge_reductions_quantity_check
    CHECK (quantity_after > 0 AND quantity_after < quantity_before),
  CONSTRAINT waiver_shortfall_charge_reductions_cause_check CHECK (cause IN
    ('ticket_linked', 'ticket_corrected_up', 'withdrawal_canceled', 'withdrawal_reversed')),
  CONSTRAINT waiver_shortfall_charge_reductions_subject_check
    CHECK (num_nonnulls(ticket_id, withdrawal_id) = 1
      AND (cause LIKE 'ticket_%') = (ticket_id IS NOT NULL))
);
CREATE INDEX waiver_shortfall_charge_reductions_charge_idx
  ON finance.waiver_shortfall_charge_reductions (charge_id, created_at);
CREATE INDEX waiver_shortfall_charge_reductions_company_idx
  ON finance.waiver_shortfall_charge_reductions (company_id, charge_id);
CREATE INDEX waiver_shortfall_charge_reductions_withdrawal_idx
  ON finance.waiver_shortfall_charge_reductions (withdrawal_id) WHERE withdrawal_id IS NOT NULL;

ALTER TABLE finance.settings ADD COLUMN shortfall_charge_term_business_days INTEGER,
  ADD CONSTRAINT settings_shortfall_charge_term_check
    CHECK (shortfall_charge_term_business_days BETWEEN 0 AND 365);

DO $$
DECLARE
  def TEXT;
  live TEXT[];
  known TEXT[] := ARRAY['brokerage', 'employee_payment', 'fixation', 'freight', 'input_purchase', 'intercompany_payable', 'intercompany_receivable', 'manual', 'monthly_withholding', 'purchase', 'sale', 'service_statement', 'withdrawal'];
  widened TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_origin_check' AND contype = 'c';
  IF def IS NULL THEN
    RAISE EXCEPTION 'titles_origin_check is missing on finance.titles or not a CHECK';
  END IF;
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF live IS DISTINCT FROM known
     AND live IS DISTINCT FROM (SELECT array_agg(v ORDER BY v) FROM unnest(known || 'sale_allocation'::text) AS v) THEN
    RAISE EXCEPTION 'titles_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  SELECT array_agg(v ORDER BY v) INTO widened FROM unnest(live || 'waiver_shortfall_charge'::text) AS v;
  ALTER TABLE finance.titles RENAME CONSTRAINT titles_origin_check TO titles_origin_check_old;
  EXECUTE format('ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (%s)) NOT VALID',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY v) FROM unnest(widened) AS v));
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check_old;
END $$;
