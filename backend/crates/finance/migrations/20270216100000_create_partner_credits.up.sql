-- Money a partner already paid and the company owes him back, kept as his credit (FIN-22). The
-- payment it came from is reversed on its bill and its money stays in the account. Only adds.
-- settlement_id is nullable so that a credit from another source fits the same table.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.partner_credits (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  partner_id    UUID NOT NULL,
  settlement_id UUID,
  amount        BIGINT NOT NULL CONSTRAINT partner_credits_amount_check CHECK (amount > 0),
  created_by    UUID NOT NULL,
  created_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT partner_credits_id_company_key UNIQUE (id, company_id),
  CONSTRAINT partner_credits_settlement_key UNIQUE (settlement_id),
  CONSTRAINT partner_credits_settlement_company_fkey
    FOREIGN KEY (settlement_id, company_id) REFERENCES finance.settlements (id, company_id)
    ON DELETE CASCADE
);

CREATE INDEX partner_credits_partner_idx
  ON finance.partner_credits (company_id, partner_id, created_at, id);
