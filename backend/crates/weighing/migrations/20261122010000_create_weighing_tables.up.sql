SET LOCAL lock_timeout = '5s';

CREATE TABLE weighing.scales (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  name                TEXT NOT NULL,
  responsible_user_id UUID NOT NULL,
  created_at          TIMESTAMPTZ NOT NULL,
  deleted_at          TIMESTAMPTZ,
  CONSTRAINT scales_company_id_key UNIQUE (company_id, id)
);

CREATE UNIQUE INDEX scales_company_name_key ON weighing.scales (company_id, name) WHERE deleted_at IS NULL;
CREATE INDEX scales_company_name_idx ON weighing.scales (company_id, name, id);

CREATE TABLE weighing.product_aliases (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  scale_id        UUID NOT NULL,
  external_id     TEXT NOT NULL,
  name            TEXT NOT NULL,
  normalized_name TEXT NOT NULL,
  product_id      UUID,
  created_at      TIMESTAMPTZ NOT NULL,
  CONSTRAINT product_aliases_company_id_key UNIQUE (company_id, id),
  CONSTRAINT product_aliases_scale_external_key UNIQUE (scale_id, external_id),
  CONSTRAINT product_aliases_scale_fkey FOREIGN KEY (company_id, scale_id) REFERENCES weighing.scales (company_id, id)
);

CREATE INDEX product_aliases_company_name_idx ON weighing.product_aliases (company_id, name, id);
CREATE INDEX product_aliases_company_product_idx ON weighing.product_aliases (company_id, product_id) WHERE product_id IS NOT NULL;

CREATE TABLE weighing.participant_aliases (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  scale_id        UUID NOT NULL,
  partner_type    TEXT NOT NULL,
  external_id     TEXT NOT NULL,
  name            TEXT NOT NULL,
  normalized_name TEXT NOT NULL,
  partner_id      UUID,
  own_stock       BOOLEAN NOT NULL DEFAULT false,
  created_at      TIMESTAMPTZ NOT NULL,
  CONSTRAINT participant_aliases_partner_type_check CHECK (partner_type IN ('customer', 'producer', 'carrier', 'grain_merchant', 'driver')),
  CONSTRAINT participant_aliases_own_stock_check CHECK (NOT own_stock OR (partner_type = 'producer' AND partner_id IS NULL)),
  CONSTRAINT participant_aliases_company_id_key UNIQUE (company_id, id),
  CONSTRAINT participant_aliases_company_id_type_key UNIQUE (company_id, id, partner_type),
  CONSTRAINT participant_aliases_scale_external_key UNIQUE (scale_id, partner_type, external_id),
  CONSTRAINT participant_aliases_scale_fkey FOREIGN KEY (company_id, scale_id) REFERENCES weighing.scales (company_id, id)
);

CREATE INDEX participant_aliases_company_name_idx ON weighing.participant_aliases (company_id, name, id);
CREATE INDEX participant_aliases_company_partner_idx ON weighing.participant_aliases (company_id, partner_id) WHERE partner_id IS NOT NULL;

CREATE TABLE weighing.discount_aliases (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  scale_id        UUID NOT NULL,
  external_id     TEXT NOT NULL,
  name            TEXT NOT NULL,
  normalized_name TEXT NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  CONSTRAINT discount_aliases_company_id_key UNIQUE (company_id, id),
  CONSTRAINT discount_aliases_scale_external_key UNIQUE (scale_id, external_id),
  CONSTRAINT discount_aliases_scale_fkey FOREIGN KEY (company_id, scale_id) REFERENCES weighing.scales (company_id, id)
);

CREATE INDEX discount_aliases_company_name_idx ON weighing.discount_aliases (company_id, name, id);

CREATE TABLE weighing.tickets (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  scale_id           UUID NOT NULL,
  external_id        TEXT NOT NULL,
  scale_code         TEXT NOT NULL,
  direction          TEXT NOT NULL,
  tare_weight_kg     INTEGER NOT NULL,
  gross_weight_kg    INTEGER NOT NULL,
  discount_weight_kg INTEGER NOT NULL,
  net_weight_kg      INTEGER GENERATED ALWAYS AS (gross_weight_kg - tare_weight_kg) STORED,
  final_weight_kg    INTEGER GENERATED ALWAYS AS (gross_weight_kg - tare_weight_kg - discount_weight_kg) STORED,
  first_weighing_at  TIMESTAMPTZ NOT NULL,
  second_weighing_at TIMESTAMPTZ NOT NULL,
  tractor_plate      TEXT,
  trailer_plates     TEXT[] NOT NULL,
  third_party        BOOLEAN NOT NULL,
  sent_fingerprint   TEXT NOT NULL,
  created_at         TIMESTAMPTZ NOT NULL,
  deleted_at         TIMESTAMPTZ,
  CONSTRAINT tickets_direction_check CHECK (direction IN ('inbound', 'outbound')),
  CONSTRAINT tickets_weights_check CHECK (tare_weight_kg > 0 AND gross_weight_kg >= tare_weight_kg),
  CONSTRAINT tickets_discount_weight_check CHECK (discount_weight_kg BETWEEN 0 AND gross_weight_kg - tare_weight_kg),
  CONSTRAINT tickets_weighings_check CHECK (second_weighing_at >= first_weighing_at),
  CONSTRAINT tickets_company_id_key UNIQUE (company_id, id),
  CONSTRAINT tickets_scale_external_key UNIQUE (scale_id, external_id),
  CONSTRAINT tickets_scale_fkey FOREIGN KEY (company_id, scale_id) REFERENCES weighing.scales (company_id, id)
);

CREATE INDEX tickets_company_second_weighing_idx ON weighing.tickets (company_id, second_weighing_at DESC, id DESC);
CREATE INDEX tickets_company_scale_code_idx ON weighing.tickets (company_id, scale_code);

CREATE TABLE weighing.ticket_products (
  ticket_id  UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  name       TEXT NOT NULL,
  alias_id   UUID NOT NULL,
  CONSTRAINT ticket_products_ticket_fkey FOREIGN KEY (company_id, ticket_id) REFERENCES weighing.tickets (company_id, id) ON DELETE CASCADE,
  CONSTRAINT ticket_products_alias_fkey FOREIGN KEY (company_id, alias_id) REFERENCES weighing.product_aliases (company_id, id)
);

CREATE INDEX ticket_products_alias_idx ON weighing.ticket_products (alias_id);

CREATE TABLE weighing.ticket_participants (
  ticket_id    UUID NOT NULL,
  company_id   UUID NOT NULL,
  partner_type TEXT NOT NULL,
  name         TEXT NOT NULL,
  alias_id     UUID NOT NULL,
  PRIMARY KEY (ticket_id, partner_type),
  CONSTRAINT ticket_participants_partner_type_check CHECK (partner_type IN ('customer', 'producer', 'carrier', 'grain_merchant', 'driver')),
  CONSTRAINT ticket_participants_ticket_fkey FOREIGN KEY (company_id, ticket_id) REFERENCES weighing.tickets (company_id, id) ON DELETE CASCADE,
  CONSTRAINT ticket_participants_alias_fkey FOREIGN KEY (company_id, alias_id, partner_type) REFERENCES weighing.participant_aliases (company_id, id, partner_type)
);

CREATE INDEX ticket_participants_alias_idx ON weighing.ticket_participants (alias_id);

CREATE TABLE weighing.ticket_discounts (
  ticket_id           UUID NOT NULL,
  company_id          UUID NOT NULL,
  alias_id            UUID NOT NULL,
  name                TEXT NOT NULL,
  measured_value      NUMERIC(9,3),
  discount_percentage NUMERIC(6,3),
  weight_kg           INTEGER NOT NULL,
  PRIMARY KEY (ticket_id, alias_id),
  CONSTRAINT ticket_discounts_measured_value_check CHECK (measured_value >= 0),
  CONSTRAINT ticket_discounts_percentage_check CHECK (discount_percentage BETWEEN 0 AND 100),
  CONSTRAINT ticket_discounts_weight_check CHECK (weight_kg >= 0),
  CONSTRAINT ticket_discounts_ticket_fkey FOREIGN KEY (company_id, ticket_id) REFERENCES weighing.tickets (company_id, id) ON DELETE CASCADE,
  CONSTRAINT ticket_discounts_alias_fkey FOREIGN KEY (company_id, alias_id) REFERENCES weighing.discount_aliases (company_id, id)
);

CREATE INDEX ticket_discounts_alias_idx ON weighing.ticket_discounts (alias_id);

CREATE TABLE weighing.ticket_stock (
  ticket_id         UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  stock_status      TEXT NOT NULL,
  stock_movement_id UUID,
  stock_rejection   TEXT,
  harvest_id        UUID,
  alerted_at        TIMESTAMPTZ,
  CONSTRAINT ticket_stock_status_check CHECK (stock_status IN ('skipped', 'awaiting_links', 'requested', 'posted', 'rejected', 'reversal_requested', 'reverted')),
  CONSTRAINT ticket_stock_movement_check CHECK ((stock_movement_id IS NOT NULL) = (stock_status IN ('posted', 'reversal_requested'))),
  CONSTRAINT ticket_stock_rejection_check CHECK (
    (stock_status <> 'rejected' OR stock_rejection IS NOT NULL)
    AND (stock_status NOT IN ('skipped', 'awaiting_links', 'requested') OR stock_rejection IS NULL)
  ),
  CONSTRAINT ticket_stock_ticket_fkey FOREIGN KEY (company_id, ticket_id) REFERENCES weighing.tickets (company_id, id) ON DELETE CASCADE
);

CREATE INDEX ticket_stock_awaiting_idx ON weighing.ticket_stock (company_id, ticket_id) WHERE stock_status = 'awaiting_links';

CREATE TABLE weighing.ticket_corrections (
  ticket_id    UUID NOT NULL,
  company_id   UUID NOT NULL,
  corrected_at TIMESTAMPTZ NOT NULL,
  user_id      UUID NOT NULL,
  reason       TEXT NOT NULL,
  fields       TEXT[] NOT NULL,
  PRIMARY KEY (ticket_id, corrected_at),
  CONSTRAINT ticket_corrections_fields_check CHECK (cardinality(fields) > 0),
  CONSTRAINT ticket_corrections_ticket_fkey FOREIGN KEY (company_id, ticket_id) REFERENCES weighing.tickets (company_id, id) ON DELETE CASCADE
);

CREATE TABLE weighing.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
