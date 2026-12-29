-- no-transaction
-- The tickets that wait for their month to be reopened in the financeiro, read every minute.
-- CONCURRENTLY must be the only statement of the file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS ticket_stock_period_closed_idx
  ON weighing.ticket_stock (ticket_id)
  WHERE stock_status = 'rejected' AND stock_rejection = 'period_closed';
