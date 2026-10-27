SET LOCAL lock_timeout = '5s';

CREATE TABLE farming.applications (
  id                   UUID PRIMARY KEY,
  company_id           UUID NOT NULL,
  planting_id          UUID NOT NULL REFERENCES farming.plantings (id),
  started_on           DATE NOT NULL,
  ended_on             DATE,
  applied_area_m2      BIGINT NOT NULL CONSTRAINT applications_applied_area_m2_check CHECK (applied_area_m2 > 0),
  area_per_pump_m2     BIGINT CONSTRAINT applications_area_per_pump_m2_check CHECK (area_per_pump_m2 > 0),
  operation            TEXT CONSTRAINT applications_operation_check
                         CHECK (operation IN ('planting', 'fertilizing', 'spraying', 'fueling', 'other')),
  notes                TEXT,
  stock_status         TEXT NOT NULL CONSTRAINT applications_stock_status_check
                         CHECK (stock_status IN ('requested', 'posted', 'rejected', 'reversal_requested', 'canceled')),
  stock_rejection      TEXT,
  rejected_product_id  UUID,
  version              BIGINT NOT NULL DEFAULT 0,
  created_at           TIMESTAMPTZ NOT NULL,
  CONSTRAINT applications_dates_check CHECK (ended_on IS NULL OR ended_on >= started_on),
  CONSTRAINT applications_stock_rejection_check
    CHECK (stock_rejection IS NULL OR stock_status IN ('rejected', 'posted')),
  CONSTRAINT applications_rejected_product_id_check
    CHECK (rejected_product_id IS NULL OR stock_status = 'rejected')
);

CREATE INDEX applications_company_started_on_idx ON farming.applications (company_id, started_on);
CREATE INDEX applications_planting_id_idx ON farming.applications (planting_id);

CREATE TABLE farming.application_items (
  application_id  UUID NOT NULL REFERENCES farming.applications (id),
  product_id      UUID NOT NULL,
  position        INTEGER NOT NULL,
  dose_per_area   BIGINT NOT NULL CONSTRAINT application_items_dose_per_area_check CHECK (dose_per_area > 0),
  dose_area_unit  TEXT NOT NULL CONSTRAINT application_items_dose_area_unit_check
                    CHECK (dose_area_unit IN ('hectare', 'alqueire_paulista', 'alqueire_mineiro')),
  quantity        BIGINT NOT NULL CONSTRAINT application_items_quantity_check CHECK (quantity > 0),
  movement_id     UUID,
  cost            BIGINT,
  PRIMARY KEY (application_id, product_id),
  CONSTRAINT application_items_movement_cost_check CHECK ((movement_id IS NULL) = (cost IS NULL))
);

CREATE INDEX application_items_product_id_idx ON farming.application_items (product_id);
