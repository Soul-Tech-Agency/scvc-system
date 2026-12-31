SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.purchase_over_contracts (
  purchase_id             UUID PRIMARY KEY REFERENCES finance.purchases (id) ON DELETE CASCADE,
  contract_price_per_sack BIGINT NOT NULL CHECK (contract_price_per_sack > 0),
  quantity                BIGINT NOT NULL CHECK (quantity > 0),
  price_per_sack          BIGINT NOT NULL CHECK (price_per_sack > 0),
  value                   BIGINT NOT NULL CHECK (value >= 0)
);
