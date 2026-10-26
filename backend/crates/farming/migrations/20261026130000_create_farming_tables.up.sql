SET LOCAL lock_timeout = '5s';

CREATE TABLE farming.properties (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  name        TEXT NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ
);

CREATE UNIQUE INDEX properties_name_key ON farming.properties (company_id, name) WHERE deleted_at IS NULL;

CREATE TABLE farming.fields (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  property_id  UUID REFERENCES farming.properties (id),
  name         TEXT NOT NULL,
  area_m2      BIGINT NOT NULL CONSTRAINT fields_area_m2_check CHECK (area_m2 > 0),
  created_at   TIMESTAMPTZ NOT NULL,
  deleted_at   TIMESTAMPTZ
);

CREATE UNIQUE INDEX fields_name_key ON farming.fields (company_id, property_id, name) NULLS NOT DISTINCT WHERE deleted_at IS NULL;
CREATE INDEX fields_company_id_idx ON farming.fields (company_id);
CREATE INDEX fields_property_id_idx ON farming.fields (property_id);

CREATE TABLE farming.plantings (
  id               UUID PRIMARY KEY,
  company_id       UUID NOT NULL,
  field_id         UUID NOT NULL REFERENCES farming.fields (id),
  harvest_id       UUID NOT NULL,
  planted_area_m2  BIGINT NOT NULL CONSTRAINT plantings_planted_area_m2_check CHECK (planted_area_m2 > 0),
  planted_on       DATE,
  cultivar         TEXT,
  version          BIGINT NOT NULL DEFAULT 0,
  created_at       TIMESTAMPTZ NOT NULL,
  deleted_at       TIMESTAMPTZ
);

CREATE UNIQUE INDEX plantings_field_harvest_key ON farming.plantings (field_id, harvest_id) WHERE deleted_at IS NULL;
CREATE INDEX plantings_company_harvest_idx ON farming.plantings (company_id, harvest_id);

CREATE TABLE farming.inbox (
  event_id      UUID NOT NULL,
  subscriber    TEXT NOT NULL,
  processed_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
