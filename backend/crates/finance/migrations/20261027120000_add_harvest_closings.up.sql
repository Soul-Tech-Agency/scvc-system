SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.harvest_closings (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  harvest_id    UUID NOT NULL,
  closed_at     TIMESTAMPTZ NOT NULL,
  closed_by     UUID NOT NULL,
  partial       BOOLEAN NOT NULL,
  reopened_at   TIMESTAMPTZ,
  reopened_by   UUID,
  reopen_reason TEXT,
  version       BIGINT NOT NULL DEFAULT 0,
  CONSTRAINT harvest_closings_reopening_check CHECK (
    (reopened_at IS NULL) = (reopened_by IS NULL) AND (reopened_at IS NULL) = (reopen_reason IS NULL)
  )
);

CREATE UNIQUE INDEX harvest_closings_in_force_key
  ON finance.harvest_closings (company_id, harvest_id) WHERE reopened_at IS NULL;

CREATE INDEX harvest_closings_harvest_idx
  ON finance.harvest_closings (company_id, harvest_id, closed_at DESC, id DESC);

CREATE TABLE finance.harvest_closing_products (
  closing_id               UUID NOT NULL REFERENCES finance.harvest_closings (id) ON DELETE CASCADE,
  product_id               UUID NOT NULL,
  bought                   BIGINT NOT NULL,
  bought_unpriced          BIGINT NOT NULL,
  average_purchase_price   BIGINT,
  sold                     BIGINT NOT NULL,
  sold_unpriced            BIGINT NOT NULL,
  average_sale_price       BIGINT,
  gain_per_sack            BIGINT,
  gross_result             BIGINT,
  to_deliver               BIGINT NOT NULL,
  to_receive               BIGINT NOT NULL,
  company_stock            BIGINT NOT NULL,
  uncovered                BIGINT NOT NULL,
  carried_surplus_quantity BIGINT NOT NULL CHECK (carried_surplus_quantity >= 0),
  carried_surplus_value    BIGINT NOT NULL CHECK (carried_surplus_value >= 0),
  surplus_quantity         BIGINT NOT NULL CHECK (surplus_quantity >= 0),
  surplus_price_per_sack   BIGINT CHECK (surplus_price_per_sack > 0),
  surplus_value            BIGINT NOT NULL CHECK (surplus_value >= 0),
  surplus_status           TEXT CHECK (surplus_status IN ('requested', 'recorded', 'rejected')),
  surplus_movement_id      UUID,
  surplus_rejection_code   TEXT,
  PRIMARY KEY (closing_id, product_id),
  CONSTRAINT harvest_closing_products_surplus_check CHECK (
    (surplus_quantity > 0) = (surplus_price_per_sack IS NOT NULL)
    AND (surplus_quantity > 0) = (surplus_status IS NOT NULL)
  )
);

CREATE TABLE finance.harvest_closing_owners (
  closing_id UUID NOT NULL REFERENCES finance.harvest_closings (id) ON DELETE CASCADE,
  product_id UUID NOT NULL,
  owner_id   UUID,
  quantity   BIGINT NOT NULL,
  owner_group TEXT NOT NULL CHECK (owner_group IN ('house', 'third_party')),
  CONSTRAINT harvest_closing_owners_key UNIQUE NULLS NOT DISTINCT (closing_id, product_id, owner_id)
);

CREATE TABLE finance.harvest_closing_tickets (
  closing_id         UUID NOT NULL REFERENCES finance.harvest_closings (id) ON DELETE CASCADE,
  ticket_id          UUID NOT NULL,
  product_id         UUID NOT NULL,
  quantity           BIGINT NOT NULL CHECK (quantity > 0),
  second_weighing_at TIMESTAMPTZ NOT NULL,
  customer_id        UUID,
  PRIMARY KEY (closing_id, ticket_id)
);

CREATE INDEX harvest_closing_tickets_ticket_idx ON finance.harvest_closing_tickets (ticket_id);
