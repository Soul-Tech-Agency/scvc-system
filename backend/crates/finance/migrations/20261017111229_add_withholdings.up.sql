SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.withholding_taxes (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  name                TEXT NOT NULL,
  rate                INTEGER NOT NULL CHECK (rate BETWEEN 1 AND 10000),
  withheld_by_default BOOLEAN NOT NULL,
  active              BOOLEAN NOT NULL,
  payee_id            UUID NOT NULL,
  due_day             SMALLINT NOT NULL CHECK (due_day BETWEEN 1 AND 31),
  created_at          TIMESTAMPTZ NOT NULL,
  deleted_at          TIMESTAMPTZ
);

CREATE UNIQUE INDEX withholding_taxes_name_key ON finance.withholding_taxes (company_id, name)
  WHERE deleted_at IS NULL;

CREATE TABLE finance.producer_withholdings (
  company_id  UUID NOT NULL,
  producer_id UUID NOT NULL,
  tax_id      UUID NOT NULL REFERENCES finance.withholding_taxes (id) ON DELETE CASCADE,
  withheld    BOOLEAN NOT NULL,
  PRIMARY KEY (company_id, producer_id, tax_id)
);

CREATE INDEX producer_withholdings_tax_idx ON finance.producer_withholdings (tax_id);

CREATE TABLE finance.purchase_withholdings (
  purchase_id UUID NOT NULL REFERENCES finance.purchases (id) ON DELETE CASCADE,
  tax_id      UUID NOT NULL REFERENCES finance.withholding_taxes (id),
  name        TEXT NOT NULL,
  rate        INTEGER NOT NULL CHECK (rate BETWEEN 1 AND 10000),
  amount      BIGINT CHECK (amount >= 0),
  status      TEXT NOT NULL CHECK (status IN ('withheld', 'canceled', 'reverted')),
  PRIMARY KEY (purchase_id, tax_id)
);

CREATE INDEX purchase_withholdings_tax_idx ON finance.purchase_withholdings (tax_id);

CREATE TABLE finance.monthly_withholdings (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  tax_id     UUID NOT NULL REFERENCES finance.withholding_taxes (id),
  month      DATE NOT NULL CHECK (EXTRACT(DAY FROM month) = 1),
  payee_id   UUID NOT NULL,
  due_on     DATE NOT NULL,
  CONSTRAINT monthly_withholdings_month_key UNIQUE (company_id, tax_id, month)
);

CREATE INDEX monthly_withholdings_tax_idx ON finance.monthly_withholdings (tax_id);

ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (
  origin IN ('manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase',
             'monthly_withholding')
);

ALTER TABLE finance.categories DROP CONSTRAINT categories_system_key_check;
ALTER TABLE finance.categories ADD CONSTRAINT categories_system_key_check CHECK (
  system_key IN ('grain_purchase', 'grain_sale', 'freight', 'drying_cleaning_fee', 'withheld_tax')
);
