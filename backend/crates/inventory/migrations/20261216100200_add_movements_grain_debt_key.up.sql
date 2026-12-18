-- no-transaction
CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS movements_grain_debt_key
  ON inventory.movements (origin_id) WHERE origin = 'grain_debt';
