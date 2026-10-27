SET LOCAL lock_timeout = '5s';

CREATE TABLE farming.harvest_records (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  planting_id     UUID NOT NULL REFERENCES farming.plantings (id),
  harvested_on    DATE NOT NULL,
  net_grams       BIGINT NOT NULL,
  final_grams     BIGINT NOT NULL,
  destination_id  UUID,
  ticket_code     TEXT,
  notes           TEXT,
  version         BIGINT NOT NULL DEFAULT 0,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ,
  CONSTRAINT harvest_records_weights_check CHECK (final_grams > 0 AND final_grams <= net_grams)
);

CREATE INDEX harvest_records_planting_id_idx ON farming.harvest_records (planting_id);
CREATE INDEX harvest_records_company_harvested_on_idx ON farming.harvest_records (company_id, harvested_on);
