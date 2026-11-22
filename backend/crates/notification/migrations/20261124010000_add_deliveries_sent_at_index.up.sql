-- no-transaction
CREATE INDEX CONCURRENTLY IF NOT EXISTS deliveries_sent_at_idx ON notification.deliveries (sent_at);
