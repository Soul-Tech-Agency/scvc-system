SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.purchases
  VALIDATE CONSTRAINT purchases_competence_pending_reason_check;
