-- The sócio the owner chose for each farm (SOC-P7): at most one row per farm of each company.
-- Only adds: nothing here changes a stored row.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.shareholder_farms (
  company_id      UUID NOT NULL,
  farm_company_id UUID NOT NULL,
  partner_id      UUID NOT NULL,
  linked_by       UUID NOT NULL,
  linked_at       TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (company_id, farm_company_id)
);
