SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.purchases
             WHERE competence_pending_reason = 'held_period_closed') THEN
    RAISE EXCEPTION 'finance.purchases: competences held by a closed month would be lost';
  END IF;
END $$;

ALTER TABLE finance.purchases
  DROP CONSTRAINT purchases_competence_pending_reason_check,
  ADD CONSTRAINT purchases_competence_pending_reason_check
    CHECK (competence_pending_reason IN ('held_leaving_settled', 'held_entering_settled',
      'emptying_settled_month', 'held_installments', 'awaiting_recompute'));
