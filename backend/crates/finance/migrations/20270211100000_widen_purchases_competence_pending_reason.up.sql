SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.purchases
  DROP CONSTRAINT purchases_competence_pending_reason_check,
  ADD CONSTRAINT purchases_competence_pending_reason_check
    CHECK (competence_pending_reason IN ('held_leaving_settled', 'held_entering_settled',
      'emptying_settled_month', 'held_installments', 'awaiting_recompute',
      'held_period_closed')) NOT VALID;
