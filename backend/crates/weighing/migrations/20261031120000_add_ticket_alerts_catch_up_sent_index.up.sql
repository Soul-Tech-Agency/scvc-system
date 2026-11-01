-- no-transaction
-- CONCURRENTLY must be the only statement: Postgres runs a multi-statement
-- string in an implicit transaction, so no lock_timeout here. The build only
-- takes SHARE UPDATE EXCLUSIVE and never blocks reads or writes.
CREATE INDEX CONCURRENTLY IF NOT EXISTS ticket_alerts_catch_up_sent_idx
  ON weighing.ticket_alerts (scale_id, settled_at DESC)
  WHERE reason = 'catch_up' AND status = 'sent';
