-- COR K6 (user, 2026-12-29): the commissions a payment to a broker settles, when the person marks
-- them. Only adds; payments already made have no row and keep the oldest-first reading.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.settlement_commissions (
  settlement_id UUID NOT NULL,
  commission_id UUID NOT NULL,
  company_id    UUID NOT NULL,
  amount        BIGINT NOT NULL,
  PRIMARY KEY (settlement_id, commission_id),
  CONSTRAINT settlement_commissions_settlement_fkey
    FOREIGN KEY (settlement_id) REFERENCES finance.settlements (id) ON DELETE CASCADE,
  CONSTRAINT settlement_commissions_commission_fkey
    FOREIGN KEY (commission_id) REFERENCES finance.commissions (id) ON DELETE CASCADE,
  CONSTRAINT settlement_commissions_amount_check CHECK (amount > 0)
);

CREATE INDEX settlement_commissions_commission_idx
  ON finance.settlement_commissions (company_id, commission_id);
