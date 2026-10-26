SET LOCAL lock_timeout = '5s';

CREATE TABLE drying.dryers (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  name               TEXT NOT NULL,
  temperature_1_name TEXT NOT NULL,
  temperature_2_name TEXT NOT NULL,
  temperature_3_name TEXT NOT NULL,
  created_at         TIMESTAMPTZ NOT NULL,
  deleted_at         TIMESTAMPTZ
);

CREATE UNIQUE INDEX dryers_company_name_key ON drying.dryers (company_id, lower(name))
  WHERE deleted_at IS NULL;

CREATE TABLE drying.silos (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  name       TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX silos_company_name_key ON drying.silos (company_id, lower(name))
  WHERE deleted_at IS NULL;

CREATE TABLE drying.shifts (
  id               UUID PRIMARY KEY,
  company_id       UUID NOT NULL,
  dryer_id         UUID NOT NULL REFERENCES drying.dryers (id),
  date             DATE NOT NULL,
  period           TEXT NOT NULL CHECK (period IN ('day', 'night')),
  operator_user_id UUID NOT NULL,
  helper_name      TEXT,
  product_id       UUID,
  notes            TEXT,
  version          BIGINT NOT NULL,
  created_at       TIMESTAMPTZ NOT NULL,
  deleted_at       TIMESTAMPTZ
);

CREATE UNIQUE INDEX shifts_dryer_date_period_key ON drying.shifts (dryer_id, date, period)
  WHERE deleted_at IS NULL;
CREATE INDEX shifts_company_date_idx ON drying.shifts (company_id, date);

CREATE TABLE drying.readings (
  id            UUID PRIMARY KEY,
  shift_id      UUID NOT NULL REFERENCES drying.shifts (id) ON DELETE CASCADE,
  read_at       TIMESTAMPTZ NOT NULL,
  moisture_in   NUMERIC(4, 1) CHECK (moisture_in BETWEEN 0 AND 100),
  moisture_out  NUMERIC(4, 1) CHECK (moisture_out BETWEEN 0 AND 100),
  temperature_1 NUMERIC(5, 1) CHECK (temperature_1 BETWEEN -50 AND 300),
  temperature_2 NUMERIC(5, 1) CHECK (temperature_2 BETWEEN -50 AND 300),
  temperature_3 NUMERIC(5, 1) CHECK (temperature_3 BETWEEN -50 AND 300),
  silo_id       UUID REFERENCES drying.silos (id),
  UNIQUE (shift_id, read_at)
);

CREATE INDEX readings_silo_idx ON drying.readings (silo_id);
