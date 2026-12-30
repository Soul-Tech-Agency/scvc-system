SET LOCAL lock_timeout = '5s';

CREATE TABLE weighing.open_tickets (
  scale_id          UUID NOT NULL REFERENCES weighing.scales (id) ON DELETE CASCADE,
  external_id       TEXT NOT NULL,
  company_id        UUID NOT NULL,
  situation         TEXT NOT NULL,
  scale_code        TEXT,
  direction         TEXT,
  product_name      TEXT,
  producer_name     TEXT,
  customer_name     TEXT,
  tractor_plate     TEXT,
  gross_weight_kg   INTEGER,
  tare_weight_kg    INTEGER,
  first_weighing_at TIMESTAMPTZ,
  reported_at       TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (scale_id, external_id),
  CONSTRAINT open_tickets_situation_check
    CHECK (situation IN ('weighing', 'awaiting_final_weight')),
  CONSTRAINT open_tickets_direction_check
    CHECK (direction IS NULL OR direction IN ('inbound', 'outbound')),
  CONSTRAINT open_tickets_weights_check
    CHECK ((gross_weight_kg IS NULL OR gross_weight_kg > 0)
           AND (tare_weight_kg IS NULL OR tare_weight_kg > 0))
);

CREATE INDEX open_tickets_company_idx ON weighing.open_tickets (company_id);
