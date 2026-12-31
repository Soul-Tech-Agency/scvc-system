-- no-transaction
-- The tickets the stock waits for or refused: the summary every open tab reads.
-- CONCURRENTLY must be the only statement of the file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS ticket_stock_waiting_idx
  ON weighing.ticket_stock (ticket_id)
  WHERE stock_status IN ('awaiting_links', 'rejected');
