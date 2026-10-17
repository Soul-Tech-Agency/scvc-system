SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.brokerages (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  contract_id UUID NOT NULL REFERENCES finance.contracts (id),
  broker_id   UUID NOT NULL,
  rate_kind   TEXT NOT NULL CHECK (rate_kind IN ('per_sack', 'percentage', 'fixed')),
  rate_value  BIGINT NOT NULL CHECK (rate_value > 0),
  due_on      DATE,
  ended_at    TIMESTAMPTZ,
  created_at  TIMESTAMPTZ NOT NULL,
  CONSTRAINT brokerages_percentage_check CHECK (rate_kind <> 'percentage' OR rate_value <= 10000)
);

CREATE INDEX brokerages_contract_idx ON finance.brokerages (contract_id);
CREATE UNIQUE INDEX brokerages_current_key ON finance.brokerages (contract_id) WHERE ended_at IS NULL;
CREATE INDEX brokerages_broker_idx ON finance.brokerages (company_id, broker_id);

CREATE TABLE finance.commissions (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  brokerage_id UUID NOT NULL REFERENCES finance.brokerages (id),
  origin       TEXT NOT NULL CHECK (origin IN ('purchase', 'sale', 'fixed')),
  origin_id    UUID,
  earned_on    DATE NOT NULL,
  rate_kind    TEXT NOT NULL CHECK (rate_kind IN ('per_sack', 'percentage', 'fixed')),
  rate_value   BIGINT NOT NULL CHECK (rate_value > 0),
  value        BIGINT CHECK (value >= 0),
  status       TEXT NOT NULL CHECK (status IN ('pending', 'earned', 'canceled', 'reverted')),
  created_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT commissions_origin_id_check CHECK ((origin = 'fixed') = (origin_id IS NULL)),
  CONSTRAINT commissions_status_value_check CHECK (status = 'canceled' OR (status = 'pending') = (value IS NULL))
);

CREATE INDEX commissions_brokerage_idx ON finance.commissions (brokerage_id);
CREATE INDEX commissions_earned_idx ON finance.commissions (company_id, earned_on);
CREATE UNIQUE INDEX commissions_origin_key ON finance.commissions (origin, origin_id)
  WHERE status <> 'canceled' AND origin_id IS NOT NULL;

ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (
  origin IN ('manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase',
             'brokerage', 'monthly_withholding')
);

ALTER TABLE finance.categories DROP CONSTRAINT categories_system_key_check;
ALTER TABLE finance.categories ADD CONSTRAINT categories_system_key_check CHECK (
  system_key IN ('grain_purchase', 'grain_sale', 'freight', 'drying_cleaning_fee',
                 'broker_commission', 'withheld_tax')
);
