SET LOCAL lock_timeout = '5s';

CREATE INDEX deliveries_sent_at_idx ON notification.deliveries (sent_at);
