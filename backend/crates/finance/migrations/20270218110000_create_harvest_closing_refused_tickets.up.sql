SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.harvest_closing_refused_tickets (
  closing_id         UUID NOT NULL REFERENCES finance.harvest_closings (id) ON DELETE CASCADE,
  ticket_id          UUID NOT NULL,
  product_id         UUID NOT NULL,
  quantity           BIGINT NOT NULL CHECK (quantity > 0),
  second_weighing_at TIMESTAMPTZ NOT NULL,
  customer_id        UUID,
  left_out           BOOLEAN NOT NULL,
  PRIMARY KEY (closing_id, ticket_id)
);
