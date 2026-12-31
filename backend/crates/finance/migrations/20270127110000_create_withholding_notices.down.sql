SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.withholding_notices)
     OR EXISTS (SELECT 1 FROM finance.purchases
                WHERE withholding_reason IS NOT NULL
                   OR competence_pending_reason = 'held_period_closed') THEN
    RAISE EXCEPTION 'a withholding reason, notice or closed month hold is recorded: undoing would lose it';
  END IF;
END $$;

ALTER TABLE finance.purchases
  DROP COLUMN withholding_reason,
  DROP CONSTRAINT purchases_competence_pending_reason_check,
  ADD CONSTRAINT purchases_competence_pending_reason_check
    CHECK (competence_pending_reason IN ('held_leaving_settled', 'held_entering_settled',
      'emptying_settled_month', 'held_installments', 'awaiting_recompute')) NOT VALID;

DROP TABLE finance.withholding_notices;
