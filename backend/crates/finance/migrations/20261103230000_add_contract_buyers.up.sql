SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.contract_buyers (
  contract_id UUID NOT NULL REFERENCES finance.contracts (id),
  partner_id  UUID NOT NULL,
  company_id  UUID NOT NULL,
  added_at    TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (contract_id, partner_id)
);

CREATE INDEX contract_buyers_partner_idx ON finance.contract_buyers (company_id, partner_id);
