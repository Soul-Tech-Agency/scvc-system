SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.quality_standard_items (
  company_id UUID NOT NULL,
  product_id UUID NOT NULL,
  position   SMALLINT NOT NULL CHECK (position BETWEEN 1 AND 50),
  name       TEXT NOT NULL,
  limit_kind TEXT NOT NULL CHECK (limit_kind IN ('maximum', 'yes_no', 'text')),
  max_value  NUMERIC(7,2) CHECK (max_value >= 0),
  unit       TEXT CHECK (unit IN ('percent', 'celsius', 'units')),
  allowed    BOOLEAN,
  text       TEXT,
  PRIMARY KEY (company_id, product_id, position),
  CONSTRAINT quality_standard_items_limit_check CHECK (
    (limit_kind = 'maximum' AND max_value IS NOT NULL AND unit IS NOT NULL
      AND allowed IS NULL AND text IS NULL)
    OR (limit_kind = 'yes_no' AND max_value IS NULL AND unit IS NULL
      AND allowed IS NOT NULL AND text IS NULL)
    OR (limit_kind = 'text' AND max_value IS NULL AND unit IS NULL
      AND allowed IS NULL AND text IS NOT NULL)
  )
);

CREATE UNIQUE INDEX quality_standard_items_name_key
  ON finance.quality_standard_items (company_id, product_id, lower(name));

CREATE TABLE finance.contract_quality_items (
  contract_id UUID NOT NULL REFERENCES finance.contracts (id) ON DELETE CASCADE,
  company_id  UUID NOT NULL,
  position    SMALLINT NOT NULL CHECK (position BETWEEN 1 AND 50),
  name        TEXT NOT NULL,
  limit_kind  TEXT NOT NULL CHECK (limit_kind IN ('maximum', 'yes_no', 'text')),
  max_value   NUMERIC(7,2) CHECK (max_value >= 0),
  unit        TEXT CHECK (unit IN ('percent', 'celsius', 'units')),
  allowed     BOOLEAN,
  text        TEXT,
  PRIMARY KEY (contract_id, position),
  CONSTRAINT contract_quality_items_limit_check CHECK (
    (limit_kind = 'maximum' AND max_value IS NOT NULL AND unit IS NOT NULL
      AND allowed IS NULL AND text IS NULL)
    OR (limit_kind = 'yes_no' AND max_value IS NULL AND unit IS NULL
      AND allowed IS NOT NULL AND text IS NULL)
    OR (limit_kind = 'text' AND max_value IS NULL AND unit IS NULL
      AND allowed IS NULL AND text IS NOT NULL)
  )
);

CREATE UNIQUE INDEX contract_quality_items_name_key
  ON finance.contract_quality_items (contract_id, lower(name));

CREATE INDEX contract_quality_items_company_idx ON finance.contract_quality_items (company_id);
