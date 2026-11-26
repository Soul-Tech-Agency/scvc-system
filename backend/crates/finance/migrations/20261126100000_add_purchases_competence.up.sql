-- ADR 0028 D1, Delta 1 §6, Delta 2 (M-A): the month a purchase's withholdings count in, with its
-- source, the held move and the warnings. Nullable in release N (Q-A1): rows written by an old
-- process during the switch read through COALESCE(competence, month of purchased_on).
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.purchases
  ADD COLUMN competence DATE,
  ADD COLUMN competence_source TEXT,
  ADD COLUMN competence_pending DATE,
  ADD COLUMN competence_pending_reason TEXT,
  ADD COLUMN competence_warnings JSONB NOT NULL DEFAULT '[]',
  ADD CONSTRAINT purchases_competence_day_check
    CHECK (competence IS NULL OR EXTRACT(DAY FROM competence) = 1),
  ADD CONSTRAINT purchases_competence_source_check
    CHECK (competence_source IN ('fiscal_invoice', 'document', 'access_key', 'purchased_on')),
  ADD CONSTRAINT purchases_competence_pair_check
    CHECK ((competence IS NULL) = (competence_source IS NULL)),
  ADD CONSTRAINT purchases_competence_pending_day_check
    CHECK (competence_pending IS NULL OR EXTRACT(DAY FROM competence_pending) = 1),
  ADD CONSTRAINT purchases_competence_pending_reason_check
    CHECK (competence_pending_reason IN ('held_leaving_settled', 'held_entering_settled',
      'emptying_settled_month', 'held_installments', 'awaiting_recompute')),
  ADD CONSTRAINT purchases_competence_pending_pair_check
    CHECK ((competence_pending IS NULL) = (competence_pending_reason IS NULL)),
  ADD CONSTRAINT purchases_competence_warnings_check
    CHECK (jsonb_typeof(competence_warnings) = 'array');
