-- no-transaction
CREATE INDEX CONCURRENTLY IF NOT EXISTS movements_covers_closing_idx
  ON inventory.movements (company_id, covers_closing_id) WHERE covers_closing_id IS NOT NULL;
