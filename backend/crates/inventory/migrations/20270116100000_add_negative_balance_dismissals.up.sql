-- "Estou ciente" on the negative balances notice. A new table: no existing row changes.
SET LOCAL lock_timeout = '5s';

CREATE TABLE inventory.negative_balance_dismissals (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  user_id      UUID NOT NULL,
  product_id   UUID NOT NULL,
  owner_id     UUID,
  harvest_id   UUID,
  quantity     BIGINT NOT NULL CHECK (quantity < 0),
  dismissed_at TIMESTAMPTZ NOT NULL,
  covered_at   TIMESTAMPTZ
);

CREATE UNIQUE INDEX negative_balance_dismissals_open_key
  ON inventory.negative_balance_dismissals (company_id, product_id, owner_id, harvest_id, user_id)
  NULLS NOT DISTINCT
  WHERE covered_at IS NULL;
