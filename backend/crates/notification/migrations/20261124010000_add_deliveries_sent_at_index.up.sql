-- no-transaction
CREATE INDEX CONCURRENTLY deliveries_sent_at_idx ON notification.deliveries (sent_at);
