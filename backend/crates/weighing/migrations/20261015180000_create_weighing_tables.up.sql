SET LOCAL lock_timeout = '5s';

CREATE TABLE weighing.scales (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  name                TEXT NOT NULL,
  responsible_user_id UUID NOT NULL,
  created_at          TIMESTAMPTZ NOT NULL,
  deleted_at          TIMESTAMPTZ
);

CREATE UNIQUE INDEX scales_company_name_key ON weighing.scales (company_id, name) WHERE deleted_at IS NULL;
CREATE INDEX scales_company_idx ON weighing.scales (company_id, name, id) WHERE deleted_at IS NULL;

CREATE TABLE weighing.participant_aliases (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  scale_id        UUID NOT NULL REFERENCES weighing.scales (id) ON DELETE CASCADE,
  partner_type    TEXT NOT NULL CHECK (partner_type IN ('customer', 'producer', 'carrier', 'grain_merchant', 'driver')),
  external_id     TEXT NOT NULL,
  name            TEXT,
  normalized_name TEXT NOT NULL,
  partner_id      UUID,
  own_stock       BOOLEAN NOT NULL DEFAULT false,
  created_at      TIMESTAMPTZ NOT NULL,
  CONSTRAINT participant_aliases_key UNIQUE (scale_id, partner_type, external_id),
  CONSTRAINT participant_aliases_own_stock_check CHECK (
    NOT own_stock OR (partner_type = 'producer' AND partner_id IS NULL)
  )
);

CREATE INDEX participant_aliases_company_idx ON weighing.participant_aliases (company_id, created_at DESC, id DESC);
CREATE INDEX participant_aliases_partner_idx ON weighing.participant_aliases (company_id, partner_id) WHERE partner_id IS NOT NULL;

CREATE TABLE weighing.product_aliases (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  scale_id        UUID NOT NULL REFERENCES weighing.scales (id) ON DELETE CASCADE,
  external_id     TEXT NOT NULL,
  name            TEXT,
  normalized_name TEXT NOT NULL,
  product_id      UUID,
  created_at      TIMESTAMPTZ NOT NULL,
  CONSTRAINT product_aliases_key UNIQUE (scale_id, external_id)
);

CREATE INDEX product_aliases_company_idx ON weighing.product_aliases (company_id, created_at DESC, id DESC);
CREATE INDEX product_aliases_product_idx ON weighing.product_aliases (company_id, product_id) WHERE product_id IS NOT NULL;

CREATE TABLE weighing.discount_aliases (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  scale_id        UUID NOT NULL REFERENCES weighing.scales (id) ON DELETE CASCADE,
  external_id     TEXT NOT NULL,
  name            TEXT,
  normalized_name TEXT NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  CONSTRAINT discount_aliases_key UNIQUE (scale_id, external_id)
);

CREATE INDEX discount_aliases_company_idx ON weighing.discount_aliases (company_id, created_at DESC, id DESC);

CREATE TABLE weighing.tickets (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  scale_id           UUID NOT NULL REFERENCES weighing.scales (id),
  external_id        TEXT NOT NULL,
  scale_code         TEXT NOT NULL,
  direction          TEXT NOT NULL CHECK (direction IN ('inbound', 'outbound')),
  tare_weight_kg     INTEGER NOT NULL CHECK (tare_weight_kg > 0),
  gross_weight_kg    INTEGER NOT NULL,
  discount_weight_kg INTEGER NOT NULL DEFAULT 0 CHECK (discount_weight_kg >= 0),
  net_weight_kg      INTEGER GENERATED ALWAYS AS (gross_weight_kg - tare_weight_kg) STORED,
  final_weight_kg    INTEGER GENERATED ALWAYS AS (gross_weight_kg - tare_weight_kg - discount_weight_kg) STORED,
  first_weighing_at  TIMESTAMPTZ NOT NULL,
  second_weighing_at TIMESTAMPTZ NOT NULL,
  tractor_plate      TEXT,
  trailer_plates     TEXT[] NOT NULL DEFAULT '{}',
  third_party        BOOLEAN NOT NULL DEFAULT false,
  sent_fingerprint   TEXT NOT NULL,
  version            INTEGER NOT NULL DEFAULT 0,
  created_at         TIMESTAMPTZ NOT NULL,
  deleted_at         TIMESTAMPTZ,
  CONSTRAINT tickets_external_id_key UNIQUE (scale_id, external_id),
  CONSTRAINT tickets_weights_check CHECK (gross_weight_kg >= tare_weight_kg),
  CONSTRAINT tickets_discounts_check CHECK (discount_weight_kg <= gross_weight_kg - tare_weight_kg),
  CONSTRAINT tickets_weighings_check CHECK (second_weighing_at >= first_weighing_at)
);

CREATE INDEX tickets_company_scale_code_idx ON weighing.tickets (company_id, scale_code);
CREATE INDEX tickets_company_second_weighing_idx ON weighing.tickets (company_id, second_weighing_at DESC, id DESC) WHERE deleted_at IS NULL;
CREATE INDEX tickets_scale_created_idx ON weighing.tickets (scale_id, created_at DESC);

CREATE TABLE weighing.ticket_products (
  ticket_id UUID PRIMARY KEY REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  name      TEXT,
  alias_id  UUID NOT NULL REFERENCES weighing.product_aliases (id)
);

CREATE INDEX ticket_products_alias_idx ON weighing.ticket_products (alias_id);

CREATE TABLE weighing.ticket_participants (
  ticket_id    UUID NOT NULL REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  partner_type TEXT NOT NULL CHECK (partner_type IN ('customer', 'producer', 'carrier', 'grain_merchant', 'driver')),
  name         TEXT,
  alias_id     UUID NOT NULL REFERENCES weighing.participant_aliases (id),
  PRIMARY KEY (ticket_id, partner_type)
);

CREATE INDEX ticket_participants_alias_idx ON weighing.ticket_participants (alias_id);

CREATE TABLE weighing.ticket_discounts (
  ticket_id           UUID NOT NULL REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  alias_id            UUID NOT NULL REFERENCES weighing.discount_aliases (id),
  position            SMALLINT NOT NULL CHECK (position >= 0),
  name                TEXT,
  measured_value      NUMERIC(9, 3) CHECK (measured_value >= 0),
  discount_percentage NUMERIC(6, 3) CHECK (discount_percentage BETWEEN 0 AND 100),
  weight_kg           INTEGER NOT NULL CHECK (weight_kg >= 0),
  PRIMARY KEY (ticket_id, alias_id),
  CONSTRAINT ticket_discounts_position_key UNIQUE (ticket_id, position)
);

CREATE INDEX ticket_discounts_alias_idx ON weighing.ticket_discounts (alias_id);

CREATE TABLE weighing.ticket_corrections (
  ticket_id    UUID NOT NULL REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  corrected_at TIMESTAMPTZ NOT NULL,
  user_id      UUID NOT NULL,
  reason       TEXT NOT NULL,
  fields       TEXT[] NOT NULL CHECK (cardinality(fields) > 0),
  PRIMARY KEY (ticket_id, corrected_at)
);

CREATE TABLE weighing.ticket_stock (
  ticket_id         UUID PRIMARY KEY REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  stock_status      TEXT NOT NULL CHECK (stock_status IN (
                      'skipped', 'awaiting_links', 'requested', 'posted', 'rejected',
                      'reversal_requested', 'reverted')),
  stock_movement_id UUID,
  stock_rejection   TEXT,
  harvest_id        UUID,
  alerted_at        TIMESTAMPTZ,
  CONSTRAINT ticket_stock_movement_check CHECK (
    (stock_movement_id IS NOT NULL) = (stock_status IN ('posted', 'reversal_requested'))
  ),
  CONSTRAINT ticket_stock_rejection_check CHECK (
    (stock_status = 'rejected' AND stock_rejection IS NOT NULL)
    OR stock_status IN ('posted', 'reversal_requested', 'reverted')
    OR (stock_status IN ('skipped', 'awaiting_links', 'requested') AND stock_rejection IS NULL)
  )
);

CREATE INDEX ticket_stock_awaiting_idx ON weighing.ticket_stock (ticket_id) WHERE stock_status = 'awaiting_links';

CREATE TABLE weighing.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
