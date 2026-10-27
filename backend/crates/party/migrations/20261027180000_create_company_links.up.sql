SET LOCAL lock_timeout = '5s';

CREATE TABLE party.company_links (
  id                        UUID PRIMARY KEY,
  farm_company_id           UUID NOT NULL REFERENCES party.companies (id) ON DELETE CASCADE,
  grain_merchant_company_id UUID NOT NULL REFERENCES party.companies (id) ON DELETE CASCADE,
  partner_id                UUID NOT NULL REFERENCES party.partners (id) ON DELETE CASCADE,
  created_by                UUID NOT NULL,
  created_at                TIMESTAMPTZ NOT NULL,
  CONSTRAINT company_links_pair_key UNIQUE (farm_company_id, grain_merchant_company_id),
  CONSTRAINT company_links_sides_check CHECK (farm_company_id <> grain_merchant_company_id)
);

CREATE INDEX company_links_grain_merchant_idx ON party.company_links (grain_merchant_company_id);
CREATE INDEX company_links_partner_idx ON party.company_links (partner_id);
