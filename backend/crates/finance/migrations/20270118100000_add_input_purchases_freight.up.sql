SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.input_purchases
  ADD COLUMN freight_value BIGINT CHECK (freight_value > 0),
  ADD COLUMN freight_id UUID REFERENCES finance.freights (id),
  ADD CONSTRAINT input_purchases_freight_has_value
    CHECK (freight_id IS NULL OR freight_value IS NOT NULL);

CREATE UNIQUE INDEX input_purchases_freight_key ON finance.input_purchases (freight_id)
  WHERE freight_id IS NOT NULL;
