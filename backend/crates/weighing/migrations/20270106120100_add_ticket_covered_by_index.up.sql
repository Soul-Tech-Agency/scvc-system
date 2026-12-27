-- no-transaction
-- CONCURRENTLY must be the only statement: Postgres runs a multi-statement
-- string in an implicit transaction, so no lock_timeout here.
CREATE INDEX CONCURRENTLY IF NOT EXISTS ticket_stock_covered_by_idx
  ON weighing.ticket_stock (covered_by_id)
  WHERE covered_by_id IS NOT NULL;
