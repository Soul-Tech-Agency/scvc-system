SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.withholding_notices (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  kind           TEXT NOT NULL CHECK (kind IN ('tax_removed', 'rate_changed', 'month_moved')),
  purchase_id    UUID,
  tax_name       TEXT NOT NULL,
  reason         TEXT CHECK (char_length(reason) BETWEEN 10 AND 5000),
  previous_rate  INTEGER,
  rate           INTEGER,
  previous_month DATE,
  month          DATE,
  changed_by     UUID,
  created_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT withholding_notices_shape_check CHECK (
    (kind = 'tax_removed' AND purchase_id IS NOT NULL AND reason IS NOT NULL)
    OR (kind = 'rate_changed' AND reason IS NOT NULL
        AND previous_rate IS NOT NULL AND rate IS NOT NULL)
    OR (kind = 'month_moved' AND purchase_id IS NOT NULL
        AND previous_month IS NOT NULL AND month IS NOT NULL)
  )
);

CREATE INDEX withholding_notices_company_created_idx
  ON finance.withholding_notices (company_id, created_at DESC, id DESC);

ALTER TABLE finance.purchases
  ADD COLUMN withholding_reason TEXT,
  DROP CONSTRAINT purchases_competence_pending_reason_check,
  ADD CONSTRAINT purchases_competence_pending_reason_check
    CHECK (competence_pending_reason IN ('held_leaving_settled', 'held_entering_settled',
      'emptying_settled_month', 'held_installments', 'held_period_closed',
      'awaiting_recompute')) NOT VALID;
